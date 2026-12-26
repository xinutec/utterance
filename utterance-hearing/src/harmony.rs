//! Whether what sounds at one moment belongs together, in the points people give chords:
//! 1 for the harshest, 4 for the most pleasant.
//!
//! Two things decide it, each read off the partials by a published model: how plainly
//! they all point to [one root](root), and how much those that lie close together
//! [disturb each other](clash). `docs/hearing.md` has how this scores against listeners.

use std::sync::LazyLock;

use crate::tone::Partial;

/// The line through both that comes closest to the listeners, and how far off it is for
/// one chord, in points. `hear --chords` works them out.
const POINTS: f32 = 2.41;
const PER_BIT: f32 = 0.8;
const PER_CLASH: f32 = -2.42;
pub const OFF: f32 = 0.42;

/// How well the partials of one moment go together, in points. `None` where nothing has
/// a pitch. `partials` ascend by frequency.
pub fn harmony(partials: &[Partial]) -> Option<f32> {
    Some(POINTS + PER_BIT * root(partials)? + PER_CLASH * clash(partials))
}

/// How far apart two partials disturb each other most, and from where on not at all, in
/// widths of the critical band there.
const WORST: f32 = 0.25;
const CLEAR: f32 = 1.2;

/// How much partials that lie close together disturb each other: 0 where all are well
/// apart, about 0.5 in the harshest chords (Hutchinson and Knopoff 1978).
pub fn clash(partials: &[Partial]) -> f32 {
    let mut disturbed = 0.0;
    for (i, low) in partials.iter().enumerate() {
        for high in &partials[i + 1..] {
            let critical_hz = 1.72 * low.hz.midpoint(high.hz).powf(0.65);
            let apart = (high.hz - low.hz) / critical_hz;
            if apart > CLEAR {
                break;
            }
            let near = apart / WORST;
            disturbed += low.weight * high.weight * (near * (1.0 - near).exp()).powi(2);
        }
    }
    let energy: f32 = partials.iter().map(|p| p.weight * p.weight).sum();
    disturbed / energy.max(f32::MIN_POSITIVE)
}

/// Places told apart on the circle: five cents each.
const PLACES: usize = 240;

/// How exactly the ear places a partial, as a standard deviation in cents.
const SPREAD_CENTS: f32 = 6.83;

/// Harmonics in the pattern of one tone, and how much less each counts than the one
/// before. Amplitudes count the same way: a tone's usually fall like that.
const HARMONICS: usize = 12;
const FALL: f32 = 0.75;

type Circle = [f32; PLACES];

/// What one harmonic tone looks like, twice round, so that it can be turned.
static TONE: LazyLock<[f32; 2 * PLACES]> = LazyLock::new(|| {
    let harmonics = (1..=HARMONICS).map(|k| (k as f32, 1.0 / k as f32));
    let once = circle(harmonics);
    std::array::from_fn(|i| once[i % PLACES])
});

/// Partials by frequency and amplitude, on the circle of one octave.
fn circle(partials: impl Iterator<Item = (f32, f32)>) -> Circle {
    let cents = 1200.0 / PLACES as f32;
    let reach = (5.0 * SPREAD_CENTS / cents).ceil() as i32;
    let mut out = [0.0; PLACES];
    for (hz, amplitude) in partials {
        let place = hz.log2().rem_euclid(1.0) * PLACES as f32;
        let weight = amplitude.powf(FALL);
        for i in -reach..=reach {
            let at = place.round() as i32 + i;
            let off = (at as f32 - place) * cents / SPREAD_CENTS;
            out[at.rem_euclid(PLACES as i32) as usize] += weight * (-0.5 * off * off).exp();
        }
    }
    out
}

/// How plainly the partials point to one root, in bits: about 2 for a voice alone, and
/// toward 0 the less they have to do with each other (Harrison and Pearce 2018, after
/// Milne).
///
/// The pattern a single tone makes on the circle of an octave is turned round it, to see
/// how well it fits at every place. A chord with a plain root fits at one place and
/// hardly anywhere else; notes that have nothing to do with each other fit a little
/// everywhere.
pub fn root(partials: &[Partial]) -> Option<f32> {
    let strongest = partials.iter().map(|p| p.weight).fold(0.0f32, f32::max);
    if strongest <= 0.0 {
        return None;
    }
    let sounding = circle(partials.iter().map(|p| (p.hz, p.weight / strongest)));
    let fits: Circle = std::array::from_fn(|turn| {
        let turned = &TONE[PLACES - turn..2 * PLACES - turn];
        turned.iter().zip(&sounding).map(|(t, s)| t * s).sum()
    });
    // How far from fitting everywhere alike: the divergence from an even spread.
    let all: f32 = fits.iter().sum();
    let bits = |fit: &f32| {
        let share = fit / all;
        share * (share * PLACES as f32).max(f32::MIN_POSITIVE).log2()
    };
    Some(fits.iter().map(bits).sum())
}
