//! Harmony as a walk across the speaker's own harmonic lattice.
//!
//! In `field` the voice stack slides with the vowel, so no chord stays long
//! enough to be heard in a tuning — that takes about a second. Here the vowel
//! space maps onto a lattice spanned by two of the speaker's consonances
//! ([`crate::lattice`]), and position is quantised to a triangle:
//!
//! - **Chords hold** while the mouth stays in one triangle, as every other
//!   stream keeps moving underneath.
//! - **Changes are small**: neighbouring triangles share two pitches, so the
//!   harmony holds two voices and steps one.
//!
//! Still continuous tracking: the harmony is quantised, not the time.

use utterance_analysis::voiceprint::Voiceprint;

use crate::course::Course;
use crate::lattice::{Lattice, Triangle, Walk};
use crate::params::{Params, bind_cents};
use crate::score::Field;
use crate::streams::{Streams, frames};
use crate::voice::Voice;
use crate::voicing::{aim, aims, gain, glide_by, lay};

/// Cells of lattice a vowel crosses at `reach = 1`: a handful of chords from one
/// extreme to the other, rather than one or dozens.
const CELLS_PER_REACH: f32 = 3.0;

/// How far the mouth shape may tip the chord's weight, at `voicing = 1`: the far
/// end drops to 40% and never silences, or the mouth would decide the voice
/// count.
const LEAN: f32 = 0.6;

/// How strict a beat is that the chords wait for, and how long after one the mouth has come to
/// where it was going, in seconds.
const KEPT: f32 = 0.5;
const ARRIVAL_S: f32 = 0.1;

/// Different notes in a chord. The triangle's three, then its nearest neighbours,
/// which make it a seventh chord and then a ninth: past that it is a cluster.
fn chord_size(params: &Params) -> usize {
    match params.notes {
        ..=5 => 3,
        6..=9 => 4,
        _ => 5,
    }
}

/// Which triangle the harmony is in, frame by frame — the walk, separated from
/// the chord so `src/bin/dwell.rs` measures the real thing. `None` exactly where
/// [`compose`] is.
pub fn harmonic_path(vp: &Voiceprint, voice: &Voice, params: Params) -> Option<Vec<Triangle>> {
    let course = Course::steady(params);
    // A plane-less voice's reason is reported by the route.
    Lattice::from_tuning(&voice.tuning).ok()?;
    walk(vp, &Streams::read(vp, voice, &course), &course)
}

/// The walk the vowel takes across the lattice, one triangle per frame, or `None`
/// for a take with no frames.
fn walk(vp: &Voiceprint, heard: &Streams, course: &Course) -> Option<Vec<Triangle>> {
    // Stateful — holding a chord means remembering it — and still deterministic.
    let position = |i: usize| {
        let span = CELLS_PER_REACH * course.at(i).reach;
        ((heard.front[i] - 0.5) * span, (heard.open[i] - 0.5) * span)
    };
    if vp.frame.count == 0 {
        return None;
    }
    let (x0, y0) = position(0);
    let mut walk = Walk::start(x0, y0);
    Some(
        (0..vp.frame.count)
            .map(|i| {
                let (x, y) = position(i);
                let params = course.at(i);
                walk.step(x, y, params.hold, frames(vp, params.settle))
            })
            .collect(),
    )
}

/// The same walk with a step at every beat and none between, where the beat is kept more than
/// the speaker's own time.
fn on_the_beat(path: Vec<Triangle>, course: &Course, hop_s: f32) -> Vec<Triangle> {
    let Some((beat, _)) = course.beat().filter(|(_, strict)| *strict >= KEPT) else {
        return path;
    };
    let count = |i: usize| beat.count(course.seconds(i as f32, hop_s));
    // What the mouth has come to shortly after: a syllable sets in on its way there.
    let arrived = (ARRIVAL_S / hop_s) as usize;
    let mut held = path.first().copied();
    (0..path.len())
        .filter_map(|i| {
            if i > 0 && count(i) != count(i - 1) {
                held = path.get(i + arrived).or(path.last()).copied();
            }
            held
        })
        .collect()
}

/// The lattice field, or `None` when the voice spans no plane
/// ([`Lattice::from_tuning`]) or the take has nothing in it.
pub fn compose(vp: &Voiceprint, voice: &Voice, heard: &Streams, course: &Course) -> Option<Field> {
    let lattice = Lattice::from_tuning(&voice.tuning).ok()?;
    let path = walk(vp, heard, course)?;
    let path = on_the_beat(path, course, vp.frame.hop_s);
    let count = course.most_voices();

    let voiced = |here: &Triangle, params: &Params| {
        // Bound here, on the note that sounds: each moves at most a quarter tone
        // and the chord is untouched.
        let chord: Vec<f32> = here
            .ring(chord_size(params))
            .into_iter()
            .map(|(x, y)| bind_cents(lattice.pitch_class(x, y), params.bind))
            .collect();
        let mut laid = lay(&aims(params.voices, params.spread), &chord);
        // Whoever is silent keeps above the rest, at the distance it aims for.
        let aim = |v: usize| aim(v, params.voices, params.spread);
        let top = laid.last().copied().unwrap_or_default();
        let above = (laid.len()..count).map(|v| top + aim(v) - aim(params.voices.max(1) - 1));
        laid.extend(above.collect::<Vec<f32>>());
        laid
    };
    // What a chord depends on besides where the mouth is.
    let laying = |p: &Params| (chord_size(p), p.voices, p.spread);
    let mut chord = Vec::new();
    let mut lines = vec![Vec::with_capacity(path.len()); count];
    for (i, here) in path.iter().enumerate() {
        let params = course.at(i);
        if i == 0 || *here != path[i - 1] || laying(params) != laying(course.at(i - 1)) {
            chord = voiced(here, params);
        }
        for (line, cents) in lines.iter_mut().zip(&chord) {
            line.push(*cents);
        }
    }

    Some(Field {
        hop_s: vp.frame.hop_s,
        voices: lines
            .iter()
            .map(|line| {
                glide_by(line, vp.frame.hop_s, |i| course.at(i).smooth)
                    .iter()
                    .zip(&heard.drift_octaves)
                    .enumerate()
                    // The speaker's prosody as a slow transposition.
                    .map(|(i, (cents, octaves))| {
                        let drift = course.at(i).drift;
                        voice.tonic_hz * 2f32.powf(cents / 1200.0 + octaves * drift)
                    })
                    .collect()
            })
            .collect(),
        gains: (0..count)
            .map(|v| {
                (0..path.len())
                    .map(|i| {
                        // F3 tips the chord's weight rather than its spelling: pitch
                        // here moves in lattice steps, so F3 reaching the harmony
                        // would be silent and then jump, where balance is
                        // continuous. About the middle, so the overall loudness
                        // stays the envelope's.
                        let params = course.at(i);
                        let top = params.voices.saturating_sub(1).max(1) as f32;
                        let lean = heard.mouth[i] * params.voicing;
                        let weight = 1.0 + LEAN * lean * (v as f32 / top - 0.5) * 2.0;
                        gain(heard, i, v, course, weight)
                    })
                    .collect()
            })
            .collect(),
        colour: heard.colour.clone(),
        breath: heard.breath.clone(),
    })
}
