//! Periodicity per frequency band.
//!
//! YIN's aperiodicity is one number for the whole spectrum, and the low
//! harmonics carry most of the energy, so it mostly describes them. A breathy
//! voice is periodic low and noisy high — turbulence at a glottis that does not
//! fully close — which a full-band figure barely registers. This measures each
//! band on its own terms.
//!
//! Only the high band is kept in the voiceprint; the low band is the reference
//! it was checked against, and says what YIN already does.

use rustfft::FftPlanner;
use rustfft::num_complex::Complex32;
use rustfft::num_traits::Zero;

use crate::frame::{self, PITCH_WINDOW};
use crate::resample::ANALYSIS_RATE;
use crate::sums::dot;

/// Where the fundamental and the first harmonics live: the band YIN's figure is
/// already dominated by.
const LOW_HZ: (f32, f32) = (80.0, 1000.0);

/// Where breath noise competes with the harmonics. Above the first two
/// formants, below the analysis Nyquist.
pub const HIGH_HZ: (f32, f32) = (2000.0, 6000.0);

/// Width of the cosine skirt at each band edge. A brick wall rings for the
/// whole take after every onset.
const SKIRT_HZ: f32 = 100.0;

/// Samples a band is taken out of at once, eight seconds of them, and how many at
/// either end are there for the filter alone: half a second, well after the last of its
/// answer to a click.
const BLOCK: usize = 1 << 17;
const MARGIN: usize = 8_000;

/// Aperiodicity of the low band per frame, 0 (periodic) to 1, on voiced frames
/// only — a period is needed to measure against. Read as a waveform.
// dev-lint: allow-test-only the reference the high band is checked against
pub fn low(samples: &[f32], pitch_hz: &[Option<f32>]) -> Vec<Option<f32>> {
    let x = analytic(samples, LOW_HZ, |z| z.re);
    per_frame(&x, pitch_hz, |w, _| w.to_vec())
}

/// Aperiodicity of the high band per frame, as [`low`]. Read as its envelope:
/// jitter of a fraction of a percent shifts a 3 kHz harmonic by a sizeable part
/// of its cycle from one period to the next, but every glottal closure still
/// excites the high band at once, so a periodic voice pulses there at f0 while
/// breath noise does not.
pub fn high(samples: &[f32], pitch_hz: &[Option<f32>]) -> Vec<Option<f32>> {
    let x = analytic(samples, HIGH_HZ, Complex32::norm);
    per_frame(&x, pitch_hz, detrend)
}

/// `prepare` each voiced frame's window of `x` and measure it at its period.
fn per_frame(
    x: &[f32],
    pitch_hz: &[Option<f32>],
    prepare: impl Fn(&[f32], f32) -> Vec<f32>,
) -> Vec<Option<f32>> {
    frame::frames(x.len())
        .zip(pitch_hz)
        .map(|(f, hz)| {
            let period = ANALYSIS_RATE as f32 / (*hz)?;
            aperiodicity(
                &prepare(&frame::windowed(x, f, PITCH_WINDOW), period),
                period,
            )
        })
        .collect()
}

/// The analytic signal of `samples` restricted to `band`, `read` at every sample: its
/// real part is the band-limited waveform, its magnitude the band's envelope. Every
/// block overlaps the next, so no window shapes the envelope and none shows in it.
fn analytic(samples: &[f32], band: (f32, f32), read: fn(Complex32) -> f32) -> Vec<f32> {
    let mut planner = FftPlanner::<f32>::new();
    let (forward, inverse) = (
        planner.plan_fft_forward(BLOCK),
        planner.plan_fft_inverse(BLOCK),
    );
    let (lo, hi) = band;
    let gains: Vec<f32> = (0..BLOCK)
        .map(|k| {
            let hz = k as f32 * ANALYSIS_RATE as f32 / BLOCK as f32;
            // Negative frequencies dropped and positive ones doubled: the analytic
            // signal. The 1/n of the inverse transform is folded in here.
            if k == 0 || k >= BLOCK / 2 {
                0.0
            } else {
                2.0 * skirt(hz - lo) * skirt(hi - hz) / BLOCK as f32
            }
        })
        .collect();

    let mut out = Vec::with_capacity(samples.len());
    let mut buf = vec![Complex32::zero(); BLOCK];
    for start in (0..samples.len()).step_by(BLOCK - 2 * MARGIN) {
        for (j, slot) in buf.iter_mut().enumerate() {
            let at = (start + j).checked_sub(MARGIN);
            let x = at.and_then(|i| samples.get(i)).copied().unwrap_or(0.0);
            *slot = Complex32::new(x, 0.0);
        }
        forward.process(&mut buf);
        for (bin, gain) in buf.iter_mut().zip(&gains) {
            *bin *= *gain;
        }
        inverse.process(&mut buf);
        let middle = &buf[MARGIN..BLOCK - MARGIN];
        out.extend(middle.iter().take(samples.len() - start).map(|z| read(*z)));
    }
    out
}

/// 0 below the edge, 1 a skirt's width inside it, a raised cosine between.
fn skirt(inside_hz: f32) -> f32 {
    if inside_hz <= 0.0 {
        0.0
    } else if inside_hz >= SKIRT_HZ {
        1.0
    } else {
        0.5 * (1.0 - (std::f32::consts::PI * inside_hz / SKIRT_HZ).cos())
    }
}

/// `x` less its moving average over one period. An average over exactly one
/// period cancels f0 and every harmonic, so what it removes is the slow part —
/// a level ramp, which would correlate with itself at any lag and read as
/// periodic.
fn detrend(x: &[f32], period: f32) -> Vec<f32> {
    let half = (period / 2.0).round() as usize;
    let mut prefix = vec![0.0f32; x.len() + 1];
    for (i, v) in x.iter().enumerate() {
        prefix[i + 1] = prefix[i] + v;
    }
    (0..x.len())
        .map(|i| {
            let lo = i.saturating_sub(half);
            let hi = (i + half + 1).min(x.len());
            x[i] - (prefix[hi] - prefix[lo]) / (hi - lo) as f32
        })
        .collect()
}

/// One minus the normalised correlation of `x` with itself one period later,
/// best of the lags either side of the period so a fractional period is not
/// penalised. `None` where the window is silent.
fn aperiodicity(x: &[f32], period: f32) -> Option<f32> {
    let centre = period.round() as usize;
    let best = (centre.saturating_sub(1)..=centre + 1)
        .filter(|&lag| lag > 0 && lag < x.len())
        .filter_map(|lag| {
            let (a, b) = (&x[..x.len() - lag], &x[lag..]);
            let (ab, aa, bb) = (dot(a, b), dot(a, a), dot(b, b));
            (aa > f32::EPSILON && bb > f32::EPSILON).then(|| ab / (aa * bb).sqrt())
        })
        .reduce(f32::max)?;
    Some((1.0 - best).clamp(0.0, 1.0))
}
