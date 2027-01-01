//! Where the voices of a chord sit and how they move, shared by the continuous
//! mappings so that they differ in harmony and in nothing else.

use crate::course::Course;
use crate::params::Params;
use crate::streams::{Streams, smooth_by};

/// Quietest the texture falls, relative to its loudest moment: never silent, or it
/// is a sequence of events again, but low enough to be a rest.
const FLOOR: f32 = 0.02;

/// How the gaps between voices close on the way up. At 1 they would be equal; low
/// tones that close together turn to mud, as anyone writing for low strings knows.
const CLOSING: f32 = 0.8;

/// Least distance between two voices, in cents: below a quarter-tone two tones are
/// heard as one beating.
const MIN_SEPARATION_CENTS: f32 = 50.0;

/// How much farther a voice goes to sound a note no other has, in cents, rather
/// than double one.
const DOUBLING_CENTS: f32 = 500.0;

/// Rounds of trading notes between voices: the third changes nothing.
const TRADES: usize = 2;

/// Seconds a voice takes to slide to its next note, and how much of the smoothing
/// is added to that: a jump is a click in the harmony, and a slide past half a
/// second is a siren.
const GLIDE_S: f32 = 0.08;
const GLIDE_SHARE: f32 = 0.2;

/// Where each voice aims, in cents above the lowest.
pub fn aims(voices: usize, octaves: f32) -> Vec<f32> {
    (0..voices).map(|v| aim(v, voices, octaves)).collect()
}

/// Where one of so many aims. One beyond them goes on upward: it is silent, and about to
/// join in or just gone.
pub fn aim(v: usize, voices: usize, octaves: f32) -> f32 {
    let top = voices.saturating_sub(1).max(1) as f32;
    1200.0 * octaves * (v as f32 / top).powf(CLOSING)
}

/// Give every voice a note of the chord, each in the octave nearest its aim, low
/// to high. `chord` holds pitch classes in cents.
///
/// From the aims and the chord alone, never the chord before: the same mouth gives
/// the same voicing every time, and a note two chords share stays where it was
/// because its aim did.
pub fn lay(aims: &[f32], chord: &[f32]) -> Vec<f32> {
    if chord.is_empty() {
        return aims.to_vec();
    }
    // Each voice in turn takes the nearest note left, and then any two trade, or
    // one takes another, for as long as that brings the whole nearer. Turns alone
    // leave the last voice what nobody wanted, an octave away.
    let mut parts: Vec<usize> = Vec::with_capacity(aims.len());
    for v in 0..aims.len() {
        let cheapest = (0..chord.len())
            .map(|note| {
                let tried: Vec<usize> = parts.iter().copied().chain([note]).collect();
                (stack(&aims[..=v], chord, &tried).1, note)
            })
            .min_by(|a, b| a.0.total_cmp(&b.0));
        parts.push(cheapest.map_or(0, |(_, note)| note));
    }
    let (mut laid, mut cost) = stack(aims, chord, &parts);
    let mut attempt = |parts: &mut Vec<usize>, tried: Vec<usize>| {
        let (cents, price) = stack(aims, chord, &tried);
        // By more than rounding, so two as good as each other do not take turns.
        if price < cost - 0.01 {
            (laid, cost, *parts) = (cents, price, tried);
        }
    };
    for _ in 0..TRADES {
        for i in 0..parts.len() {
            for j in i + 1..parts.len() {
                let mut tried = parts.clone();
                tried.swap(i, j);
                attempt(&mut parts, tried);
            }
            for note in 0..chord.len() {
                let mut tried = parts.clone();
                tried[i] = note;
                attempt(&mut parts, tried);
            }
        }
    }
    laid
}

/// The voices stacked with the notes they were given, in cents, and how far that is
/// from what they aimed at.
fn stack(aims: &[f32], chord: &[f32], parts: &[usize]) -> (Vec<f32>, f32) {
    let mut sung = vec![0u8; chord.len()];
    let mut floor = f32::NEG_INFINITY;
    let mut cost = 0.0;
    let cents = aims
        .iter()
        .zip(parts)
        .map(|(aim, &note)| {
            let near = chord[note] + 1200.0 * ((aim - chord[note]) / 1200.0).round();
            // Whole octaves up until it clears the voice below.
            let cents = near + 1200.0 * ((floor - near) / 1200.0).ceil().max(0.0);
            cost += (cents - aim).abs() + DOUBLING_CENTS * f32::from(sung[note]);
            sung[note] += 1;
            floor = cents + MIN_SEPARATION_CENTS;
            cents
        })
        .collect();
    (cents, cost)
}

/// A voice's place among the notes of a scale, kept until the mouth has clearly
/// left it.
#[derive(Clone, Copy, Debug, Default)]
pub struct Held {
    here: usize,
    /// Consecutive frames the aim has wanted to leave.
    leaving: usize,
}

impl Held {
    pub fn at(position: f32) -> Self {
        Self {
            here: position.round().max(0.0) as usize,
            leaving: 0,
        }
    }

    /// The note it is on.
    pub fn here(&self) -> usize {
        self.here
    }

    /// Advance one frame. `position` counts notes, whole numbers being the notes
    /// themselves. `hold` is how far past halfway to the next note it must go, and
    /// `frames` how long it must stay there.
    pub fn step(&mut self, position: f32, hold: f32, frames: usize) -> usize {
        let away = (position - self.here as f32).abs();
        if away <= 0.5 + 0.5 * hold.clamp(0.0, 1.0) {
            self.leaving = 0;
            return self.here;
        }
        self.leaving += 1;
        if self.leaving >= frames.max(1) {
            *self = Self::at(position);
        }
        self.here
    }
}

/// Slide between the notes of a line instead of jumping, in cents.
pub fn glide(cents: &[f32], hop_s: f32, params: &Params) -> Vec<f32> {
    glide_by(cents, hop_s, |_| params.smooth)
}

/// The same with the smoothing as it is at every frame.
pub fn glide_by(cents: &[f32], hop_s: f32, smoothing: impl Fn(usize) -> f32) -> Vec<f32> {
    // Twice over half as long: it eases in and out.
    let half = |i: usize| {
        let window = (GLIDE_S + GLIDE_SHARE * smoothing(i)) / hop_s.max(f32::EPSILON);
        (window / 2.0).round() as usize
    };
    smooth_by(&smooth_by(cents, half), half)
}

/// How loud voice `v` is at frame `i`. The higher ones join in as the speaker gets
/// louder and lift with a moving mouth; `weight` is any balance a mapping adds.
pub fn gain(heard: &Streams, i: usize, v: usize, course: &Course, weight: f32) -> f32 {
    let params = course.at(i);
    let height = v as f32 / params.voices.saturating_sub(1).max(1) as f32;
    // By decibels more than by amplitude: ordinary speech lies fifteen below its own
    // loudest words, which is half the voices and not a sixth of them.
    let level = heard.level[i];
    let joined = (level.powf(0.4) * course.singing(i) - v as f32).clamp(0.0, 1.0);
    let stirred = 1.0 + params.articulation * heard.stir[i] * height;
    (level * joined * stirred * weight).max(if v == 0 { FLOOR } else { 0.0 })
}
