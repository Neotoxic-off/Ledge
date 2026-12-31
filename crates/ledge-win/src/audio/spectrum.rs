//! Turns sound samples into the bars of the visualiser.

use std::{
    array,
    f32::consts::{PI, TAU},
};

/// The number of bars.
pub const BAND_COUNT: usize = 24;

/// The height of each bar, from 0 to 1, from low to high notes.
pub type Bands = [f32; BAND_COUNT];

/// Samples analysed at once: 43 ms at 48 kHz. It must be a power of two.
pub(super) const WINDOW_SIZE: usize = 2048;

const LOWEST_FREQUENCY: f32 = 40.0;
const HIGHEST_FREQUENCY: f32 = 16_000.0;
/// A sound at this level, in decibels, does not move its bar.
const QUIETEST_DECIBELS: f32 = -70.0;
const LOUDEST_DECIBELS: f32 = -15.0;
/// How much of its height a bar loses at each step once its sound stops.
const FALL_RATE: f32 = 0.18;

#[derive(Debug, Clone, Copy, PartialEq)]
struct Complex {
    real: f32,
    imaginary: f32,
}

/// The heights the last `WINDOW_SIZE` samples ask for.
pub(super) fn analyse(samples: &[f32; WINDOW_SIZE], sample_rate: f32) -> Bands {
    let mut values: Vec<Complex> = samples
        .iter()
        .enumerate()
        .map(|(index, sample)| Complex {
            real: sample * fade(index),
            imaginary: 0.0,
        })
        .collect();
    transform(&mut values);
    array::from_fn(|band| {
        let first = bin_at(band_start(band), sample_rate);
        let end = bin_at(band_start(band + 1), sample_rate).max(first + 1);
        height(peak(&values[first..end]))
    })
}

/// Bars rise at once and fall slowly, as on a level meter.
pub(super) fn settle(shown: &Bands, wanted: &Bands) -> Bands {
    array::from_fn(|band| wanted[band].max(shown[band] - FALL_RATE * shown[band]))
}

/// The Hann window: it hides the cut at both ends of the samples.
fn fade(index: usize) -> f32 {
    0.5 - 0.5 * (TAU * ratio(index, WINDOW_SIZE)).cos()
}

/// Bands are as wide as musical intervals: each covers the same ratio of frequencies.
fn band_start(band: usize) -> f32 {
    LOWEST_FREQUENCY * (HIGHEST_FREQUENCY / LOWEST_FREQUENCY).powf(ratio(band, BAND_COUNT))
}

fn bin_at(frequency: f32, sample_rate: f32) -> usize {
    let position = frequency / sample_rate;
    // The bins are sorted by frequency, and the second half repeats the first.
    (1..WINDOW_SIZE / 2)
        .find(|&bin| ratio(bin, WINDOW_SIZE) >= position)
        .unwrap_or(WINDOW_SIZE / 2 - 1)
}

fn peak(values: &[Complex]) -> f32 {
    values
        .iter()
        .map(|value| value.real.hypot(value.imaginary))
        .fold(0.0, f32::max)
}

fn height(magnitude: f32) -> f32 {
    // A full sine wave reaches a quarter of the window size after the fade.
    let amplitude = magnitude * ratio(4, WINDOW_SIZE);
    let decibels = 20.0 * amplitude.max(f32::MIN_POSITIVE).log10();
    ((decibels - QUIETEST_DECIBELS) / (LOUDEST_DECIBELS - QUIETEST_DECIBELS)).clamp(0.0, 1.0)
}

/// The fast Fourier transform, in place. The length must be a power of two.
fn transform(values: &mut [Complex]) {
    reorder(values);
    let mut half = 1;
    while half < values.len() {
        for block in values.chunks_mut(half * 2) {
            let (lows, highs) = block.split_at_mut(half);
            for (index, (low, high)) in lows.iter_mut().zip(highs).enumerate() {
                (*low, *high) = combine(*low, *high, -PI * ratio(index, half));
            }
        }
        half *= 2;
    }
}

/// Swaps each value with the one whose index has the same bits in reverse order.
fn reorder(values: &mut [Complex]) {
    let unused_bits = usize::BITS - values.len().ilog2();
    for index in 1..values.len() {
        let mirrored = index.reverse_bits() >> unused_bits;
        if mirrored > index {
            values.swap(index, mirrored);
        }
    }
}

fn combine(low: Complex, high: Complex, angle: f32) -> (Complex, Complex) {
    let (sine, cosine) = angle.sin_cos();
    let real = high.real * cosine - high.imaginary * sine;
    let imaginary = high.real * sine + high.imaginary * cosine;
    (
        Complex {
            real: low.real + real,
            imaginary: low.imaginary + imaginary,
        },
        Complex {
            real: low.real - real,
            imaginary: low.imaginary - imaginary,
        },
    )
}

/// Exact for every count used here, all below 65536.
fn ratio(part: usize, whole: usize) -> f32 {
    let exact = |count: usize| u16::try_from(count).map_or(f32::from(u16::MAX), f32::from);
    exact(part) / exact(whole)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE_RATE: f32 = 48_000.0;

    fn sine(frequency: f32, amplitude: f32) -> [f32; WINDOW_SIZE] {
        array::from_fn(|index| {
            let turns = frequency * ratio(index, WINDOW_SIZE) * ratio(WINDOW_SIZE, 48_000);
            amplitude * (TAU * turns).sin()
        })
    }

    #[test]
    fn silence_gives_empty_bars() {
        assert_eq!(analyse(&[0.0; WINDOW_SIZE], SAMPLE_RATE), [0.0; BAND_COUNT]);
    }

    #[test]
    fn a_pure_note_fills_the_bar_of_its_frequency() {
        for band in [8, 14, 20] {
            let frequency = (band_start(band) * band_start(band + 1)).sqrt();
            let bands = analyse(&sine(frequency, 0.05), SAMPLE_RATE);
            let highest = (0..BAND_COUNT).max_by(|&a, &b| bands[a].total_cmp(&bands[b]));
            assert_eq!(highest, Some(band), "{bands:?}");
            assert!(bands[band] > 0.5);
        }
    }

    #[test]
    fn a_louder_note_gives_a_higher_bar() {
        let quiet = analyse(&sine(1000.0, 0.01), SAMPLE_RATE);
        let loud = analyse(&sine(1000.0, 0.1), SAMPLE_RATE);
        assert!(peak_height(&loud) > peak_height(&quiet));
    }

    #[test]
    fn bars_rise_at_once_and_fall_slowly() {
        let up = settle(&[0.0; BAND_COUNT], &[1.0; BAND_COUNT]);
        assert_eq!(up, [1.0; BAND_COUNT]);
        let down = settle(&up, &[0.0; BAND_COUNT]);
        assert!(down[0] > 0.5 && down[0] < 1.0);
    }

    fn peak_height(bands: &Bands) -> f32 {
        bands.iter().copied().fold(0.0, f32::max)
    }
}
