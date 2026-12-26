//! Which part of a sound is tone and which is noise, and how one sound's tones
//! sit against another's.
//!
//! A partial leaves the window's own shape in the spectrum, a narrow peak falling
//! away on both sides, and those peaks are the notes. Noise fills the gaps between
//! them, so breath is read off the gaps: two partials beating spoil each other's
//! shape, but leave the gaps as empty as before.

use rustfft::num_complex::Complex32;

use crate::ear;
use crate::spectrum::{Shape, Stft};

/// How much longer a window partials are read in than the one asked for, and up to
/// which frequency: the lower two of them lie, the fewer hertz are between them, and the
/// longer it takes to tell them apart. For a sound that glides, no longer than needed.
const WINDOWS: [(usize, f32); 3] = [(4, 400.0), (2, 1000.0), (1, 5000.0)];

/// What the ear has to pass on of a bin for it to be heard at all.
const AUDIBLE: f32 = 1.0;

/// Bins either side of a peak that hold a Blackman-windowed partial.
const REACH: usize = 2;

/// Bins either side whose quietest eighth says how much noise there is.
const GAPS: usize = 16;

/// How far a partial falls away just past its own width, in power. Noise seldom
/// drops this much on both sides at once.
const FALL: f32 = 0.06;

/// Weakest partial kept, against the strongest: 40 dB down it is as good as
/// masked.
const WEAKEST: f32 = 1e-4;

/// Highest partial used to compare notes. Higher up, partials of a chord lie so
/// close that any two chords seem to share some.
const NOTES_BELOW_HZ: f32 = 2000.0;

/// How near two partials must be to count as the same note, in cents.
const SAME_NOTE_CENTS: f32 = 30.0;

/// Highest harmonic of a note that is taken for a part of it. Higher up they lie so
/// close that any partial is near one.
const HARMONICS: std::ops::RangeInclusive<f32> = 2.0..=12.0;

/// How near a partial must be to a harmonic to be it, in cents: an oscillator's are
/// exact, and this is how well a partial's place is known.
const IN_TUNE_CENTS: f32 = 12.0;

/// How much of a chord must line up before its movement is called a
/// transposition instead of a change of notes.
const TRANSPOSED: f32 = 0.8;

/// One partial: where it is and how strongly it is heard.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Partial {
    pub hz: f32,
    /// Its amplitude, so the strong partials that carry a chord decide.
    pub weight: f32,
}

/// Least and most a breath figure says. Below the least the tones mask it.
const BREATH_DB: std::ops::RangeInclusive<f32> = -30.0..=20.0;

/// Noise against tone, in dB, from what the ear passes on of a spectrum: 0 is as much
/// breath as note.
pub fn breath_db(power: &[f32]) -> f32 {
    if power.iter().all(|p| *p <= AUDIBLE) {
        return *BREATH_DB.start();
    }
    let total: f32 = power.iter().sum();
    let noise = noise(power).min(total);
    let ratio = noise / (total - noise).max(total * 1e-6);
    (10.0 * ratio.max(1e-9).log10()).clamp(*BREATH_DB.start(), *BREATH_DB.end())
}

/// The partials of a sound, ascending by frequency, once for every window of `size`
/// samples `hop` apart.
pub fn partials(samples: &[f32], rate: u32, size: usize, hop: usize) -> Vec<Vec<Partial>> {
    let count = Stft::new(size, hop, Shape::Blackman).count(samples.len());
    let mut found = vec![Vec::new(); count];
    let mut from_hz = 0.0;
    for (longer, up_to_hz) in WINDOWS {
        let stft = Stft::new(size * longer, hop, Shape::Blackman);
        let bin_hz = rate as f32 / stft.size as f32;
        let heard = ear::transmissions(stft.bins(), bin_hz);
        // As much silence before the sound puts the same moment in the middle.
        let mut around = vec![0.0; (stft.size - size) / 2];
        around.extend_from_slice(samples);
        around.resize(size * longer + hop * count.saturating_sub(1), 0.0);
        stft.each(&around, |n, spectrum| {
            if let Some(found) = found.get_mut(n) {
                let power = passed(spectrum, &heard);
                found.extend(peaks(&power, bin_hz, from_hz..up_to_hz));
            }
        });
        from_hz = up_to_hz;
    }
    found
}

/// What the ear passes on of a spectrum, given how much it passes of each bin.
pub fn passed(spectrum: &[Complex32], heard: &[f32]) -> Vec<f32> {
    let bins = spectrum.iter().zip(heard);
    bins.map(|(x, h)| x.norm_sqr() * h).collect()
}

/// The partials between two frequencies.
fn peaks(power: &[f32], bin_hz: f32, within: std::ops::Range<f32>) -> Vec<Partial> {
    let strongest = power.iter().copied().fold(0.0f32, f32::max);
    if strongest <= AUDIBLE {
        return Vec::new();
    }
    let last = power.len().saturating_sub(REACH + 2);
    (REACH + 1..last)
        .filter_map(|k| {
            let p = power[k];
            let peak = p > power[k - 1] && p >= power[k + 1];
            let narrow = power[k - REACH - 1].max(power[k + REACH + 1]) <= p * FALL;
            if !peak || !narrow || p < strongest * WEAKEST {
                return None;
            }
            // The top of a parabola through the peak, in log power.
            let [a, b, c] = [power[k - 1], p, power[k + 1]].map(|v| v.max(1e-20).ln());
            let bend = a - 2.0 * b + c;
            let past = if bend.abs() > f32::EPSILON {
                0.5 * (a - c) / bend
            } else {
                0.0
            };
            let hz = (k as f32 + past) * bin_hz;
            within.contains(&hz).then_some(Partial {
                hz,
                weight: p.sqrt(),
            })
        })
        .collect()
}

/// Where the quietest eighth of a noise's bins end, against its mean. Measured, on
/// noise through the same window.
const LOWEST: f32 = 0.188;

/// Power that is noise, from the quietest bins around each bin: partials do not
/// reach those until a dozen voices leave no gaps — and that does sound breathy.
fn noise(power: &[f32]) -> f32 {
    let mut near: Vec<f32> = Vec::with_capacity(2 * GAPS + 1);
    (0..power.len())
        .step_by(GAPS / 2)
        .map(|k| {
            near.clear();
            near.extend_from_slice(&power[k.saturating_sub(GAPS)..(k + GAPS + 1).min(power.len())]);
            let eighth = near.len() / 8;
            let (_, low, _) = near.select_nth_unstable_by(eighth, f32::total_cmp);
            *low / LOWEST * (GAPS / 2) as f32
        })
        .sum()
}

/// How the notes of one moment sit against another's.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Moved {
    /// How far the whole moved, in cents, where it moved as one.
    pub transposed: f32,
    /// How far notes that stayed sit from where they were, in cents, besides.
    pub retuned: f32,
    /// Share of what sounds that has no counterpart, 0..1. Harmonics of a note that
    /// stayed are its colour, whether or not both sounds have them.
    pub changed: f32,
}

/// Compare the notes of two moments.
pub fn moved(a: &[Partial], b: &[Partial]) -> Moved {
    let [a, b] = [a, b].map(|v| &v[..v.partition_point(|p| p.hz < NOTES_BELOW_HZ)]);
    if a.is_empty() && b.is_empty() {
        return Moved::default();
    }
    let still = matched(a, b, 0.0);
    // Try the shifts that would carry one of the strongest partials onto another;
    // the true one is among them.
    let strongest = |v: &[Partial]| -> Vec<Partial> {
        let mut v = v.to_vec();
        v.sort_by(|p, q| q.weight.total_cmp(&p.weight));
        v.truncate(4);
        v
    };
    let (from, to) = (strongest(a), strongest(b));
    let shifted = from
        .iter()
        .flat_map(|p| to.iter().map(|q| cents(p.hz, q.hz)))
        .filter(|shift| shift.abs() < 1300.0)
        .map(|shift| (shift, matched(a, b, shift)))
        .max_by(|x, y| x.1.share.total_cmp(&y.1.share));
    // Only believed when nearly everything moved together, and clearly better than
    // having stood still.
    let (transposed, best) = shifted
        .filter(|(_, m)| m.share >= TRANSPOSED && m.share > still.share + 0.3)
        .unwrap_or((0.0, still));
    Moved {
        transposed,
        retuned: best.off,
        changed: (1.0 - best.share - best.coloured).max(0.0),
    }
}

/// How two moments line up, as shares of the weight of both.
#[derive(Clone, Copy, Default)]
struct Matched {
    /// What has a partner in the other.
    share: f32,
    /// What has none, but is a harmonic of something that has.
    coloured: f32,
    /// How far off the partners sit, in cents.
    off: f32,
}

/// Line `b` up with `a` moved by `shift` cents.
fn matched(a: &[Partial], b: &[Partial], shift: f32) -> Matched {
    let ratio = 2f32.powf(shift / 1200.0);
    let all: f32 = a.iter().chain(b).map(|p| p.weight).sum();
    if all <= 0.0 {
        return Matched::default();
    }
    let nearest = |hz: f32, among: &[Partial], scale: f32| -> Option<f32> {
        let at = among.partition_point(|p| p.hz * scale < hz);
        [at.checked_sub(1), Some(at)]
            .into_iter()
            .flatten()
            .filter_map(|i| among.get(i))
            .map(|p| cents(hz, p.hz * scale).abs())
            .min_by(f32::total_cmp)
            .filter(|c| *c <= SAME_NOTE_CENTS)
    };
    let (mut partnered, mut coloured, mut off) = (0.0f32, 0.0f32, 0.0f32);
    let mut look = |sound: &[Partial], other: &[Partial], moved: f32, scale: f32| {
        // Ascending, so whatever a partial is a harmonic of has been seen before it.
        let mut stayed: Vec<f32> = Vec::new();
        for p in sound {
            if let Some(c) = nearest(p.hz * moved, other, scale) {
                partnered += p.weight;
                off += p.weight * c;
                stayed.push(p.hz);
            } else if stayed.iter().any(|note| is_harmonic(p.hz, *note)) {
                coloured += p.weight;
            }
        }
    };
    look(a, b, ratio, 1.0);
    look(b, a, 1.0, ratio);
    Matched {
        share: partnered / all,
        coloured: coloured / all,
        off: off / partnered.max(f32::MIN_POSITIVE),
    }
}

/// Whether one frequency is a whole multiple of another.
fn is_harmonic(hz: f32, of: f32) -> bool {
    let number = (hz / of).round();
    HARMONICS.contains(&number) && cents(number * of, hz).abs() <= IN_TUNE_CENTS
}

/// The interval from one frequency to another, in cents.
fn cents(from: f32, to: f32) -> f32 {
    1200.0 * (to / from).log2()
}
