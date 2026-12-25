//! How loud a piece will be, worked out from its arrangement before a sample of it is
//! made, in the terms broadcasters use (ITU-R BS.1770). Two pieces are compared by
//! switching between them, and the louder of two always seems the better one.

use crate::arrange::HARMONICS;
use crate::perform::sides;
use crate::room;

/// Loudness every piece is brought to, in LUFS: comfortable, and low enough that a
/// loud moment does not reach full scale.
const TARGET_LUFS: f32 = -20.0;

/// What the standard takes off, so that a tone of 1 kHz reads as its own level.
const OFFSET_DB: f32 = 0.691;

/// Seconds of the stretches loudness is reckoned in.
pub const STRETCH_S: f32 = 0.1;

/// How much of the power at a frequency is heard: the standard's two filters, a shelf
/// for what a head does to the treble and a cut of what is too low to matter.
fn ear(hz: f32) -> f32 {
    // Both are of the second order; the three numbers are what is above the line.
    let filter = |corner: f32, q: f32, [square, linear, constant]: [f32; 3]| {
        let x = hz / corner;
        let above = (constant - square * x * x).powi(2) + (linear * x).powi(2);
        above / ((1.0 - x * x).powi(2) + (x / q).powi(2))
    };
    let q = 0.707_175;
    filter(1681.974, q, [1.584_865, 1.258_721 / q, 1.0])
        * filter(38.135, 0.500_327, [1.0, 0.0, 0.0])
}

/// What the power at each frequency counts for in each ear, every [`room::BIN_HZ`];
/// everything for what it is where there is nothing.
pub struct Weights(Option<[Vec<f32>; 2]>);

impl Weights {
    /// Every frequency for what it is.
    pub fn flat() -> Self {
        Self(None)
    }

    /// As it is heard in a room, with these gains on the notes and on what the room
    /// makes of them.
    pub fn heard(dry: f32, wet: f32) -> Self {
        Self(Some(room::spectra().each_ref().map(|back| {
            back.iter()
                .enumerate()
                .map(|(i, back)| ear(i as f32 * room::BIN_HZ) * (back * wet + dry).norm_sqr())
                .collect()
        })))
    }

    /// What the power at one frequency counts for, from where it is heard.
    pub fn at(&self, hz: f32, pan: f32) -> f32 {
        let Some(ears) = &self.0 else { return 1.0 };
        let place = (hz / room::BIN_HZ).round() as usize;
        let [left, right] = ears
            .each_ref()
            .map(|ear| ear.get(place).copied().unwrap_or(0.0));
        let (l, r) = sides(pan);
        left * l * l + right * r * r
    }

    /// What a tone counts for, from the power of each of its harmonics.
    pub fn tone(&self, harmonics: &[f32; HARMONICS], hz: f32, pan: f32) -> f32 {
        let powers = harmonics.iter().enumerate();
        powers
            .map(|(k, power)| power * self.at(hz * (k + 1) as f32, pan))
            .sum()
    }
}

/// The gain that brings a sound to `TARGET_LUFS`, from its power as it is heard in
/// each [`STRETCH_S`]; 1 for silence.
pub fn gain(powers: &[f32]) -> f32 {
    mean_heard(powers).map_or(1.0, |power| {
        10f32.powf((TARGET_LUFS + OFFSET_DB - 10.0 * power.log10()) / 20.0)
    })
}

/// The gain that plays a recording as loud as any piece, from its level in dBFS every
/// hundredth of a second. Its spectrum is not known here, and counts for little: a
/// voice lies where the ear's weighting is nearly flat.
pub fn gain_to_match(rms_db: &[f32]) -> f32 {
    let powers: Vec<f32> = rms_db
        .chunks(10)
        .map(|frames| {
            let power: f32 = frames.iter().map(|db| 10f32.powf(db / 10.0)).sum();
            // In both ears at once, where a voice of a piece is shared out between them.
            2.0 * power / frames.len() as f32
        })
        .collect();
    gain(&powers)
}

/// Mean power of a sound with its pauses left out of the reckoning, as the standard has
/// it, or `None` for silence.
fn mean_heard(powers: &[f32]) -> Option<f32> {
    let mean = |values: &[f32]| values.iter().sum::<f32>() / values.len().max(1) as f32;
    // Four tenths of a second at a time, or all there is.
    let block = powers.len().clamp(1, 4);
    let blocks: Vec<f32> = powers
        .windows(block)
        .map(mean)
        .filter(|p| *p > 1e-9)
        .collect();
    let gate = mean(&blocks) / 10.0;
    let kept: Vec<f32> = blocks.into_iter().filter(|p| *p > gate).collect();
    (!kept.is_empty()).then(|| mean(&kept))
}
