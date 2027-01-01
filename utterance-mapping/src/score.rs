//! The score: the artefact between mapping and realisation, and the second
//! stable interface beside the voiceprint.
//!
//! **Frequencies are absolute, in hertz** — no degrees, no scale — so tuning
//! cannot leak into the synthesiser. By the time a score exists, every musical
//! decision is made. **What a score carries is the ceiling on how the music can
//! sound**: widening it is how the output gets richer.

use serde::{Deserialize, Serialize};

/// Relative amplitude per harmonic, starting at the fundamental.
pub type Spectrum = Vec<f32>;

/// One struck note, dying away from its first moment.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Event {
    pub start_s: f32,
    /// How long until it is gone.
    pub duration_s: f32,
    /// Absolute pitch. Whatever tuning produced it is already resolved.
    pub hz: f32,
    /// Relative loudness, 0..1.
    pub amplitude: f32,
    /// Where this note starts on the palette's dark-to-bright axis, 0..1.
    pub colour_from: f32,
    /// Where it has arrived by the end, interpolated across the note: a colour
    /// that moves is the difference between a tone and a drone.
    pub colour_to: f32,
}

/// A stretch of noise: a consonant, sounded. Not a flag on [`Event`]: a
/// consonant has no pitch and no place in a scale, and its own timing.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NoiseEvent {
    pub start_s: f32,
    pub duration_s: f32,
    /// Centre of the noise band, in Hz — where the speaker put the energy.
    pub centre_hz: f32,
    /// Width of that band, in Hz: narrow whistles, wide is air.
    pub bandwidth_hz: f32,
    /// Relative loudness, 0..1.
    pub amplitude: f32,
}

/// A continuously sounding field: the music as parameter streams rather than a
/// list of events.
///
/// A note is a quantiser — one value for its whole span — so a few dozen notes
/// keep a few per cent of what thousands of frames measured. Here every frame
/// contributes, silence is a quiet field rather than an absent one, and onsets'
/// weakness stops mattering because nothing asks for them.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Field {
    /// Seconds between frames of every series below.
    pub hop_s: f32,
    /// Frequency per voice per frame, in Hz. Outer index is the voice.
    pub voices: Vec<Vec<f32>>,
    /// Amplitude per voice per frame, 0..1, indexed the same way — separate, so
    /// a voice can fade without moving and move without changing level.
    pub gains: Vec<Vec<f32>>,
    /// Position on the palette's dark-to-bright axis per frame, shared by every
    /// voice.
    pub colour: Vec<f32>,
    /// Amplitude of the tone that is noise per frame, shared by every voice.
    pub breath: Vec<f32>,
}

impl Field {
    /// How many frames every series here holds.
    pub fn frames(&self) -> usize {
        self.colour.len()
    }

    /// What it is at these frames, and between them, as a field with `hop_s` from each to
    /// the next.
    pub fn read_at(&self, frames: &[f32], hop_s: f32) -> Self {
        let read = |series: &Vec<f32>| -> Vec<f32> {
            let value = |i: usize| series.get(i).or(series.last()).copied().unwrap_or(0.0);
            let between = |place: &f32| {
                let (from, over) = (place.max(0.0) as usize, place.max(0.0).fract());
                value(from) + (value(from + 1) - value(from)) * over
            };
            frames.iter().map(between).collect()
        };
        Self {
            hop_s,
            voices: self.voices.iter().map(read).collect(),
            gains: self.gains.iter().map(read).collect(),
            colour: read(&self.colour),
            breath: read(&self.breath),
        }
    }

    /// How many voices sound at once.
    pub fn voice_count(&self) -> usize {
        self.voices.len()
    }
}

/// Everything needed to render a piece.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Score {
    pub duration_s: f32,
    /// Spectra the colour axis interpolates between, ordered dark to bright.
    ///
    /// In the score, not chosen by the synthesiser: a derived tuning is only
    /// consonant for tones with the spectrum it was derived from. Ordered by
    /// centroid so `colour` means brightness — one axis a listener can name.
    pub palette: Vec<Spectrum>,
    /// How far a held voice wanders in cents, from the speaker's own pitch
    /// instability: a pitch held to the last digit sounds machine-made.
    pub detune_cents: f32,
    /// The continuously sounding part, where there is one. Rendered alongside
    /// [`Score::events`].
    pub field: Option<Field>,
    /// Discrete notes, for mappings that produce them. Ascending by start time.
    pub events: Vec<Event>,
    /// The consonants, ascending by start time.
    pub noise: Vec<NoiseEvent>,
    /// The room it sounds in, from 0, close and dry, to 1, a hall.
    pub space: f32,
}

/// Order spectra dark to bright by spectral centroid, the standard correlate of
/// perceived brightness.
pub fn order_by_brightness(mut spectra: Vec<Spectrum>) -> Vec<Spectrum> {
    spectra.sort_by(|a, b| centroid(a).total_cmp(&centroid(b)));
    spectra
}

/// Amplitude-weighted mean harmonic number of a spectrum.
pub fn centroid(spectrum: &[f32]) -> f32 {
    let total: f32 = spectrum.iter().sum();
    if total <= 0.0 {
        return 0.0;
    }
    spectrum
        .iter()
        .enumerate()
        .map(|(i, a)| (i + 1) as f32 * a)
        .sum::<f32>()
        / total
}
