//! How the settings go from the beginning of a take to its end: the same throughout, or
//! along a path.

use crate::params::{KNOBS, Params};
use crate::streams::smooth;

/// Frames between two looks at where the settings are. A line of a piece has a point as
/// often, so nothing is heard to go in steps.
const STRIDE: usize = 2;

/// Looks that every setting is averaged over, which is a quarter of a second: a finger that
/// jumps is heard to slide, and a voice that joins in to swell.
const SLID: usize = 13;

/// Looks by which a voice goes to its note before it can be heard, and stays on it after: as
/// long as the slowest slide from one note to the next.
const EARLY: usize = 12;

/// The settings at every frame of a take, and how long it takes to go by with them.
#[derive(Clone, Debug)]
pub struct Course {
    /// One for each stride, or a single one for all.
    strides: Vec<Params>,
    /// How many voices sing, parts of one included, as often.
    singing: Vec<f32>,
    /// When each stride begins, and the last one ends. Empty where nothing changes.
    begins_s: Vec<f32>,
}

impl Course {
    /// The same throughout.
    pub fn steady(params: Params) -> Self {
        let params = params.sane();
        Self {
            strides: vec![params],
            singing: vec![params.voices as f32],
            begins_s: Vec::new(),
        }
    }

    /// Through `frames` frames, `hop_s` apart, asking for the settings as it goes: how far
    /// through the take, 0..1, and after how many seconds of music, since the pace may have
    /// changed on the way.
    pub fn along(frames: usize, hop_s: f32, mut settings: impl FnMut(f32, f32) -> Params) -> Self {
        let lasts = |params: &Params| STRIDE as f32 * hop_s / params.pace;
        let mut now = 0.0f32;
        let asked: Vec<Params> = (0..frames.max(1))
            .step_by(STRIDE)
            .map(|from| {
                let params = settings(from as f32 / frames.max(1) as f32, now).sane();
                now += lasts(&params);
                params
            })
            .collect();
        let mut strides = asked.clone();
        for knob in KNOBS {
            let values: Vec<f32> = asked.iter().map(|p| p.get(knob.name)).collect();
            for (params, value) in strides.iter_mut().zip(smooth(&values, SLID)) {
                *params = params.with(knob.name, value);
            }
        }
        // No voice is heard on its way to where it joins in.
        let voices: Vec<f32> = asked.iter().map(|p| p.voices as f32).collect();
        for (i, params) in strides.iter_mut().enumerate() {
            let near = SLID / 2 + EARLY;
            let about = i.saturating_sub(near)..(i + near + 1).min(asked.len());
            params.voices = asked[about].iter().map(|p| p.voices).max().unwrap_or(0);
        }
        let mut begins_s = vec![0.0f32];
        begins_s.extend(strides.iter().scan(0.0f32, |now, params| {
            *now += lasts(params);
            Some(*now)
        }));
        Self {
            strides,
            singing: smooth(&voices, SLID),
            begins_s,
        }
    }

    fn stride(&self, frame: usize) -> usize {
        (frame / STRIDE).min(self.strides.len() - 1)
    }

    /// The settings at a frame.
    pub fn at(&self, frame: usize) -> &Params {
        &self.strides[self.stride(frame)]
    }

    /// How many voices sing at a frame: between two counts, one of them is joining in or
    /// leaving.
    pub fn singing(&self, frame: usize) -> f32 {
        self.singing[self.stride(frame)]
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
        let stride = self.stride(frame.max(0.0) as usize);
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
