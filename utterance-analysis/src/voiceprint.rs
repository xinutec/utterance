//! The voiceprint: everything analysis knows about a recording, and the one
//! artefact whose shape must stay stable. A plain document, so it can be diffed,
//! kept as a fixture and plotted without the analyser. No notes, no scale, no
//! beat: those are the mapping layer's decisions.

use std::ops::Range;

use serde::{Deserialize, Serialize};

use crate::frame::Frame;
use crate::stats::quantile;
use crate::texture::Texture;

/// Identifies the analyser. **Bump it for any change that alters the output —
/// the algorithm as much as the shape**: a shape change fails on deserialise, an
/// algorithm change is silent.
pub const SCHEMA_VERSION: u32 = 11;

/// What the recording was before analysis normalised it.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
#[serde(rename_all = "camelCase")]
pub struct Source {
    pub sample_rate_hz: u32,
    pub channels: u16,
    pub duration_s: f32,
    /// Highest absolute sample in the source, 0..1.
    pub peak: f32,
    /// Fraction of source samples pinned at full scale, measured before
    /// resampling rounds the flat tops off.
    pub clipped_fraction: f32,
}

/// Fraction of pinned samples above which a recording is called clipped: one
/// sample at full scale is chance, a tenth of a percent is a too-hot input.
pub const CLIPPING_FRACTION: f32 = 0.001;

impl Source {
    /// Whether the recording was driven into the rails — distortion in exactly
    /// the partial amplitudes a tuning is derived from.
    pub fn is_clipped(&self) -> bool {
        self.clipped_fraction > CLIPPING_FRACTION
    }
}

/// The frame grid every per-frame series below is indexed by.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
#[serde(rename_all = "camelCase")]
pub struct FrameGrid {
    /// Rate the analysis ran at, after resampling.
    pub analysis_rate_hz: u32,
    /// Seconds between consecutive frames.
    pub hop_s: f32,
    /// Length of every per-frame series in this document.
    pub count: usize,
}

/// Prosodic contour, one entry per frame.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
#[serde(rename_all = "camelCase")]
pub struct Pitch {
    /// Fundamental per frame; `null` where unvoiced, so a mean cannot silently
    /// include it.
    pub hz: Vec<Option<f32>>,
    /// YIN's normalised difference at the chosen lag, for every frame — the
    /// continuous measurement behind the voicing decision.
    pub aperiodicity: Vec<f32>,
    /// The same question asked of 2–6 kHz alone, on voiced frames only — `null`
    /// elsewhere. A breathy voice is periodic low and noisy high, which the
    /// full-band figure, dominated by the low harmonics, barely registers.
    pub high_band_aperiodicity: Vec<Option<f32>>,
}

impl Pitch {
    /// Fraction of frames that carry a fundamental: near zero usually means the
    /// input is noise.
    pub fn voiced_fraction(&self) -> f32 {
        if self.hz.is_empty() {
            return 0.0;
        }
        self.hz.iter().filter(|h| h.is_some()).count() as f32 / self.hz.len() as f32
    }
}

/// Vocal-tract resonances, one entry per frame. F1 against F2 is the space vowels
/// live in, and what the harmony mappings read. `null` where the frame gives no
/// usable estimate.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
#[serde(rename_all = "camelCase")]
pub struct Formants {
    pub f1: Vec<Option<f32>>,
    pub f2: Vec<Option<f32>>,
    pub f3: Vec<Option<f32>>,
}

impl Formants {
    /// Frames where both F1 and F2 are known, as `(f1, f2)` pairs: the vowel-space
    /// trajectory.
    pub fn vowel_space(&self) -> Vec<(f32, f32)> {
        self.f1
            .iter()
            .zip(&self.f2)
            .filter_map(|(a, b)| Some(((*a)?, (*b)?)))
            .collect()
    }
}

/// Event structure. Not yet a rhythm — see `docs/architecture.md`.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
#[serde(rename_all = "camelCase")]
pub struct Events {
    /// Normalised spectral flux per frame, 0..1 — the continuous curve.
    pub flux: Vec<f32>,
    /// Frame indices picked as onsets from that curve.
    pub onset_frames: Vec<Frame>,
    /// The same onsets in seconds, so a consumer does not have to know the hop.
    pub onset_times_s: Vec<f32>,
}

/// Everything the analyser extracted from one recording.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
#[serde(rename_all = "camelCase")]
pub struct Voiceprint {
    pub schema_version: u32,
    pub source: Source,
    pub frame: FrameGrid,
    pub pitch: Pitch,
    pub formants: Formants,
    /// Per-frame RMS in dBFS, floored at -100.
    pub rms_db: Vec<f32>,
    pub events: Events,
    /// The take's harmonic series, where it held a pitch long enough to have one
    /// — for the recording as a whole, not per frame.
    pub partials: crate::partials::Partials,
    /// The shape of the noise, per frame — mostly interesting where unvoiced.
    pub texture: Texture,
}

/// How far below the loudest of a voice, in decibels, what has a pitch still is that voice.
/// What is softer is the music somebody sings over, out of a loudspeaker.
const SOFT_DB: f32 = 20.0;

/// Seconds of quiet that part a knock from a voice. What comes sooner runs into it: a breath,
/// a consonant, somebody who whispers before they sing.
const PAUSE_S: f32 = 0.5;

impl Voiceprint {
    /// Where the voice is in it, in seconds: from its first pitch to its last, with what is as
    /// loud and runs into that or out of it, or all of it where there is no pitch. Not by how
    /// loud it is alone: a room is at times as loud as the end of a phrase, and a hand on its
    /// way to a button is louder.
    pub fn voice_s(&self) -> Range<f32> {
        let frames = || self.pitch.hz.iter().zip(&self.rms_db);
        let sung = frames().filter(|(hz, _)| hz.is_some());
        let sung: Vec<f32> = sung.map(|(_, db)| *db).collect();
        let limit = quantile(&sung, 0.99).unwrap_or_default() - SOFT_DB;
        // Every frame that is not too soft, and whether it has a pitch.
        let loud: Vec<(usize, bool)> = (frames().enumerate())
            .filter(|(_, (_, db))| **db >= limit)
            .map(|(frame, (hz, _))| (frame, hz.is_some()))
            .collect();
        let pitched = |(_, pitched): &(usize, bool)| *pitched;
        let ends = loud.iter().position(pitched);
        let Some((first, last)) = ends.zip(loud.iter().rposition(pitched)) else {
            return 0.0..self.source.duration_s;
        };
        // Outwards from there, until there is a pause.
        let pause = (PAUSE_S / self.frame.hop_s) as usize;
        let runs_on = |two: &&[(usize, bool)]| two[1].0 - two[0].0 <= pause;
        let before = loud[..=first].windows(2).rev().take_while(runs_on);
        let after = loud[last..].windows(2).take_while(runs_on);
        let (from, to) = (first - before.count(), last + after.count());
        let at = |i: usize| Frame(i).time_s(self.frame.hop_s);
        at(loud[from].0)..at(loud[to].0 + 1)
    }

    /// A stretch of it, in seconds, as if no more than that had been recorded. But what was
    /// measured of all of it at once, like its spectrum, stays what it is.
    pub fn between(&self, stretch: Range<f32>) -> Self {
        let FrameGrid { hop_s, count, .. } = self.frame;
        let long_s = self.source.duration_s;
        let (from_s, to_s) = (stretch.start.clamp(0.0, long_s), stretch.end.min(long_s));
        let frame = |seconds: f32| ((seconds / hop_s).round() as usize).min(count);
        let from = frame(from_s);
        // The last frame is no whole one.
        let to = if to_s < long_s { frame(to_s) } else { count }.max(from);
        let onsets = self.events.onset_frames.iter();
        let onset_frames: Vec<Frame> = onsets
            .filter(|onset| (from..to).contains(&onset.0))
            .map(|onset| Frame(onset.0 - from))
            .collect();
        Self {
            schema_version: self.schema_version,
            source: Source {
                duration_s: (to_s - from_s).max(0.0),
                ..self.source.clone()
            },
            frame: FrameGrid {
                count: to - from,
                ..self.frame.clone()
            },
            pitch: Pitch {
                hz: some(&self.pitch.hz, from, to),
                aperiodicity: some(&self.pitch.aperiodicity, from, to),
                high_band_aperiodicity: some(&self.pitch.high_band_aperiodicity, from, to),
            },
            formants: Formants {
                f1: some(&self.formants.f1, from, to),
                f2: some(&self.formants.f2, from, to),
                f3: some(&self.formants.f3, from, to),
            },
            rms_db: some(&self.rms_db, from, to),
            events: Events {
                flux: some(&self.events.flux, from, to),
                onset_times_s: onset_frames.iter().map(|f| f.time_s(hop_s)).collect(),
                onset_frames,
            },
            partials: self.partials.clone(),
            texture: Texture {
                centroid_hz: some(&self.texture.centroid_hz, from, to),
                flatness: some(&self.texture.flatness, from, to),
                tilt_db_per_octave: some(&self.texture.tilt_db_per_octave, from, to),
            },
        }
    }
}

/// The values of some frames of a series.
fn some<T: Clone>(all: &[T], from: usize, to: usize) -> Vec<T> {
    all.iter().skip(from).take(to - from).cloned().collect()
}
