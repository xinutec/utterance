//! A voiceprint becomes a continuously sounding field: every frame read, as
//! parameter streams, nothing cut into events.
//!
//! - **f0** — the whole field transposes with it, heavily smoothed: prosody as
//!   slow harmonic drift.
//! - **vowel frontness** slides the root; **openness** spreads the voices above it;
//!   **F3** pulls the top away or in.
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

use crate::params::{Params, bind_scale};
use crate::score::Field;
use crate::streams::{Streams, frames};
use crate::voice::Voice;
use crate::voicing::{Held, aims, gain, glide};

/// Voices the field sounds with by default: a texture, each voice still audible.
pub const VOICES: usize = 5;

/// How far an open vowel spreads the voices and a closed one gathers them, as a
/// share of the spread between.
const OPENING: f32 = 0.35;

/// The same for the lips, at the top voice and `voicing = 1`.
const LEAN: f32 = 0.4;

/// Widest the voices are laid out, in octaves, so none climbs out of hearing.
const MAX_SPAN: f32 = 4.0;

/// The continuously sounding field for a take, or `None` for a take with nothing
/// in it.
pub fn compose(vp: &Voiceprint, voice: &Voice, heard: &Streams, params: &Params) -> Option<Field> {
    let count = vp.frame.count;
    if count == 0 {
        return None;
    }
    let scale = bind_scale(&voice.tuning.scale(params.notes), params.bind);
    // The scale carries on above the octave, note after note.
    let note = |n: usize| 1200.0 * (n / scale.len()) as f32 + scale[n % scale.len()].cents;
    // How many notes up a height is, between them included.
    let position = |cents: f32| {
        let octave = (cents / 1200.0).floor();
        let within = cents - 1200.0 * octave;
        let below = scale.iter().rposition(|d| d.cents <= within).unwrap_or(0);
        let base = octave as usize * scale.len() + below;
        base as f32 + (cents - note(base)) / (note(base + 1) - note(base))
    };

    let aims = aims(params.voices, params.spread);
    let top = params.voices.saturating_sub(1).max(1) as f32;
    let dwell = frames(vp, params.settle);
    let mut held: Vec<Held> = Vec::new();
    let mut lines = vec![vec![0.0f32; count]; params.voices];
    let mut gains = vec![vec![0.0f32; count]; params.voices];

    for i in 0..count {
        let opened = 1.0 + OPENING * (heard.open[i] - 0.5) * 2.0;
        let skew = LEAN * heard.mouth[i] * params.voicing;
        let mut below: Option<usize> = None;
        for (v, aim) in aims.iter().enumerate() {
            // The lips by height in the stack, so the root stays and the chord
            // opens from the top.
            let height = (aim * opened * (1.0 + skew * v as f32 / top)).min(1200.0 * MAX_SPAN);
            let place = position(height.max(0.0));
            if i == 0 {
                held.push(Held::at(place));
            }
            let mine = held[v].step(place, params.hold, dwell);
            // Never two voices on one note: that is one voice, twice as loud.
            let mine = below.map_or(mine, |b| mine.max(b + 1));
            below = Some(mine);
            lines[v][i] = note(mine);
            gains[v][i] = gain(heard, i, v, params, 1.0);
        }
    }

    // The root slides with the vowel and drifts with the pitch, and carries the
    // whole stack along.
    let root =
        |i: usize| heard.drift_octaves[i] * params.drift + (heard.front[i] - 0.5) * params.reach;
    Some(Field {
        hop_s: vp.frame.hop_s,
        voices: lines
            .iter()
            .map(|line| {
                glide(line, vp.frame.hop_s, params)
                    .iter()
                    .enumerate()
                    .map(|(i, cents)| voice.tonic_hz * 2f32.powf(cents / 1200.0 + root(i)))
                    .collect()
            })
            .collect(),
        gains,
        colour: heard.colour.clone(),
        breath: heard.breath.clone(),
    })
}
