//! A scale read out of a measured spectrum.
//!
//! Sweep an interval from unison to the octave, ask how rough the spectrum is
//! against a copy of itself at each distance, and take the local minima. For a
//! harmonic spectrum they land near simple ratios — a result, since a bell's
//! spectrum gives a scale unrelated to just intonation. For voices the minima are
//! all near 3:2 and 4:3; what differs is which are deep.
//!
//! Every dip is kept, however shallow, with how deep it is; how many of them a
//! piece plays is a mapping's choice ([`Tuning::scale`]). Decided by fiat: the
//! octave repeats, and it and the unison are notes.

use serde::{Deserialize, Serialize};
use utterance_analysis::partials::Partials;

use crate::dissonance::{self, Component};

/// Steps per octave the curve is sampled at — one per cent, about the finest
/// pitch difference anyone hears.
pub const RESOLUTION: usize = 1200;

/// Depth from which a dip is a place to rest, as a fraction of the curve's range.
/// Shallower ones are mostly two partials sliding past each other.
const FIRM: f32 = 0.02;

/// Shallower than this is rounding, not a dip.
const FAINTEST: f32 = 1e-4;

/// This near the tonic or the octave a dip is that note, not one of its own.
const SAME_NOTE_CENTS: usize = 50;

/// Notes nearer than this crowd each other, in cents: a little under a semitone.
const CROWDED_CENTS: f32 = 90.0;

/// One note of a derived scale.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Degree {
    /// Distance above the tonic in cents. 0 is the tonic, 1200 the octave.
    pub cents: f32,
    /// The same interval as a frequency ratio.
    pub ratio: f32,
    /// Roughness at this minimum, on the curve's normalised 0..1 scale.
    pub dissonance: f32,
    /// How far the curve climbs either side before turning back down: how firmly
    /// this is somewhere a listener could rest.
    pub depth: f32,
}

/// A scale, and the curve it was read from.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Tuning {
    /// Ascending by pitch, always opening at 0 cents and closing at 1200.
    pub degrees: Vec<Degree>,
    /// The normalised dissonance curve, one sample per cent, for plotting.
    pub curve: Vec<f32>,
}

impl Tuning {
    /// The dips between the tonic and the octave.
    pub fn interior(&self) -> &[Degree] {
        &self.degrees[1..self.degrees.len() - 1]
    }

    /// How many notes there are to rest on.
    pub fn firm(&self) -> usize {
        self.interior().iter().filter(|d| d.depth >= FIRM).count()
    }

    /// `count` notes to play with, rising from the tonic and leaving out the
    /// octave, or as many as the voice has.
    ///
    /// The firmest first, except that one crowding a note already in waits until
    /// the others are: the two firmest thirds of a voice lie 70 cents apart, and
    /// a scale of five has better uses for its places than both.
    pub fn scale(&self, count: usize) -> Vec<Degree> {
        let mut firmest = self.interior().to_vec();
        firmest.sort_by(|a, b| {
            b.depth
                .total_cmp(&a.depth)
                .then(a.cents.total_cmp(&b.cents))
        });

        let mut scale = vec![self.degrees[0]];
        for apart in [CROWDED_CENTS, 1.0] {
            for degree in &firmest {
                let clear = scale
                    .iter()
                    .all(|other| octave_distance(degree.cents - other.cents) >= apart);
                if clear && scale.len() < count {
                    scale.push(*degree);
                }
            }
        }
        scale.sort_by(|a, b| a.cents.total_cmp(&b.cents));
        scale
    }
}

/// How far apart two pitches are whatever octaves they are in, in cents.
pub fn octave_distance(cents: f32) -> f32 {
    let wrapped = cents.rem_euclid(1200.0);
    wrapped.min(1200.0 - wrapped)
}

/// Derive a scale from a measured harmonic series, or `None` with fewer than two
/// partials: nothing to collide, a flat curve.
pub fn from_partials(partials: &Partials) -> Option<Tuning> {
    let f0 = partials.f0_hz?;
    let spectrum: Vec<Component> = partials
        .partials
        .iter()
        .map(|p| Component {
            hz: p.ratio * f0,
            amplitude: p.amplitude,
        })
        .collect();
    from_spectrum(&spectrum)
}

/// [`from_partials`], from any spectrum: one that is not a voice's gives a scale
/// that is not just intonation.
pub fn from_spectrum(spectrum: &[Component]) -> Option<Tuning> {
    if spectrum.len() < 2 {
        return None;
    }

    let raw: Vec<f32> = (0..=RESOLUTION)
        .map(|c| dissonance::at_interval(spectrum, cents_to_ratio(c as f32)))
        .collect();

    let peak = raw.iter().copied().fold(0.0f32, f32::max);
    if peak <= 0.0 {
        return None;
    }
    let curve: Vec<f32> = raw.iter().map(|v| v / peak).collect();

    let mut degrees = vec![endpoint(&curve, 0)];
    degrees.extend(interior_minima(&curve));
    degrees.push(endpoint(&curve, RESOLUTION));

    Some(Tuning { degrees, curve })
}

/// Unison and octave, which are degrees by decision: for an inharmonic spectrum
/// the octave may be rough, and is kept so every scale repeats at it.
fn endpoint(curve: &[f32], index: usize) -> Degree {
    Degree {
        cents: index as f32,
        ratio: cents_to_ratio(index as f32),
        dissonance: curve[index],
        depth: 0.0,
    }
}

/// Every local minimum that is a note of its own.
fn interior_minima(curve: &[f32]) -> Vec<Degree> {
    let mut found = Vec::new();
    for i in SAME_NOTE_CENTS..curve.len() - SAME_NOTE_CENTS {
        // Strict one side, weak the other: a flat valley reports once.
        if !(curve[i] < curve[i - 1] && curve[i] <= curve[i + 1]) {
            continue;
        }
        let depth = prominence(curve, i);
        if depth >= FAINTEST {
            found.push(Degree {
                cents: i as f32,
                ratio: cents_to_ratio(i as f32),
                dissonance: curve[i],
                depth,
            });
        }
    }
    found
}

/// How far the curve rises either side of a minimum — the smaller climb, so a
/// dip halfway down a slope does not count as isolated.
fn prominence(curve: &[f32], index: usize) -> f32 {
    let mut left = 0.0f32;
    for i in (0..index).rev() {
        left = left.max(curve[i] - curve[index]);
        if curve[i] < curve[index] {
            break;
        }
    }

    let mut right = 0.0f32;
    for (i, _) in curve.iter().enumerate().skip(index + 1) {
        right = right.max(curve[i] - curve[index]);
        if curve[i] < curve[index] {
            break;
        }
    }

    left.min(right)
}

/// Frequency ratio of an interval given in cents.
pub fn cents_to_ratio(cents: f32) -> f32 {
    2f32.powf(cents / 1200.0)
}
