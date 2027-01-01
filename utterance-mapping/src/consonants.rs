//! The unvoiced stretches of a take as noise, one burst per run of noise-like
//! frames, keeping the speaker's own consonant timing — the fastest structural layer
//! in speech.

use utterance_analysis::voiceprint::Voiceprint;

use crate::score::NoiseEvent;
use crate::streams::level;

/// Flatness above which a frame counts as noise rather than tone.
///
/// Set on real speech with [`NOISE_FLOOR`], counting selected runs centred below
/// 1.5 kHz (room, not voice): **strict about shape, lenient about level**.
/// Quietness is a property consonants genuinely have, so screening hard on level
/// throws away the real ones first.
const NOISE_FLATNESS: f32 = 0.20;

/// Shortest run of noise worth sounding (30 ms): discards the stray frames at
/// the edge of every voiced stretch, which would sound as clicks.
const MIN_NOISE_FRAMES: usize = 3;

/// Longest a run of noise is sounded, in seconds: silence is as flat as a
/// fricative, and no consonant lasts a second.
const MAX_NOISE_S: f32 = 0.5;

/// Quietest noise run kept, relative to the loudest moment (about 36 dB down):
/// a fricative is far quieter than a stressed vowel. See [`NOISE_FLATNESS`].
const NOISE_FLOOR: f32 = 0.015;

/// Bandwidth given to a fully flat frame, in Hz: flatness maps a peaked spectrum
/// to a narrow band that whistles and a flat one to air.
const MAX_NOISE_BANDWIDTH_HZ: f32 = 4_000.0;

/// The narrowest band, so a highly tonal frame still sounds like something.
const MIN_NOISE_BANDWIDTH_HZ: f32 = 250.0;

/// The consonants of a take, `loudness` times as loud as they were spoken, by the frame they begin at.
pub fn compose(vp: &Voiceprint, loudness: impl Fn(usize) -> f32) -> Vec<NoiseEvent> {
    let level = level(vp);
    let flatness = &vp.texture.flatness;
    let voiced = &vp.pitch.hz;

    let mut out = Vec::new();
    let mut run: Option<usize> = None;

    for i in 0..=flatness.len() {
        let noisy = i < flatness.len()
            && voiced.get(i).copied().flatten().is_none()
            && flatness[i] >= NOISE_FLATNESS;

        match (noisy, run) {
            (true, None) => run = Some(i),
            (false, Some(start)) => {
                let loudness = loudness(start);
                if loudness > 0.0
                    && let Some(mut event) = burst(vp, start, i, &level)
                {
                    event.amplitude *= loudness;
                    out.push(event);
                }
                run = None;
            }
            _ => {}
        }
    }
    out
}

/// One run of noise frames as an event, if it is worth sounding.
fn burst(vp: &Voiceprint, start: usize, end: usize, level: &[f32]) -> Option<NoiseEvent> {
    if end - start < MIN_NOISE_FRAMES {
        return None;
    }

    // Loudest frame, not the mean: a plosive is a burst followed by nothing.
    let amplitude = level[start..end].iter().copied().fold(0.0f32, f32::max);
    if amplitude < NOISE_FLOOR {
        return None;
    }

    let span = (end - start) as f32;
    let mean = |series: &[f32]| series[start..end].iter().sum::<f32>() / span;
    let flat = mean(&vp.texture.flatness).clamp(0.0, 1.0);

    Some(NoiseEvent {
        start_s: start as f32 * vp.frame.hop_s,
        duration_s: (span * vp.frame.hop_s).min(MAX_NOISE_S),
        centre_hz: mean(&vp.texture.centroid_hz),
        bandwidth_hz: MIN_NOISE_BANDWIDTH_HZ
            + (MAX_NOISE_BANDWIDTH_HZ - MIN_NOISE_BANDWIDTH_HZ) * flat,
        amplitude,
    })
}
