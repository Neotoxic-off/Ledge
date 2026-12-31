//! Listens to what the default device plays, for the visualiser.

use std::{
    slice,
    sync::{
        Arc, Mutex, PoisonError,
        mpsc::{self, Receiver, RecvTimeoutError, Sender},
    },
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

use windows::Win32::Media::{
    Audio::{
        AUDCLNT_BUFFERFLAGS_SILENT, AUDCLNT_SHAREMODE_SHARED, AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM,
        AUDCLNT_STREAMFLAGS_LOOPBACK, AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY, IAudioCaptureClient,
        IAudioClient, WAVEFORMATEX,
    },
    Multimedia::WAVE_FORMAT_IEEE_FLOAT,
};

use super::{
    AudioDeviceId,
    device::{activate, default_device, id_of},
    spectrum::{BAND_COUNT, Bands, WINDOW_SIZE, analyse, settle},
};
use crate::{Result, interop::ensure_com};

const SAMPLE_RATE: u32 = 48_000;
const SAMPLE_RATE_HERTZ: f32 = 48_000.0;
/// One sample is a 32-bit float.
const SAMPLE_BYTES: u16 = 4;
const BITS_PER_BYTE: u16 = 8;
/// How often the bars are computed: about 60 times a second.
const STEP: Duration = Duration::from_millis(16);
/// How often to look for another default device, or to try again after an error.
const DEVICE_CHECK: Duration = Duration::from_secs(1);
/// The size of the capture buffer, in units of 100 nanoseconds: 200 ms.
const BUFFER_DURATION: i64 = 2_000_000;

pub(super) const CONVERT_FORMAT: u32 =
    AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY;

/// One channel of 32-bit floats: Windows mixes and converts the sound to it.
pub(super) fn capture_format() -> WAVEFORMATEX {
    WAVEFORMATEX {
        wFormatTag: u16::try_from(WAVE_FORMAT_IEEE_FLOAT).unwrap_or(0),
        nChannels: 1,
        nSamplesPerSec: SAMPLE_RATE,
        nAvgBytesPerSec: SAMPLE_RATE * u32::from(SAMPLE_BYTES),
        nBlockAlign: SAMPLE_BYTES,
        wBitsPerSample: SAMPLE_BYTES * BITS_PER_BYTE,
        cbSize: 0,
    }
}

/// Captures the sound until it is dropped. Nothing is recorded.
pub struct Visualiser {
    bands: Arc<Mutex<Bands>>,
    /// Dropping the sender stops the thread.
    stop: Option<Sender<()>>,
    thread: Option<JoinHandle<()>>,
}

impl Visualiser {
    /// Starts listening. It follows the default device, and shows empty bars without one.
    #[must_use]
    pub fn start() -> Self {
        let bands = Arc::new(Mutex::new([0.0; BAND_COUNT]));
        let (stop, stopped) = mpsc::channel();
        let shared = Arc::clone(&bands);
        let thread = thread::spawn(move || run(&shared, &stopped));
        Self {
            bands,
            stop: Some(stop),
            thread: Some(thread),
        }
    }

    /// The current height of the bars.
    #[must_use]
    pub fn bands(&self) -> Bands {
        *self.bands.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl Drop for Visualiser {
    fn drop(&mut self) {
        drop(self.stop.take());
        if let Some(Err(_)) = self.thread.take().map(JoinHandle::join) {
            eprintln!("ledge: the visualiser thread had stopped on an error");
        }
    }
}

fn run(bands: &Mutex<Bands>, stopped: &Receiver<()>) {
    let publish = |heights: Bands| *bands.lock().unwrap_or_else(PoisonError::into_inner) = heights;
    loop {
        // An error means that the device was unplugged or that there is none: try again later.
        if let Ok(End::Stopped) =
            Capture::open().and_then(|capture| capture.follow(&publish, stopped))
        {
            return;
        }
        publish([0.0; BAND_COUNT]);
        if is_stopped(stopped, DEVICE_CHECK) {
            return;
        }
    }
}

fn is_stopped(stopped: &Receiver<()>, wait: Duration) -> bool {
    stopped.recv_timeout(wait) == Err(RecvTimeoutError::Disconnected)
}

/// Why a capture ended.
enum End {
    Stopped,
    DeviceChanged,
}

struct Capture {
    device: AudioDeviceId,
    client: IAudioClient,
    packets: IAudioCaptureClient,
    samples: [f32; WINDOW_SIZE],
}

impl Capture {
    fn open() -> Result<Self> {
        ensure_com()?;
        let device = default_device()?;
        let client: IAudioClient = activate(&device)?;
        let format = capture_format();
        // SAFETY: the format is valid and outlives the call.
        unsafe {
            client.Initialize(
                AUDCLNT_SHAREMODE_SHARED,
                AUDCLNT_STREAMFLAGS_LOOPBACK | CONVERT_FORMAT,
                BUFFER_DURATION,
                0,
                &raw const format,
                None,
            )
        }?;
        // SAFETY: the client is initialised for capture.
        let packets = unsafe { client.GetService() }?;
        // SAFETY: the client is initialised.
        unsafe { client.Start() }?;
        Ok(Self {
            device: id_of(&device)?,
            client,
            packets,
            samples: [0.0; WINDOW_SIZE],
        })
    }

    fn follow(mut self, publish: &impl Fn(Bands), stopped: &Receiver<()>) -> Result<End> {
        let mut shown = [0.0; BAND_COUNT];
        let mut last_check = Instant::now();
        while !is_stopped(stopped, STEP) {
            if last_check.elapsed() >= DEVICE_CHECK {
                if id_of(&default_device()?)? != self.device {
                    return Ok(End::DeviceChanged);
                }
                last_check = Instant::now();
            }
            // Windows sends nothing while no program plays: the bars then fall.
            let wanted = if self.receive()? {
                analyse(&self.samples, SAMPLE_RATE_HERTZ)
            } else {
                [0.0; BAND_COUNT]
            };
            shown = settle(&shown, &wanted);
            publish(shown);
        }
        Ok(End::Stopped)
    }

    /// Appends the waiting packets to the samples. Returns false when there were none.
    fn receive(&mut self) -> Result<bool> {
        let mut received = false;
        // SAFETY: only reads.
        while unsafe { self.packets.GetNextPacketSize() }? > 0 {
            self.receive_packet()?;
            received = true;
        }
        Ok(received)
    }

    fn receive_packet(&mut self) -> Result<()> {
        let mut start = std::ptr::null_mut();
        let (mut frames, mut flags) = (0_u32, 0_u32);
        // SAFETY: the three values outlive the call, which only writes to them.
        unsafe {
            self.packets
                .GetBuffer(&raw mut start, &raw mut frames, &raw mut flags, None, None)
        }?;
        let count = usize::try_from(frames).unwrap_or(0);
        if start.is_null() || flags & AUDCLNT_BUFFERFLAGS_SILENT.0.cast_unsigned() != 0 {
            append(&mut self.samples, &vec![0.0; count.min(WINDOW_SIZE)]);
        } else {
            let size = count * usize::from(SAMPLE_BYTES);
            // SAFETY: the packet holds `frames` samples of one float until it is released.
            let bytes = unsafe { slice::from_raw_parts(start, size) };
            let packet: Vec<f32> = bytes
                .as_chunks()
                .0
                .iter()
                .map(|sample| f32::from_ne_bytes(*sample))
                .collect();
            append(&mut self.samples, &packet);
        }
        // SAFETY: releases the packet received above, which is not used afterwards.
        unsafe { self.packets.ReleaseBuffer(frames) }?;
        Ok(())
    }
}

impl Drop for Capture {
    fn drop(&mut self) {
        // SAFETY: the client was started by `open`.
        let _stopped = unsafe { self.client.Stop() };
    }
}

/// Keeps the most recent samples, oldest first.
fn append(samples: &mut [f32; WINDOW_SIZE], new: &[f32]) {
    let new = &new[new.len().saturating_sub(WINDOW_SIZE)..];
    samples.rotate_left(new.len());
    samples[WINDOW_SIZE - new.len()..].copy_from_slice(new);
}

#[cfg(test)]
mod tests {
    use windows::Win32::Media::Audio::IAudioRenderClient;

    use super::*;

    #[test]
    fn append_keeps_the_most_recent_samples_in_order() {
        let mut samples = [0.0; WINDOW_SIZE];
        append(&mut samples, &[1.0, 2.0]);
        append(&mut samples, &[3.0]);
        assert_eq!(samples[WINDOW_SIZE - 4..], [0.0, 1.0, 2.0, 3.0]);
        append(&mut samples, &[5.0; WINDOW_SIZE + 1]);
        assert_eq!(samples, [5.0; WINDOW_SIZE]);
    }

    #[test]
    fn capture_opens_on_the_default_device() -> Result<()> {
        Capture::open()?.receive()?;
        Ok(())
    }

    /// Too quiet to be heard, and loud enough to move a bar.
    fn play_faint_tone() -> Result<IAudioClient> {
        const FRAMES: u32 = SAMPLE_RATE / 5;
        const HALF_PERIOD: u32 = 24;
        const AMPLITUDE: f32 = 0.002;
        ensure_com()?;
        let client: IAudioClient = activate(&default_device()?)?;
        let format = capture_format();
        let mode = AUDCLNT_SHAREMODE_SHARED;
        let duration = BUFFER_DURATION;
        // SAFETY: the format is valid and outlives the call.
        unsafe { client.Initialize(mode, CONVERT_FORMAT, duration, 0, &raw const format, None) }?;
        // SAFETY: the client is initialised for playback.
        let output: IAudioRenderClient = unsafe { client.GetService() }?;
        // SAFETY: the buffer is empty and holds `FRAMES` samples.
        let start = unsafe { output.GetBuffer(FRAMES) }?;
        let tone: Vec<u8> = (0..FRAMES)
            .map(|frame| match (frame / HALF_PERIOD) % 2 {
                0 => AMPLITUDE,
                _ => -AMPLITUDE,
            })
            .flat_map(f32::to_ne_bytes)
            .collect();
        // SAFETY: the buffer holds the `FRAMES` samples of `tone`.
        unsafe { std::ptr::copy_nonoverlapping(tone.as_ptr(), start, tone.len()) };
        // SAFETY: releases the buffer received above.
        unsafe { output.ReleaseBuffer(FRAMES, 0) }?;
        // SAFETY: the client is initialised.
        unsafe { client.Start() }?;
        Ok(client)
    }

    #[test]
    fn faint_tone_moves_the_bars() -> Result<()> {
        let visualiser = Visualiser::start();
        thread::sleep(STEP * 10);
        let _client = play_faint_tone()?;
        let start = Instant::now();
        while visualiser.bands().iter().all(|&band| band <= 0.0) {
            assert!(start.elapsed() < Duration::from_secs(2));
            thread::sleep(STEP);
        }
        Ok(())
    }

    #[test]
    fn visualiser_stops_quickly_when_dropped() {
        let visualiser = Visualiser::start();
        thread::sleep(STEP * 10);
        assert!(
            visualiser
                .bands()
                .iter()
                .all(|band| (0.0..=1.0).contains(band))
        );
        let start = Instant::now();
        drop(visualiser);
        assert!(start.elapsed() < Duration::from_millis(500));
    }
}
