//! The music or video that a program is playing, as Windows knows it.

use std::{
    sync::{Arc, Mutex, PoisonError},
    time::Duration,
};

use windows::{
    Foundation::TypedEventHandler,
    Media::Control::{
        GlobalSystemMediaTransportControlsSession as Session,
        GlobalSystemMediaTransportControlsSessionManager as Manager,
        GlobalSystemMediaTransportControlsSessionPlaybackStatus as Status,
        GlobalSystemMediaTransportControlsSessionTimelineProperties as Timeline,
    },
    Storage::Streams::{DataReader, IRandomAccessStreamReference},
    Win32::{Foundation::FILETIME, System::SystemInformation::GetSystemTimeAsFileTime},
};

use crate::{Error, Result, apps::AppId, interop::ensure_com};

/// A larger cover is ignored: it comes from another program.
const MAX_COVER_BYTES: u64 = 8 * 1024 * 1024;
/// Windows counts time in units of 100 nanoseconds.
const TICKS_PER_MICROSECOND: i64 = 10;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Playback {
    Playing,
    Paused,
}

/// Its texts come from another program: clean them before showing them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NowPlaying {
    pub app: AppId,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub playback: Playback,
    /// The position at the time of the call.
    pub position: Duration,
    /// Zero when the program does not tell it, for example for a live stream.
    pub duration: Duration,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MediaCommand {
    Play,
    Pause,
    TogglePlayback,
    Next,
    Previous,
    /// Jumps to a position from the start.
    Seek(Duration),
}

/// Follows the media session that Windows considers current.
///
/// Its methods wait for other programs: call them from a worker thread.
pub struct MediaPlayer {
    manager: Manager,
}

impl MediaPlayer {
    /// # Errors
    /// Fails when Windows does not give access to the media sessions.
    pub fn connect() -> Result<Self> {
        ensure_com()?;
        Ok(Self {
            manager: Manager::RequestAsync()?.join()?,
        })
    }

    /// What is playing, or `None` when no program plays media.
    ///
    /// # Errors
    /// Fails when the program does not answer.
    pub fn now_playing(&self) -> Result<Option<NowPlaying>> {
        let Some(session) = self.session() else {
            return Ok(None);
        };
        let media = session.TryGetMediaPropertiesAsync()?.join()?;
        let playback = playback_of(&session)?;
        let timeline = session.GetTimelineProperties()?;
        Ok(Some(NowPlaying {
            app: AppId(session.SourceAppUserModelId()?.to_string_lossy()),
            title: media.Title()?.to_string_lossy(),
            artist: media.Artist()?.to_string_lossy(),
            album: media.AlbumTitle()?.to_string_lossy(),
            playback,
            position: position(&timeline, playback)?,
            duration: to_duration(timeline.EndTime()?.ticks() - timeline.StartTime()?.ticks()),
        }))
    }

    /// The cover as an encoded image, usually PNG or JPEG. `None` when there is none, or when it
    /// is larger than 8 MB.
    ///
    /// # Errors
    /// Fails when the program does not answer.
    pub fn cover(&self) -> Result<Option<Vec<u8>>> {
        let Some(session) = self.session() else {
            return Ok(None);
        };
        // Windows reports a missing cover as an error without a code.
        match session.TryGetMediaPropertiesAsync()?.join()?.Thumbnail() {
            Ok(cover) => read_cover(&cover),
            Err(error) if error.code().is_ok() => Ok(None),
            Err(error) => Err(error.into()),
        }
    }

    /// Sends a command. Returns false when the program does not support it.
    ///
    /// # Errors
    /// Fails when no program plays media or when it does not answer.
    pub fn send(&self, command: MediaCommand) -> Result<bool> {
        let session = self.session().ok_or(Error::NoMediaSession)?;
        let answer = match command {
            MediaCommand::Play => session.TryPlayAsync(),
            MediaCommand::Pause => session.TryPauseAsync(),
            MediaCommand::TogglePlayback => session.TryTogglePlayPauseAsync(),
            MediaCommand::Next => session.TrySkipNextAsync(),
            MediaCommand::Previous => session.TrySkipPreviousAsync(),
            MediaCommand::Seek(position) => {
                session.TryChangePlaybackPositionAsync(to_ticks(position))
            }
        };
        Ok(answer?.join()?)
    }

    /// Calls `callback` from a thread of Windows each time something changes, also when another
    /// program becomes the current one. It must return at once.
    ///
    /// # Errors
    /// Fails when Windows refuses the subscription.
    pub fn on_change(&self, callback: impl Fn() + Send + Sync + 'static) -> Result<MediaWatcher> {
        let callback: Callback = Arc::new(callback);
        let session = Arc::new(Mutex::new(self.watch_session(&callback)));
        let player = Self {
            manager: self.manager.clone(),
        };
        let watched = Arc::clone(&session);
        let handler = TypedEventHandler::new(move |_, _| {
            let current = player.watch_session(&callback);
            *watched.lock().unwrap_or_else(PoisonError::into_inner) = current;
            callback();
            Ok(())
        });
        let token = self.manager.CurrentSessionChanged(&handler)?;
        Ok(MediaWatcher {
            manager: self.manager.clone(),
            token,
            session,
        })
    }

    fn session(&self) -> Option<Session> {
        // Windows reports the absence of a session as an error.
        self.manager.GetCurrentSession().ok()
    }

    /// `None` when there is no session, or when it ended meanwhile.
    fn watch_session(&self, callback: &Callback) -> Option<SessionWatcher> {
        SessionWatcher::new(self.session()?, callback).ok()
    }
}

type Callback = Arc<dyn Fn() + Send + Sync>;

/// Reports changes until it is dropped.
#[must_use = "changes are no longer reported once this is dropped"]
pub struct MediaWatcher {
    manager: Manager,
    token: i64,
    session: Arc<Mutex<Option<SessionWatcher>>>,
}

impl Drop for MediaWatcher {
    fn drop(&mut self) {
        // The program may have closed: its subscription is then already gone.
        let _removed = self.manager.RemoveCurrentSessionChanged(self.token);
        self.session
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take();
    }
}

struct SessionWatcher {
    session: Session,
    media: i64,
    playback: i64,
    timeline: i64,
}

impl SessionWatcher {
    fn new(session: Session, callback: &Callback) -> windows::core::Result<Self> {
        let (on_media, on_playback, on_timeline) = (
            Arc::clone(callback),
            Arc::clone(callback),
            Arc::clone(callback),
        );
        let media = session.MediaPropertiesChanged(&TypedEventHandler::new(move |_, _| {
            on_media();
            Ok(())
        }))?;
        let playback = session.PlaybackInfoChanged(&TypedEventHandler::new(move |_, _| {
            on_playback();
            Ok(())
        }))?;
        let timeline =
            session.TimelinePropertiesChanged(&TypedEventHandler::new(move |_, _| {
                on_timeline();
                Ok(())
            }))?;
        Ok(Self {
            session,
            media,
            playback,
            timeline,
        })
    }
}

impl Drop for SessionWatcher {
    fn drop(&mut self) {
        // The program may have closed: its subscriptions are then already gone.
        let _media = self.session.RemoveMediaPropertiesChanged(self.media);
        let _playback = self.session.RemovePlaybackInfoChanged(self.playback);
        let _timeline = self.session.RemoveTimelinePropertiesChanged(self.timeline);
    }
}

fn playback_of(session: &Session) -> Result<Playback> {
    let status = session.GetPlaybackInfo()?.PlaybackStatus()?;
    Ok(if status == Status::Playing {
        Playback::Playing
    } else {
        Playback::Paused
    })
}

/// Programs report their position now and then: the time since the last report is added.
fn position(timeline: &Timeline, playback: Playback) -> Result<Duration> {
    let start = timeline.StartTime()?.ticks();
    let reported = to_duration(timeline.Position()?.ticks() - start);
    let duration = to_duration(timeline.EndTime()?.ticks() - start);
    let updated = timeline.LastUpdatedTime()?.ticks();
    // A program that never reports leaves the date empty.
    if playback == Playback::Paused || updated <= 0 {
        return Ok(reported);
    }
    let elapsed = to_duration(ticks_now() - updated);
    Ok((reported + elapsed).min(duration.max(reported)))
}

fn read_cover(reference: &IRandomAccessStreamReference) -> Result<Option<Vec<u8>>> {
    let stream = reference.OpenReadAsync()?.join()?;
    let size = stream.Size()?;
    let Some(count) = u32::try_from(size)
        .ok()
        .filter(|_| (1..=MAX_COVER_BYTES).contains(&size))
    else {
        return Ok(None);
    };
    let reader = DataReader::CreateDataReader(&stream.GetInputStreamAt(0)?)?;
    let loaded = reader.LoadAsync(count)?.join()?;
    let mut image = vec![0; usize::try_from(loaded).unwrap_or(0)];
    reader.ReadBytes(&mut image)?;
    Ok(Some(image))
}

fn ticks_now() -> i64 {
    // SAFETY: takes no argument and only reads the clock.
    let FILETIME {
        dwLowDateTime: low,
        dwHighDateTime: high,
    } = unsafe { GetSystemTimeAsFileTime() };
    (i64::from(high) << u32::BITS) | i64::from(low)
}

/// Negative times count as zero.
fn to_duration(ticks: i64) -> Duration {
    Duration::from_micros(u64::try_from(ticks / TICKS_PER_MICROSECOND).unwrap_or(0))
}

fn to_ticks(duration: Duration) -> i64 {
    i64::try_from(duration.as_micros())
        .unwrap_or(i64::MAX)
        .saturating_mul(TICKS_PER_MICROSECOND)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ticks_convert_both_ways_and_negative_times_are_zero() {
        let duration = Duration::from_millis(1500);
        assert_eq!(to_ticks(duration), 15_000_000);
        assert_eq!(to_duration(15_000_000), duration);
        assert_eq!(to_duration(-1), Duration::ZERO);
        assert_eq!(to_ticks(Duration::MAX), i64::MAX);
    }

    #[test]
    fn current_session_is_read_without_changing_it() -> Result<()> {
        let player = MediaPlayer::connect()?;
        let _watcher = player.on_change(|| {})?;
        let Some(playing) = player.now_playing()? else {
            assert!(player.cover()?.is_none());
            return Ok(());
        };
        assert!(playing.duration.is_zero() || playing.position <= playing.duration);
        player.cover()?;
        Ok(())
    }
}
