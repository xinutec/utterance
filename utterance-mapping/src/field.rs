//! A voiceprint becomes a continuously sounding field: every frame read, as
//! parameter streams, nothing cut into events.
//!
//! - **f0** — the whole field transposes with it, heavily smoothed: prosody as
//!   slow harmonic drift.
//! - **vowel frontness** walks a root through the speaker's scale; **openness**
//!   spreads the voices around it; **F3** opens or clusters the top.
//! - **spectral flux** stirs the texture: rhythm without notes.
//! - **energy** sets loudness and how many voices are audible.
//! - **spectral centroid** sets the colour, in the speaker's brightness range.
//! - **aperiodicity** sets how much is breath — the whole voice's, and with
//!   `air` the high band's, where a breathy vowel shows.
//!
//! **Each stream moves one thing**, so the count is how many things can move
//! independently. And the voice moves the law, not the notes: the speaker's
//! pitch bends a tuning, their mouth chooses degrees in it, and nothing plays
//! what they said.

use utterance_analysis::voiceprint::Voiceprint;

use crate::compose::field_score;
use crate::params::{self, Params};
use crate::score::{Field, Score};
use crate::streams::Streams;
use crate::voice::Voice;

/// Voices the field sounds with by default: a texture, each voice still audible.
pub const VOICES: usize = 5;

/// Quietest the field ever falls, relative to its loudest moment: never silent,
/// or it is a sequence of events again, but low enough to be a rest.
pub(crate) const FLOOR: f32 = 0.02;

/// Build the continuously sounding field for a take, or `None` with no scale to
/// place voices in.
pub fn compose(vp: &Voiceprint, voice: &Voice) -> Option<Field> {
    compose_with(vp, voice, Params::default())
}

/// Build the field with the knobs set explicitly.
pub fn compose_with(vp: &Voiceprint, voice: &Voice, params: Params) -> Option<Field> {
    let params = params.sane();
    let tuning = params::bind_toward_equal(&voice.tuning, params.bind);
    let degrees = &tuning.degrees;
    // The octave duplicates the tonic, so it is not a separate choice.
    let choices = degrees.len().saturating_sub(1);
    if choices == 0 || vp.frame.count == 0 {
        return None;
    }

    let frames = vp.frame.count;

    let heard = Streams::read(vp, voice, params.air);

    let mut voices = vec![vec![0.0f32; frames]; params.voices];
    let mut gains = vec![vec![0.0f32; frames]; params.voices];

    for i in 0..frames {
        // The speaker's prosody as a slow transposition.
        let drift_octaves = heard.drift_octaves[i] * params.drift;
        let root_octaves = heard.front[i] * params.reach;
        let base = voice.tonic_hz * 2f32.powf(drift_octaves + root_octaves);

        // An open vowel spreads the voices apart, a closed one gathers them.
        let spread = 1.0 + heard.open[i];

        // F3 shapes the chord, centred on the speaker's range: high opens the
        // top, low clusters it.
        let skew = heard.mouth[i] * params.voicing;
        let top = (params.voices - 1).max(1) as f32;

        for v in 0..params.voices {
            // Scaled by height in the stack, so the root stays and the voicing
            // opens from the top.
            let lean = 1.0 + skew * (v as f32 / top);
            let raw = v as f32 * params.spacing as f32 * spread * lean;
            let step = (raw.max(0.0) as usize).min(choices * 2);
            let degree = degrees[step % choices];
            let octave = (step / choices) as f32;
            voices[v][i] = base * 2f32.powf(octave) * degree.ratio;

            gains[v][i] = voice_gain(heard.level[i], heard.stir[i], v, &params, 1.0);
        }
    }

    Some(Field {
        hop_s: vp.frame.hop_s,
        voices,
        gains,
        colour: heard.colour,
        breath: heard.breath,
    })
}

/// A whole score for this take: the field, plus the speaker's consonants.
pub fn score(vp: &Voiceprint, voice: &Voice) -> Score {
    score_with(vp, voice, Params::default())
}

/// The same, with the knobs set explicitly.
pub fn score_with(vp: &Voiceprint, voice: &Voice, params: Params) -> Score {
    let params = params.sane();
    field_score(vp, voice, params, compose_with(vp, voice, params))
}

/// How loud voice `v` of a continuous field is at one frame. Upper voices fade in
/// as the speaker gets louder and lift with a moving mouth; `weight` is any
/// per-voice balance a mapping adds. Shared by both continuous mappings, so they
/// differ only in harmony.
pub(crate) fn voice_gain(level: f32, stir: f32, v: usize, params: &Params, weight: f32) -> f32 {
    let top = (params.voices - 1).max(1) as f32;
    let reach = (level * params.voices as f32) - v as f32;
    let stirred = 1.0 + params.articulation * stir.clamp(0.0, 1.0) * (v as f32 / top);
    (level * reach.clamp(0.0, 1.0) * stirred * weight).max(if v == 0 { FLOOR } else { 0.0 })
}
