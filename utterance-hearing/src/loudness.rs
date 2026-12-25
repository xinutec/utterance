//! How loud and how bright: Zwicker's loudness (ISO 532-1) and the sharpness
//! read from it (DIN 45692).
//!
//! Loudness is not level. It grows with bandwidth, falls away in the bass, and
//! doubles every 10 dB; a hiss and a tone at one level are not equally loud. The
//! model gives it as a pattern along the critical bands, and where that pattern's
//! weight sits is what is heard as bright.

use crate::spectrum::db;

/// Steps per Bark the loudness pattern is worked out at.
const STEPS_PER_BARK: usize = 20;
const STEP_BARK: f32 = 1.0 / STEPS_PER_BARK as f32;

/// Points in a loudness pattern: 24 Bark.
pub const POINTS: usize = 24 * STEPS_PER_BARK;

/// Third-octave bands from 25 Hz to 12.5 kHz.
const THIRDS: usize = 28;

/// The standard's tables. Level ranges and corrections below 300 Hz, where equal
/// loudness contours bend.
const BASS_RANGES: [f32; 8] = [45.0, 55.0, 65.0, 71.0, 80.0, 90.0, 100.0, 120.0];
const BASS_CORRECTIONS: [[f32; 11]; 8] = [
    [
        -32.0, -24.0, -16.0, -10.0, -5.0, 0.0, -7.0, -3.0, 0.0, -2.0, 0.0,
    ],
    [
        -29.0, -22.0, -15.0, -10.0, -4.0, 0.0, -7.0, -2.0, 0.0, -2.0, 0.0,
    ],
    [
        -27.0, -19.0, -14.0, -9.0, -4.0, 0.0, -6.0, -2.0, 0.0, -2.0, 0.0,
    ],
    [
        -25.0, -17.0, -12.0, -9.0, -3.0, 0.0, -5.0, -2.0, 0.0, -2.0, 0.0,
    ],
    [
        -23.0, -16.0, -11.0, -7.0, -3.0, 0.0, -4.0, -1.0, 0.0, -1.0, 0.0,
    ],
    [
        -20.0, -14.0, -10.0, -6.0, -3.0, 0.0, -4.0, -1.0, 0.0, -1.0, 0.0,
    ],
    [
        -18.0, -12.0, -9.0, -6.0, -2.0, 0.0, -3.0, -1.0, 0.0, -1.0, 0.0,
    ],
    [
        -15.0, -10.0, -8.0, -4.0, -2.0, 0.0, -3.0, -1.0, 0.0, -1.0, 0.0,
    ],
];
/// Critical-band level at threshold.
const THRESHOLD: [f32; 20] = [
    30.0, 18.0, 12.0, 8.0, 7.0, 6.0, 5.0, 4.0, 3.0, 3.0, 3.0, 3.0, 3.0, 3.0, 3.0, 3.0, 3.0, 3.0,
    3.0, 3.0,
];
/// Transmission to the inner ear.
const TRANSMISSION: [f32; 20] = [
    0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, -0.5, -1.6, -3.2, -5.4, -5.6, -4.0, -1.5,
    2.0, 5.0, 12.0,
];
/// From third-octave level to critical-band level.
const BANDWIDTH: [f32; 20] = [
    -0.25, -0.6, -0.8, -0.8, -0.5, 0.0, 0.5, 1.1, 1.5, 1.7, 1.8, 1.8, 1.7, 1.6, 1.4, 1.2, 0.8, 0.5,
    0.0, -0.5,
];
/// Upper edge of each critical band, in Bark.
const EDGES: [f32; 21] = [
    0.9, 1.8, 2.8, 3.5, 4.4, 5.4, 6.6, 7.9, 9.2, 10.6, 12.3, 13.8, 15.2, 16.7, 18.1, 19.3, 20.6,
    21.8, 22.7, 23.6, 24.0,
];
/// Specific loudness ranges, and how steeply loudness falls toward higher bands
/// within each — a loud sound masks further up.
const SLOPE_RANGES: [f32; 18] = [
    21.5, 18.0, 15.1, 11.5, 9.0, 6.1, 4.4, 3.1, 2.13, 1.36, 0.82, 0.42, 0.30, 0.22, 0.15, 0.10,
    0.035, 0.0,
];
const SLOPES: [[f32; 8]; 18] = [
    [13.0, 8.2, 6.3, 5.5, 5.5, 5.5, 5.5, 5.5],
    [9.0, 7.5, 6.0, 5.1, 4.5, 4.5, 4.5, 4.5],
    [7.8, 6.7, 5.6, 4.9, 4.4, 3.9, 3.9, 3.9],
    [6.2, 5.4, 4.6, 4.0, 3.5, 3.2, 3.2, 3.2],
    [4.5, 3.8, 3.6, 3.2, 2.9, 2.7, 2.7, 2.7],
    [3.7, 3.0, 2.8, 2.35, 2.2, 2.2, 2.2, 2.2],
    [2.9, 2.3, 2.1, 1.9, 1.8, 1.7, 1.7, 1.7],
    [2.4, 1.7, 1.5, 1.35, 1.3, 1.3, 1.3, 1.3],
    [1.95, 1.45, 1.3, 1.15, 1.1, 1.1, 1.1, 1.1],
    [1.5, 1.2, 0.94, 0.86, 0.82, 0.82, 0.82, 0.82],
    [0.72, 0.67, 0.64, 0.63, 0.62, 0.62, 0.62, 0.62],
    [0.59, 0.53, 0.51, 0.50, 0.42, 0.42, 0.42, 0.42],
    [0.40, 0.33, 0.26, 0.24, 0.24, 0.22, 0.22, 0.22],
    [0.27, 0.21, 0.20, 0.18, 0.17, 0.17, 0.17, 0.17],
    [0.16, 0.15, 0.14, 0.12, 0.11, 0.11, 0.11, 0.11],
    [0.12, 0.11, 0.10, 0.08, 0.08, 0.08, 0.08, 0.08],
    [0.09, 0.08, 0.07, 0.06, 0.06, 0.06, 0.06, 0.05],
    [0.06, 0.05, 0.03, 0.02, 0.02, 0.02, 0.02, 0.02],
];

/// Loudness per Bark, in sones, at every point along the cochlea.
pub type Pattern = [f32; POINTS];

/// Splits a power spectrum into third-octave bands.
pub struct Thirds {
    /// Band, bin, and how much of the bin's power the band's filter passes.
    shares: Vec<(usize, usize, f32)>,
}

impl Thirds {
    pub fn new(rate: u32, size: usize) -> Self {
        // A third-order band-pass a third of an octave wide. Its skirts are part
        // of the standard: a tone's loudness includes what leaks into the bands
        // beside it.
        let sharpness = 1.0 / (2f32.powf(1.0 / 6.0) - 2f32.powf(-1.0 / 6.0));
        let bin_hz = rate as f32 / size as f32;
        let mut shares = Vec::new();
        for band in 0..THIRDS {
            // 1 kHz is band 16.
            let centre = 1000.0 * 10f32.powf((band as f32 - 16.0) / 10.0);
            for bin in 1..=size / 2 {
                let ratio = bin as f32 * bin_hz / centre;
                let passed = 1.0 / (1.0 + (sharpness * (ratio - 1.0 / ratio)).powi(6));
                if passed > 1e-6 {
                    shares.push((band, bin, passed));
                }
            }
        }
        Self { shares }
    }

    /// Level in each band, in dB, from power per bin.
    pub fn levels(&self, power: impl Fn(usize) -> f32) -> [f32; THIRDS] {
        let mut sums = [0.0f32; THIRDS];
        for &(band, bin, share) in &self.shares {
            sums[band] += share * power(bin);
        }
        sums.map(db)
    }
}

/// The loudness pattern of a sound with these third-octave levels.
pub fn pattern(levels: &[f32; THIRDS]) -> Pattern {
    let cores = core_loudness(levels);
    let mut out = [0.0f32; POINTS];
    let mut falling = 0.0f32;
    let mut band = 0;
    for (i, slot) in out.iter_mut().enumerate() {
        let z = (i as f32 + 0.5) * STEP_BARK;
        while_past(&mut band, z);
        // Toward higher bands loudness falls off along a slope; toward lower
        // ones it stops dead.
        let range = SLOPE_RANGES
            .iter()
            .position(|r| falling >= *r)
            .unwrap_or(SLOPE_RANGES.len() - 1);
        let steepness = SLOPES[range][band.saturating_sub(1).min(7)];
        falling = (falling - steepness * STEP_BARK).max(cores[band]);
        *slot = falling;
    }
    out
}

/// Move `band` on to the critical band that `z` is in.
fn while_past(band: &mut usize, z: f32) {
    *band += EDGES[*band..EDGES.len() - 1]
        .iter()
        .take_while(|edge| z > **edge)
        .count();
}

fn core_loudness(levels: &[f32; THIRDS]) -> [f32; 21] {
    let mut bass = [0.0f32; 11];
    for (i, slot) in bass.iter_mut().enumerate() {
        let corrected = BASS_RANGES
            .iter()
            .zip(&BASS_CORRECTIONS)
            .find(|(range, row)| levels[i] <= **range - row[i])
            .map_or(levels[i], |(_, row)| levels[i] + row[i]);
        *slot = 10f32.powf(corrected / 10.0);
    }
    // The bass thirds pool into the first three critical bands.
    let pooled = [&bass[..6], &bass[6..9], &bass[9..]].map(|b| db(b.iter().sum()));

    let mut cores = [0.0f32; 21];
    for (i, core) in cores.iter_mut().take(20).enumerate() {
        let level = pooled.get(i).copied().unwrap_or(levels[i + 8]) - TRANSMISSION[i];
        if level > THRESHOLD[i] {
            let above = level - BANDWIDTH[i] - THRESHOLD[i];
            let main = 0.0635
                * 10f32.powf(0.025 * THRESHOLD[i])
                * ((0.75 + 0.25 * 10f32.powf(0.1 * above)).powf(0.25) - 1.0);
            *core = main.max(0.0);
        }
    }
    // Threshold varies inside the lowest band.
    cores[0] *= (0.4 + 0.32 * cores[0].powf(0.2)).min(1.0);
    cores
}

/// Total loudness, in sones: 1 is a 1 kHz tone at 40 dB, and each doubling
/// sounds twice as loud.
pub fn sones(pattern: &Pattern) -> f32 {
    pattern.iter().sum::<f32>() * STEP_BARK
}

/// Loudness level, in phons: the level of the 1 kHz tone that sounds as loud, so
/// one phon is one decibel's worth of loudness.
pub fn phons(sones: f32) -> f32 {
    if sones >= 1.0 {
        40.0 + 10.0 * sones.log2()
    } else {
        40.0 * (sones + 0.0005).powf(0.35)
    }
}

/// Sharpness, in acum: 1 is a narrow noise at 1 kHz, higher is brighter.
pub fn acums(pattern: &Pattern) -> f32 {
    let total = sones(pattern);
    if total <= 0.0 {
        return 0.0;
    }
    let weighted: f32 = pattern
        .iter()
        .enumerate()
        .map(|(i, n)| {
            let z = (i as f32 + 0.5) * STEP_BARK;
            let weight = if z > 15.8 {
                0.15 * (0.42 * (z - 15.8)).exp() + 0.85
            } else {
                1.0
            };
            n * weight * z
        })
        .sum();
    0.11 * weighted * STEP_BARK / total
}

/// How much of the ear a sound fills, in Bark: the width it would have were its
/// loudness spread evenly. A single tone fills a few; a full chord, a dozen.
pub fn breadth(pattern: &Pattern) -> f32 {
    let total: f32 = pattern.iter().sum();
    if total <= 0.0 {
        return 0.0;
    }
    let entropy: f32 = pattern
        .iter()
        .filter(|n| **n > 0.0)
        .map(|n| {
            let p = n / total;
            -p * p.ln()
        })
        .sum();
    entropy.exp() * STEP_BARK
}
