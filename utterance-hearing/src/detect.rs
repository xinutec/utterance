//! Whether a listener could tell two sounds apart, moment by moment.
//!
//! ITU-R BS.1387's detection probability: the difference in excitation, band by
//! band, against the smallest step a listener notices at that level. Two things
//! are added, because that standard assumes the two sounds share every random
//! detail and ours may not:
//!
//! - **Noise is not compared instant by instant.** Two takes of one hiss differ by
//!   several dB in every band at every moment and sound the same. So where both
//!   sounds flicker by themselves, a difference has to rise above that flicker.
//! - **Small differences add up over time.** One dB on a hiss is lost in the
//!   flicker for an instant and plain within a second, so differences are judged
//!   over three spans and the plainest wins.
//!
//! `docs/hearing.md` has how this scores against 26 expert listeners.

use crate::ear::{BANDS, Excitation};
use crate::spectrum::db;

/// Spans a difference is judged over, in frames: one, about 0.3 s, about 1.5 s.
const SPANS: [usize; 3] = [1, 13, 65];

/// Frames either side that say how much a difference scatters (about 0.25 s).
const NEIGHBOURS: usize = 10;

/// How many times the flicker a difference must reach to count as one step. Set so
/// two independent noises of one level are not told apart (`tests/detect.rs`).
const SCATTER: f32 = 8.0;

/// Slope of the psychometric function, the standard's for a component added.
const SLOPE: f32 = 6.0;

/// Smallest difference in excitation a listener notices, in dB, for a band at
/// `level` dB: the standard's fit to the measured data.
fn step_db(level: f32) -> f32 {
    if level <= 0.0 {
        return 1e30;
    }
    -0.198_719 + 0.055_019_7 * level - 0.001_024_38 * level.powi(2)
        + 5.056_22e-6 * level.powi(3)
        + 9.010_33e-11 * level.powi(4)
        + 5.950_72 * (6.394_68 / level).powf(1.713_32)
}

/// How noticeable the difference between two sounds is over time.
#[derive(Clone, Debug)]
pub struct Audibility {
    /// Seconds between entries.
    pub step_s: f32,
    /// Chance a listener notices a difference at each moment, 0..1.
    pub chance: Vec<f32>,
    /// How far above the threshold it is, in noticeable steps summed over the
    /// cochlea: grows on after `chance` has reached one.
    pub steps: Vec<f32>,
}

/// Share of the running chance kept from frame to frame: about a fifth of a second.
const HOLD: f32 = 0.9;

impl Audibility {
    /// Chance a listener notices anything at all: the strongest impression that
    /// lasts about a fifth of a second.
    pub fn noticed(&self) -> f32 {
        let mut held = 0.0f32;
        self.chance.iter().fold(0.0, |most, c| {
            held = HOLD * held + (1.0 - HOLD) * c;
            most.max(held)
        })
    }
}

/// Compare two sounds channel by channel; the more revealing ear decides.
pub fn audibility(a: &[Excitation], b: &[Excitation]) -> Audibility {
    let every_s = a.first().map_or(1.0, |e| e.step_s);
    let (chance, steps) = a
        .iter()
        .zip(b)
        .map(|(x, y)| one_ear(x, y))
        .reduce(|left, right| (louder_of(left.0, &right.0), louder_of(left.1, &right.1)))
        .unwrap_or_default();
    Audibility {
        step_s: every_s,
        chance,
        steps,
    }
}

fn louder_of(mut one: Vec<f32>, other: &[f32]) -> Vec<f32> {
    for (into, from) in one.iter_mut().zip(other) {
        *into = into.max(*from);
    }
    one
}

fn one_ear(a: &Excitation, b: &Excitation) -> (Vec<f32>, Vec<f32>) {
    let frames = a.masked.len().min(b.masked.len());
    // Per span, per frame: the log of the chance of *missing* it, and the steps.
    let mut missed = vec![[0.0f32; SPANS.len()]; frames];
    let mut steps = vec![[0.0f32; SPANS.len()]; frames];

    for k in 0..BANDS {
        let (pa, pb) = (running(a, k, frames), running(b, k, frames));
        let apart: Vec<f32> = (0..frames)
            .map(|n| db(a.masked[n][k]) - db(b.masked[n][k]))
            .collect();
        // The steadier of the two sets the allowance: a flicker only one of them
        // has is itself the difference.
        let own =
            |e: &Excitation| flicker(&(0..frames).map(|n| db(e.masked[n][k])).collect::<Vec<_>>());
        let scatter: Vec<f32> = scatter(&apart)
            .into_iter()
            .zip(own(a).iter().zip(&own(b)))
            .map(|(d, (x, y))| d.min(x.min(*y) * std::f32::consts::SQRT_2))
            .collect();

        for (s, &span) in SPANS.iter().enumerate() {
            // Neighbouring windows overlap by half, so `span` of them hold about
            // half as many independent looks.
            let looks = (span as f32 / 2.0).max(1.0);
            for n in 0..frames {
                let (lo, hi) = (n.saturating_sub(span / 2), (n + span / 2 + 1).min(frames));
                let mean = |sums: &[f64]| ((sums[hi] - sums[lo]) / (hi - lo) as f64) as f32;
                let (la, lb) = (db(mean(&pa)), db(mean(&pb)));
                let needed = step_db(la.max(lb)).hypot(SCATTER * scatter[n] / looks.sqrt());
                let reached = (la - lb).abs() / needed;
                missed[n][s] -= std::f32::consts::LN_2 * reached.powf(SLOPE);
                steps[n][s] += (reached - 1.0).max(0.0);
            }
        }
    }

    let most = |xs: &[f32; SPANS.len()]| xs.iter().copied().fold(0.0, f32::max);
    (
        missed
            .iter()
            .map(|m| m.iter().map(|l| 1.0 - l.exp()).fold(0.0, f32::max))
            .collect(),
        steps.iter().map(most).collect(),
    )
}

/// Running sum of one band's power, so any span's mean is two lookups.
fn running(e: &Excitation, band: usize, frames: usize) -> Vec<f64> {
    let mut sums = Vec::with_capacity(frames + 1);
    let mut sum = 0.0f64;
    sums.push(0.0);
    for frame in &e.masked[..frames] {
        sum += f64::from(frame[band]);
        sums.push(sum);
    }
    sums
}

/// How much a difference scatters around each frame, as a standard deviation —
/// from the median deviation, so one real event does not hide itself.
fn scatter(apart: &[f32]) -> Vec<f32> {
    let median = |values: &mut Vec<f32>| {
        values.sort_unstable_by(f32::total_cmp);
        values.get(values.len() / 2).copied().unwrap_or(0.0)
    };
    let mut near: Vec<f32> = Vec::with_capacity(2 * NEIGHBOURS + 1);
    (0..apart.len())
        .map(|n| {
            let around = n.saturating_sub(NEIGHBOURS)..(n + NEIGHBOURS + 1).min(apart.len());
            near.clear();
            near.extend_from_slice(&apart[around]);
            let middle = median(&mut near);
            for v in &mut near {
                *v = (*v - middle).abs();
            }
            1.4826 * median(&mut near)
        })
        .collect()
}

/// How much one sound flickers by itself around each frame: from its changes
/// between frames, so a swell or a decay is not mistaken for flicker.
fn flicker(level: &[f32]) -> Vec<f32> {
    let changes: Vec<f32> = (0..level.len())
        .map(|n| level[n] - level[n.saturating_sub(1)])
        .collect();
    let mut out = scatter(&changes);
    for v in &mut out {
        *v /= std::f32::consts::SQRT_2;
    }
    out
}
