//! Sound as it reaches a listener: samples, and how loud full scale is played.

/// Level a full-scale sine is played at, in dB SPL — the playback level ITU-R
/// BS.1387 assumes when none is given. Loud rather than quiet, so a difference
/// that only shows when turned up still counts.
pub const FULL_SCALE_DB: f32 = 92.0;

/// A piece of audio, one buffer per channel, all the same length.
#[derive(Clone, Debug)]
pub struct Audio {
    pub rate: u32,
    pub channels: Vec<Vec<f32>>,
}

impl Audio {
    /// Samples in the shortest channel.
    pub fn len(&self) -> usize {
        self.channels.iter().map(Vec::len).min().unwrap_or(0)
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    pub fn duration_s(&self) -> f32 {
        self.len() as f32 / self.rate as f32
    }
}
