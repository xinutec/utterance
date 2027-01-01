//! A voiceprint becomes struck notes that ring: the `notes` mapping.
//!
//! - **when**: at a detected onset, and where the voice slides to another note
//!   without one — a held phrase has no onsets in it and is not one note long
//! - **which note**: from where the vowel sat front to back in the speaker's own
//!   vowel space; **which octave**: from open to closed, an open vowel low
//! - **how loud**: from the loudness it leads to
//! - **what colour**: from the voice's own brightness, there and as it moves on
//!
//! The weak link is the first: an onset means *the spectrum changed*, not *a
//! syllable began*, so the rhythm is only loosely the speaker's until the stress
//! hierarchy exists.

use utterance_analysis::frame::Frame;
use utterance_analysis::voiceprint::Voiceprint;

use crate::course::Course;
use crate::params::bind_scale;
use crate::score::Event;
use crate::streams::{ROOT_FRAMES, Streams, frames};
use crate::tuning::Degree;
use crate::voice::Voice;
use crate::voicing::Held;

/// Octaves the notes reach over at `reach = 0`, and how many more at 1.
const REGISTER_OCTAVES: f32 = 1.0;
const REGISTER_PER_REACH: f32 = 1.0;

/// How long after an onset its vowel is found, in seconds. Onsets often land on the
/// consonant before it: this crosses a plosive's burst without reaching the next
/// syllable.
const ARRIVAL_S: f32 = 0.12;

/// Quietest note struck, relative to the loud moments of the take: onsets fire in
/// near-silence too.
const SILENCE_FLOOR: f32 = 0.03;

/// How far ahead the colour a note is moving toward is read, in seconds.
const MOVEMENT_S: f32 = 0.5;

/// The notes of a take, ascending by start time.
pub fn compose(vp: &Voiceprint, voice: &Voice, heard: &Streams, course: &Course) -> Vec<Event> {
    let scales: Vec<Vec<Degree>> = (0..=course.most_notes())
        .map(|notes| bind_scale(&voice.tuning.scale(notes), course.at(0).bind))
        .collect();
    let scale = |i: usize| &scales[course.at(i).notes];
    let highest = |i: usize| (scale(i).len() - 1) as f32;
    let arrival = frames(vp, ARRIVAL_S);
    let movement = frames(vp, MOVEMENT_S);
    let last = vp.frame.count.saturating_sub(1);

    let strike = |at: usize| -> Option<Event> {
        let after = at..(at + arrival).min(vp.frame.count);
        // No vowel, no note: that is a consonant, which sounds as one.
        let vowel = after
            .clone()
            .find(|&i| vp.formants.f1[i].is_some() && vp.formants.f2[i].is_some())?;
        // From where the vowel has settled: a soft note right after a loud one
        // begins in the loud one's tail.
        let amplitude = after
            .skip(arrival / 2)
            .map(|i| heard.level[i])
            .fold(0.0f32, f32::max);
        if amplitude < SILENCE_FLOOR {
            return None;
        }

        let (params, scale, highest) = (course.at(at), scale(at), highest(at));
        let octaves = REGISTER_OCTAVES + REGISTER_PER_REACH * params.reach;
        // Inverted: an open vowel is the big, low end of the register.
        let register = ((1.0 - heard.open[vowel]) * octaves)
            .floor()
            .min(octaves.ceil() - 1.0);
        let degree = (heard.front[vowel] * highest).round().min(highest) as usize;
        Some(Event {
            start_s: at as f32 * vp.frame.hop_s,
            duration_s: params.ring,
            hz: voice.tonic_hz
                * scale[degree].ratio
                * 2f32.powf(register + heard.drift_octaves[vowel] * params.drift),
            amplitude,
            colour_from: heard.colour[vowel],
            colour_to: heard.colour[(vowel + movement).min(last)],
        })
    };

    let mut events: Vec<Event> = Vec::new();
    let mut struck: Option<usize> = None;
    for at in moments(vp, heard, highest, course) {
        // Two reasons to strike the same note strike it once.
        if struck.is_some_and(|before| at - before < arrival) {
            continue;
        }
        if let Some(event) = strike(at) {
            events.push(event);
            struck = Some(at);
        }
    }
    events
}

/// Every frame at which something would be struck, in order.
fn moments(
    vp: &Voiceprint,
    heard: &Streams,
    highest: impl Fn(usize) -> f32,
    course: &Course,
) -> Vec<usize> {
    let mut held = Held::at(heard.front.first().map_or(0.0, |front| front * highest(0)));
    let slid = heard.front.iter().enumerate().filter_map(|(i, front)| {
        let params = course.at(i);
        if i > 0 && highest(i) != highest(i - 1) {
            // Among other notes, and no note struck for that.
            held = Held::at(front * highest(i));
        }
        let before = held.here();
        let dwell = frames(vp, params.settle);
        (held.step(front * highest(i), params.hold, dwell) != before).then_some(i)
    });
    // Not around an onset: a vowel that jumped there is smoothed into a slide,
    // through every note between.
    let onset = |i: usize| {
        let near = |f: &Frame| f.0.abs_diff(i) <= ROOT_FRAMES;
        vp.events.onset_frames.iter().any(near)
    };
    let mut all: Vec<usize> = slid
        .filter(|i| !onset(*i))
        .chain(vp.events.onset_frames.iter().map(|f| f.0))
        .collect();
    all.sort_unstable();
    all
}
