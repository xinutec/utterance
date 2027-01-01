//! How the settings go from the beginning of a take to its end: the same throughout, or
//! along a path.

use crate::params::{KNOBS, Params};

/// Frames between two looks at where the settings are: under a tenth of a second.
const STRIDE: usize = 8;

/// The settings at every frame of a take, and how long it takes to go by with them.
#[derive(Clone, Debug)]
pub struct Course {
    /// One for each stride, or a single one for all.
    strides: Vec<Params>,
    /// When each stride begins, and the last one ends. Empty where nothing changes.
    begins_s: Vec<f32>,
}

impl Course {
    /// The same throughout.
    pub fn steady(params: Params) -> Self {
        Self {
            strides: vec![params.sane()],
            begins_s: Vec::new(),
        }
    }

    /// Through `frames` frames, `hop_s` apart, asking for the settings as it goes: how far
    /// through the take, 0..1, and after how many seconds of music, since the pace may have
    /// changed on the way.
    pub fn along(frames: usize, hop_s: f32, mut settings: impl FnMut(f32, f32) -> Params) -> Self {
        let mut begins_s = vec![0.0f32];
        let mut now = 0.0f32;
        let strides: Vec<Params> = (0..frames.max(1))
            .step_by(STRIDE)
            .map(|from| {
                let params = settings(from as f32 / frames.max(1) as f32, now).sane();
                now += STRIDE as f32 * hop_s / params.pace;
                begins_s.push(now);
                params
            })
            .collect();
        Self { strides, begins_s }
    }

    /// The settings at a frame.
    pub fn at(&self, frame: usize) -> &Params {
        let last = self.strides.len() - 1;
        &self.strides[(frame / STRIDE).min(last)]
    }

    pub fn is_steady(&self) -> bool {
        self.begins_s.is_empty()
    }

    /// Most voices there are at any moment.
    pub fn most_voices(&self) -> usize {
        self.strides.iter().map(|p| p.voices).max().unwrap_or(0)
    }

    /// Most different notes there are at any moment.
    pub fn most_notes(&self) -> usize {
        self.strides.iter().map(|p| p.notes).max().unwrap_or(0)
    }

    /// The settings on the whole.
    pub fn mean(&self) -> Params {
        let count = self.strides.len() as f32;
        KNOBS.iter().fold(self.strides[0], |mean, knob| {
            let sum: f32 = self.strides.iter().map(|p| p.get(knob.name)).sum();
            mean.with(knob.name, sum / count)
        })
    }

    /// The fastest it gets.
    pub fn fastest(&self) -> f32 {
        self.strides.iter().map(|p| p.pace).fold(0.0, f32::max)
    }

    /// When a frame, or a moment between two, goes by.
    pub fn seconds(&self, frame: f32, hop_s: f32) -> f32 {
        if self.is_steady() {
            return frame * hop_s / self.strides[0].pace;
        }
        let stride = (frame.max(0.0) as usize / STRIDE).min(self.strides.len() - 1);
        let within = frame - (stride * STRIDE) as f32;
        self.begins_s[stride] + within * hop_s / self.strides[stride].pace
    }

    /// The frame that goes by at a moment, or how far between two: [`Self::seconds`] back.
    pub fn frame(&self, seconds: f32, hop_s: f32) -> f32 {
        if self.is_steady() {
            return seconds * self.strides[0].pace / hop_s;
        }
        let begun = self.begins_s.partition_point(|s| *s <= seconds);
        let stride = begun.saturating_sub(1).min(self.strides.len() - 1);
        let within = (seconds - self.begins_s[stride]) * self.strides[stride].pace / hop_s;
        (stride * STRIDE) as f32 + within
    }
}

impl From<Params> for Course {
    fn from(params: Params) -> Self {
        Self::steady(params)
    }
}
