//! The voice as per-frame streams, before anything musical is decided: gaps
//! carried across, smoothing at each stream's timescale. Shared, because how to
//! read a voice is not aesthetic — an unvoiced frame has no measurement, not a
//! measurement of zero — so a mapping only chooses what to do with a stream.

use utterance_analysis::voiceprint::Voiceprint;

use crate::voice::Voice;

/// Frames the pitch drift is averaged over: two seconds, so what survives is
/// phrase-level declination rather than any word's pitch.
pub const DRIFT_FRAMES: usize = 200;

/// Frames the articulation streams are averaged over: about a syllable, so the
/// harmony follows articulation but one misfit formant frame cannot jolt it.
pub const ROOT_FRAMES: usize = 20;

/// Frames loudness is averaged over: 80 ms keeps the dynamics without
/// fluttering at the syllable rate.
pub const LEVEL_FRAMES: usize = 8;

/// Every stream the continuous mappings read, each smoothed at its own timescale
/// so the field moves at several rates at once. Built once here, so the mappings
/// hear the same voice and differ only in what they make of it.
pub struct Streams {
    /// Octaves the voice sits from its habitual pitch (the profile's tonic).
    /// Against the take's own median instead, a take spoken entirely higher
    /// would make identical music.
    pub drift_octaves: Vec<f32>,
    /// Vowel openness, 0..1.
    pub open: Vec<f32>,
    /// Vowel frontness, 0..1.
    pub front: Vec<f32>,
    /// Mouth shape from F3, -1..1 about the middle of the speaker's range.
    pub mouth: Vec<f32>,
    /// Tone colour, 0..1.
    pub colour: Vec<f32>,
    /// Loudness, 0..1.
    pub level: Vec<f32>,
    /// How fast the spectrum is changing. Smoothed least, or it becomes another
    /// loudness curve.
    pub stir: Vec<f32>,
    /// Fraction of the tone that is breath, with `air` applied ([`breath`]).
    pub breath: Vec<f32>,
}

impl Streams {
    /// Read `vp` as this speaker's voice.
    pub fn read(vp: &Voiceprint, voice: &Voice, air: f32) -> Self {
        let unit = |values: &[f32], window| -> Vec<f32> {
            smooth(values, window)
                .into_iter()
                .map(|v| v.clamp(0.0, 1.0))
                .collect()
        };
        let (open, front) = vowel(vp, voice);
        Self {
            drift_octaves: smooth(&filled(&vp.pitch.hz), DRIFT_FRAMES)
                .into_iter()
                .map(|hz| (hz / voice.tonic_hz).max(0.01).log2())
                .collect(),
            open: unit(&open, ROOT_FRAMES),
            front: unit(&front, ROOT_FRAMES),
            mouth: unit(&depth(vp, voice), ROOT_FRAMES)
                .into_iter()
                .map(|d| (d - 0.5) * 2.0)
                .collect(),
            colour: unit(&brightness(vp, voice), ROOT_FRAMES),
            level: smooth(&level(vp), LEVEL_FRAMES),
            stir: smooth(&vp.events.flux, LEVEL_FRAMES),
            breath: breath(vp, air),
        }
    }
}

/// Vowel position per frame as (openness, frontness), 0..1 in the speaker's
/// space. A gap carries the last position forward: a consonant does not move the
/// vowel to the middle of the chart.
pub fn vowel(vp: &Voiceprint, voice: &Voice) -> (Vec<f32>, Vec<f32>) {
    let mut open = vec![0.5f32; vp.frame.count];
    let mut front = vec![0.5f32; vp.frame.count];
    let (mut last_open, mut last_front) = (0.5f32, 0.5f32);

    for i in 0..vp.frame.count {
        if let (Some(Some(f1)), Some(Some(f2))) = (vp.formants.f1.get(i), vp.formants.f2.get(i)) {
            let (o, f) = voice.space.normalise(*f1, *f2);
            last_open = o.clamp(0.0, 1.0);
            last_front = f.clamp(0.0, 1.0);
        }
        open[i] = last_open;
        front[i] = last_front;
    }
    (open, front)
}

/// Mouth shape per frame, from F3, carried across gaps. Where F3 has no range the
/// stream sits at its middle, where it changes nothing.
pub fn depth(vp: &Voiceprint, voice: &Voice) -> Vec<f32> {
    let mut last = 0.5f32;
    (0..vp.frame.count)
        .map(|i| {
            if let Some(Some(f3)) = vp.formants.f3.get(i)
                && let Some(placed) = voice.space.depth(*f3)
            {
                last = placed;
            }
            last
        })
        .collect()
}

/// Tone colour per frame, from the spectral centroid of voiced frames only,
/// carried across gaps — a consonant would flash the field white. Without a
/// brightness range it holds still rather than borrowing another stream.
pub fn brightness(vp: &Voiceprint, voice: &Voice) -> Vec<f32> {
    let Some(range) = voice.brightness else {
        return vec![0.5; vp.frame.count];
    };

    let mut last = 0.5f32;
    (0..vp.frame.count)
        .map(|i| {
            let voiced = vp.pitch.hz.get(i).copied().flatten().is_some();
            if let (true, Some(centroid)) = (voiced, vp.texture.centroid_hz.get(i)) {
                last = range.place(*centroid);
            }
            last
        })
        .collect()
}

/// Pitch per frame with unvoiced gaps carried across, so consonants do not drag
/// the drift to zero.
pub fn filled(hz: &[Option<f32>]) -> Vec<f32> {
    let first = hz.iter().flatten().copied().next().unwrap_or(1.0);
    let mut last = first;
    hz.iter()
        .map(|h| {
            if let Some(v) = *h {
                last = v;
            }
            last
        })
        .collect()
}

/// The take's loudest frame, in dBFS.
pub fn loudest_db(vp: &Voiceprint) -> f32 {
    vp.rms_db.iter().copied().fold(f32::NEG_INFINITY, f32::max)
}

/// A level in dBFS as a linear amplitude relative to `loudest_db` — relative, so
/// a quiet recording has the same dynamics as a loud one.
pub fn relative_amplitude(db: f32, loudest_db: f32) -> f32 {
    10f32.powf((db - loudest_db) / 20.0)
}

/// The energy envelope as a linear 0..1, relative to the take's loudest moment.
pub fn level(vp: &Voiceprint) -> Vec<f32> {
    let loudest = loudest_db(vp);
    vp.rms_db
        .iter()
        .map(|&db| relative_amplitude(db, loudest).clamp(0.0, 1.0))
        .collect()
}

/// Breath fraction at one frame, from how periodic the voice was there.
fn breath_at(vp: &Voiceprint, i: usize) -> f32 {
    breath_from(vp.pitch.aperiodicity.get(i).copied().unwrap_or_default())
}

/// An aperiodicity as a breath fraction: none when periodic, at most 0.3 so a
/// tone stays a tone.
fn breath_from(aperiodicity: f32) -> f32 {
    (aperiodicity / 0.6).clamp(0.0, 1.0) * 0.3
}

/// Breath per frame. The whole voice's aperiodicity sets it, which is breath in
/// the consonants and pauses and next to none in a vowel; `air` adds the high
/// band's, where a breathy vowel shows. Each frame takes the more breathy of the
/// two, so `air` can only add breath, and at 0 nothing changes.
pub fn breath(vp: &Voiceprint, air: f32) -> Vec<f32> {
    // Carried across unvoiced gaps, from none: a take that opens on a consonant
    // has no vowel to borrow breath from yet.
    let mut last = 0.0f32;
    let high: Vec<f32> = (0..vp.frame.count)
        .map(|i| {
            if let Some(Some(a)) = vp.pitch.high_band_aperiodicity.get(i) {
                last = *a;
            }
            last
        })
        .collect();
    smooth(&high, LEVEL_FRAMES)
        .iter()
        .enumerate()
        .map(|(i, a)| breath_at(vp, i).max(air * breath_from(*a)))
        .collect()
}

/// Centred moving average over `window` frames: trailing would make the music
/// answer the voice rather than accompany it.
pub fn smooth(values: &[f32], window: usize) -> Vec<f32> {
    if values.is_empty() || window <= 1 {
        return values.to_vec();
    }
    let half = window / 2;
    (0..values.len())
        .map(|i| {
            let lo = i.saturating_sub(half);
            let hi = (i + half + 1).min(values.len());
            values[lo..hi].iter().sum::<f32>() / (hi - lo) as f32
        })
        .collect()
}
