//! How the settings go from the beginning of a take to its end: the same throughout, or
//! along a path.

use utterance_analysis::voiceprint::Voiceprint;

use crate::beat::{Beat, Moment, syllables};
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
    /// The beat it is set to, and how strictly, 0..1.
    beat: Option<(Beat, f32)>,
}

impl Course {
    /// The same throughout.
    pub fn steady(params: Params) -> Self {
        let params = params.sane();
        Self {
            strides: vec![params],
            singing: vec![params.voices as f32],
            begins_s: Vec::new(),
            beat: None,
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
            beat: None,
        }
    }

    /// The same for this take, on a beat as strictly as its settings say: one there is
    /// already, or else the one it is nearest to.
    pub fn on(self, vp: &Voiceprint, beat: Option<Beat>) -> Self {
        let strict = self.strides[0].beat;
        if strict <= 0.0 {
            return self;
        }
        let (count, hop_s) = (vp.frame.count, vp.frame.hop_s);
        let mut course = if self.is_steady() {
            Self::along(count, hop_s, |_, _| self.strides[0])
        } else {
            self
        };
        let moments: Vec<Moment> = syllables(vp)
            .iter()
            .map(|s| (course.seconds(s.frame as f32, hop_s), s.weight))
            .collect();
        let lasts_s = course.lasts_s(vp);
        let beat = beat.unwrap_or_else(|| Beat::nearest(&moments, lasts_s));
        let set = beat.set(&moments, lasts_s);
        for at_s in &mut course.begins_s {
            *at_s += strict * (set.seconds(*at_s) - *at_s);
        }
        course.beat = Some((beat, strict));
        course
    }

    /// Seconds the whole of a take goes by in.
    pub fn lasts_s(&self, vp: &Voiceprint) -> f32 {
        self.seconds(vp.source.duration_s / vp.frame.hop_s, vp.frame.hop_s)
    }

    /// The beat it keeps, and how strictly.
    pub fn beat(&self) -> Option<(Beat, f32)> {
        self.beat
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
        let (from, to) = (self.begins_s[stride], self.begins_s[stride + 1]);
        from + (to - from) * (frame / STRIDE as f32 - stride as f32)
    }

    /// The frame that goes by at a moment, or how far between two: [`Self::seconds`] back.
    pub fn frame(&self, seconds: f32, hop_s: f32) -> f32 {
        if self.is_steady() {
            return seconds * self.strides[0].pace / hop_s;
        }
        let begun = self.begins_s.partition_point(|s| *s <= seconds);
        let stride = begun.saturating_sub(1).min(self.strides.len() - 1);
        let (from, to) = (self.begins_s[stride], self.begins_s[stride + 1]);
        (stride as f32 + (seconds - from) / (to - from).max(f32::MIN_POSITIVE)) * STRIDE as f32
    }
}

impl From<Params> for Course {
    fn from(params: Params) -> Self {
        Self::steady(params)
    }
}
