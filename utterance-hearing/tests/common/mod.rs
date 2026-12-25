//! Sounds with known answers, at known levels.

use utterance_hearing::audio::{Audio, FULL_SCALE_DB};

pub const RATE: u32 = 44_100;

pub fn samples(seconds: f32) -> usize {
    (seconds * RATE as f32) as usize
}

pub fn tone(hz: f32, seconds: f32) -> Vec<f32> {
    let step = std::f64::consts::TAU * f64::from(hz) / f64::from(RATE);
    (0..samples(seconds))
        .map(|i| (step * i as f64).sin() as f32)
        .collect()
}

/// Ten harmonics falling off as a plucked string's do.
pub fn note(hz: f32, seconds: f32) -> Vec<f32> {
    mix(&(1..=10)
        .map(|k| scaled(&tone(hz * k as f32, seconds), 1.0 / k as f32))
        .collect::<Vec<_>>())
}

pub fn chord(notes: &[f32], seconds: f32) -> Vec<f32> {
    mix(&notes
        .iter()
        .map(|hz| note(*hz, seconds))
        .collect::<Vec<_>>())
}

/// White noise; the same `seed` gives the same noise.
pub fn noise(seed: u64, seconds: f32) -> Vec<f32> {
    let mut state = seed;
    (0..samples(seconds))
        .map(|_| {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            (state >> 40) as f32 / (1u64 << 23) as f32 - 1.0
        })
        .collect()
}

/// A tone swelling fully `times` a second.
pub fn pulsing(hz: f32, times: f32, seconds: f32) -> Vec<f32> {
    tone(hz, seconds)
        .iter()
        .zip(tone(times, seconds))
        .map(|(x, m)| x * (1.0 + m))
        .collect()
}

pub fn mix(parts: &[Vec<f32>]) -> Vec<f32> {
    (0..parts[0].len())
        .map(|i| parts.iter().map(|p| p[i]).sum())
        .collect()
}

pub fn scaled(x: &[f32], by: f32) -> Vec<f32> {
    x.iter().map(|s| s * by).collect()
}

/// Sound for both ears alike.
pub fn mono(samples: Vec<f32>, rate: u32) -> Audio {
    Audio {
        rate,
        channels: vec![samples],
    }
}

/// The sound played at `db` SPL.
pub fn at(x: &[f32], db: f32) -> Audio {
    let rms = (x.iter().map(|s| s * s).sum::<f32>() / x.len() as f32).sqrt();
    let wanted = 10f32.powf((db - FULL_SCALE_DB) / 20.0) * std::f32::consts::FRAC_1_SQRT_2;
    mono(scaled(x, wanted / rms), RATE)
}

pub fn cents(hz: f32, by: f32) -> f32 {
    hz * 2f32.powf(by / 1200.0)
}
