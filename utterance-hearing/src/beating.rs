//! What a sound's own partials do to each other: fast beating is heard as
//! roughness, slow beating as wobble.
//!
//! Two partials closer than the ear can separate land on one place of the
//! cochlea and pulse at the difference of their frequencies. This is where a
//! tuning is audible: partials that coincide lie still, partials that almost
//! coincide beat.
//!
//! Roughness is Daniel and Weber's model (*Psychoacoustical roughness*, Acustica
//! 83, 1997) with one change, for music: they count only beating that pulses
//! together along the cochlea, which tells a motor from noise but silences a
//! chord, whose partials beat each at their own speed. Here beating also counts
//! when it keeps its speed from one moment to the next. Wobble — fluctuation
//! strength — is the same idea with the ear's preference for changes about four
//! times a second (Zwicker and Fastl).

use rustfft::num_complex::Complex32;
use rustfft::{Fft, FftPlanner};
use std::sync::Arc;

use crate::ear::{BANDS, Excitation};
use crate::spectrum::db;

/// Channels along the cochlea, half a Bark apart and one Bark wide.
const CHANNELS: usize = 47;

/// Samples an envelope is worked out at, across one long window.
const ENVELOPE: usize = 1024;

/// The middle half of a window, where dividing the window's shape back out is
/// safe. Successive windows overlap by half, so the middles tile the sound.
const MIDDLE: std::ops::Range<usize> = ENVELOPE / 4..3 * ENVELOPE / 4;

/// How much each part of the cochlea contributes to roughness, per Bark (Aures).
const SHARE: [f32; 25] = [
    0.15, 0.26, 0.38, 0.47, 0.54, 0.65, 0.76, 0.83, 0.90, 0.98, 0.98, 0.90, 0.80, 0.70, 0.62, 0.54,
    0.49, 0.43, 0.39, 0.35, 0.30, 0.30, 0.30, 0.30, 0.30,
];

/// How rough each speed of beating is, by where on the cochlea it happens: the
/// first channel each curve applies from, then speed in Hz and weight.
type Curve = &'static [(f32, f32)];
const SPEEDS: [(usize, Curve); 5] = [
    (
        0,
        &[
            (0.0, 0.0),
            (17.0, 0.8),
            (23.0, 0.95),
            (25.0, 0.975),
            (32.0, 1.0),
            (37.0, 0.975),
            (48.0, 0.9),
            (67.0, 0.8),
            (90.0, 0.7),
            (114.0, 0.6),
            (171.0, 0.4),
            (206.0, 0.3),
            (247.0, 0.2),
            (294.0, 0.1),
            (358.0, 0.0),
        ],
    ),
    (
        4,
        &[
            (0.0, 0.0),
            (32.0, 0.8),
            (43.0, 0.95),
            (56.0, 1.0),
            (69.0, 0.975),
            (92.0, 0.9),
            (120.0, 0.8),
            (142.0, 0.7),
            (165.0, 0.6),
            (231.0, 0.4),
            (277.0, 0.3),
            (331.0, 0.2),
            (397.0, 0.1),
            (502.0, 0.0),
        ],
    ),
    (
        15,
        &[
            (0.0, 0.0),
            (23.5, 0.4),
            (34.0, 0.6),
            (47.0, 0.8),
            (56.0, 0.9),
            (63.0, 0.95),
            (79.0, 1.0),
            (100.0, 0.975),
            (115.0, 0.95),
            (135.0, 0.9),
            (159.0, 0.85),
            (172.0, 0.8),
            (194.0, 0.7),
            (215.0, 0.6),
            (244.0, 0.5),
            (290.0, 0.4),
            (348.0, 0.3),
            (415.0, 0.2),
            (500.0, 0.1),
            (645.0, 0.0),
        ],
    ),
    (
        20,
        &[
            (0.0, 0.0),
            (19.0, 0.4),
            (44.0, 0.8),
            (52.5, 0.9),
            (58.0, 0.95),
            (75.0, 1.0),
            (101.5, 0.95),
            (114.5, 0.9),
            (132.5, 0.85),
            (143.5, 0.8),
            (165.5, 0.7),
            (197.5, 0.6),
            (241.0, 0.5),
            (290.0, 0.4),
            (348.0, 0.3),
            (415.0, 0.2),
            (500.0, 0.1),
            (645.0, 0.0),
        ],
    ),
    (
        41,
        &[
            (0.0, 0.0),
            (15.0, 0.4),
            (41.0, 0.8),
            (49.0, 0.9),
            (53.0, 0.965),
            (64.0, 0.99),
            (71.0, 1.0),
            (88.0, 0.95),
            (94.0, 0.9),
            (106.0, 0.85),
            (115.0, 0.8),
            (137.0, 0.7),
            (180.0, 0.6),
            (238.0, 0.5),
            (290.0, 0.4),
            (348.0, 0.3),
            (415.0, 0.2),
            (500.0, 0.1),
            (645.0, 0.0),
        ],
    ),
];

/// Puts the reference sound — a 1 kHz tone at 60 dB pulsing fully 70 times a
/// second — at one asper.
const ASPER: f32 = 0.36;

/// Zwicker's Bark scale.
fn bark(hz: f32) -> f32 {
    13.0 * (0.000_76 * hz).atan() + 3.5 * (hz / 7500.0).powi(2).atan()
}

/// Threshold in quiet, in dB (Terhardt).
fn threshold_db(hz: f32) -> f32 {
    let khz = hz / 1000.0;
    3.64 * khz.powf(-0.8) - 6.5 * (-0.6 * (khz - 3.3).powi(2)).exp() + 1e-3 * khz.powi(4)
}

fn interpolate(points: &[(f32, f32)], x: f32) -> f32 {
    points.windows(2).find(|w| x <= w[1].0).map_or(0.0, |w| {
        w[0].1 + (w[1].1 - w[0].1) * (x - w[0].0) / (w[1].0 - w[0].0)
    })
}

/// One channel's envelope as beats: a spectrum over speed, weighted by how rough
/// each speed is, with its size against the steady part.
struct Beats {
    spectrum: Vec<Complex32>,
    depth: f32,
    /// How far each speed stands out from the speeds around it.
    peaks: Vec<f32>,
}

/// Roughness of long windows, one at a time.
pub struct Roughness {
    bin_hz: f32,
    /// Bark and threshold per bin of the long spectrum.
    places: Vec<(f32, f32)>,
    /// Centre bin per channel.
    centres: Vec<usize>,
    /// Per channel, the weight of each speed.
    speeds: Vec<Vec<f32>>,
    /// The long window's own shape, at envelope samples.
    shape: Vec<f32>,
    /// Hann over the middle, so its ends do not read as beats.
    fade: Vec<f32>,
    to_time: Arc<dyn Fft<f32>>,
    to_speed: Arc<dyn Fft<f32>>,
    /// The window before, to see which beating kept its speed.
    before: Vec<Option<Beats>>,
}

impl Roughness {
    /// For Blackman windows of `size` samples at `rate`.
    pub fn new(rate: u32, size: usize) -> Self {
        let bin_hz = rate as f32 / size as f32;
        let places: Vec<(f32, f32)> = (0..=size / 2)
            .map(|k| {
                let hz = (k as f32 * bin_hz).max(20.0);
                (bark(hz), threshold_db(hz))
            })
            .collect();
        let centres = (0..CHANNELS)
            .map(|i| {
                let z = (i + 1) as f32 * 0.5;
                places
                    .iter()
                    .position(|p| p.0 >= z)
                    .unwrap_or(places.len() - 1)
            })
            .collect();
        let speed_hz = bin_hz * ENVELOPE as f32 / MIDDLE.len() as f32;
        let speeds = (0..CHANNELS)
            .map(|i| {
                let curve = SPEEDS
                    .iter()
                    .rev()
                    .find(|(from, _)| i >= *from)
                    .map_or(SPEEDS[0].1, |c| c.1);
                (0..MIDDLE.len() / 2)
                    .map(|m| interpolate(curve, m as f32 * speed_hz))
                    .collect()
            })
            .collect();
        let turn = |i: usize, n: usize| std::f32::consts::TAU * i as f32 / n as f32;
        let mut planner = FftPlanner::new();
        Self {
            bin_hz,
            places,
            centres,
            speeds,
            shape: (0..ENVELOPE)
                .map(|i| {
                    0.42 - 0.5 * turn(i, ENVELOPE).cos() + 0.08 * (2.0 * turn(i, ENVELOPE)).cos()
                })
                .collect(),
            fade: (0..MIDDLE.len())
                .map(|i| 0.5 - 0.5 * turn(i, MIDDLE.len()).cos())
                .collect(),
            to_time: planner.plan_fft_inverse(ENVELOPE),
            to_speed: planner.plan_fft_forward(MIDDLE.len()),
            before: Vec::new(),
        }
    }

    /// Roughness of the next window, in asper, from its spectrum.
    pub fn asper(&mut self, spectrum: &[Complex32]) -> f32 {
        // A tone's power is spread over a few bins; its level is what the slopes
        // go by. 0.58 is a Blackman peak's share.
        let audible: Vec<(usize, f32)> = spectrum
            .iter()
            .enumerate()
            .skip(1)
            .filter_map(|(k, x)| {
                let level = db(x.norm_sqr() / 0.58);
                (level > self.places[k].1).then_some((k, level))
            })
            .collect();
        let channels: Vec<Option<Beats>> = (0..CHANNELS)
            .map(|i| self.beats(i, spectrum, &audible))
            .collect();

        let total: f32 = channels
            .iter()
            .enumerate()
            .filter_map(|(i, beats)| {
                let beats = beats.as_ref()?;
                let beside = |j: Option<usize>| {
                    j.map_or(1.0, |j| match channels.get(j) {
                        Some(Some(other)) => correlation(&beats.spectrum, &other.spectrum),
                        Some(None) => 0.0,
                        None => 1.0,
                    })
                };
                let together = beside(i.checked_sub(2)) * beside(Some(i + 2));
                let steady = match self.before.get(i) {
                    Some(Some(before)) => same_speeds(&before.peaks, &beats.peaks),
                    _ => 0.0,
                };
                let z = (i + 1) as f32 * 0.5;
                let (at, past) = (z.floor() as usize, z.fract());
                let next = SHARE[(at + 1).min(SHARE.len() - 1)];
                let share = SHARE[at] + (next - SHARE[at]) * past;
                Some(share * (beats.depth * together.max(steady)).powi(2))
            })
            .sum();
        self.before = channels;
        ASPER * total
    }

    fn beats(
        &self,
        channel: usize,
        spectrum: &[Complex32],
        audible: &[(usize, f32)],
    ) -> Option<Beats> {
        let z = (channel + 1) as f32 * 0.5;
        let centre = self.centres[channel];
        let floor = self.places[centre].1;
        let half = ENVELOPE / 2;
        let from = audible.partition_point(|(k, _)| *k + half <= centre);

        let mut buffer = vec![Complex32::new(0.0, 0.0); ENVELOPE];
        let mut any = false;
        for &(k, level) in audible[from..]
            .iter()
            .take_while(|(k, _)| *k < centre + half)
        {
            let away = self.places[k].0 - z;
            // Inside the channel, all of it. A partial above reaches down
            // steeply; one below reaches up, further the louder it is.
            let lost = if away > 0.5 {
                27.0 * (away - 0.5)
            } else if away < -0.5 {
                let hz = k as f32 * self.bin_hz;
                (24.0 + 230.0 / hz - 0.2 * level).max(0.0) * (-away - 0.5)
            } else {
                0.0
            };
            if level - lost > floor {
                buffer[(k + ENVELOPE - centre) % ENVELOPE] = spectrum[k] * 10f32.powf(-lost / 20.0);
                any = true;
            }
        }
        if !any {
            return None;
        }
        self.to_time.process(&mut buffer);

        let envelope: Vec<f32> = MIDDLE.map(|i| buffer[i].norm() / self.shape[i]).collect();
        let weight: f32 = self.fade.iter().sum();
        let steady = envelope
            .iter()
            .zip(&self.fade)
            .map(|(e, w)| e * w)
            .sum::<f32>()
            / weight;
        if steady <= 0.0 {
            return None;
        }
        let mut beats: Vec<Complex32> = envelope
            .iter()
            .zip(&self.fade)
            .map(|(e, w)| Complex32::new((e - steady) * w, 0.0))
            .collect();
        self.to_speed.process(&mut beats);
        beats.truncate(MIDDLE.len() / 2);
        let peaks = standing_out(&beats, &self.speeds[channel]);
        for (b, w) in beats.iter_mut().zip(&self.speeds[channel]) {
            *b *= *w;
        }
        let power: f32 = beats.iter().map(Complex32::norm_sqr).sum();
        let energy: f32 = self.fade.iter().map(|w| w * w).sum();
        let rms = (2.0 * power / (MIDDLE.len() as f32 * energy)).sqrt();
        Some(Beats {
            spectrum: beats,
            depth: (rms / steady).min(1.0),
            peaks,
        })
    }
}

fn correlation(a: &[Complex32], b: &[Complex32]) -> f32 {
    let dot: f32 = a.iter().zip(b).map(|(x, y)| (x * y.conj()).re).sum();
    let size = |v: &[Complex32]| v.iter().map(Complex32::norm_sqr).sum::<f32>().sqrt();
    let scale = size(a) * size(b);
    if scale > 0.0 { dot / scale } else { 0.0 }
}

/// Speeds either side that a speed is judged against.
const AROUND: usize = 4;

/// Each speed against its neighbourhood, over the speeds that can be rough. The
/// neighbourhood has to go: every envelope falls off toward fast changes, and two
/// noises would look alike for that alone.
fn standing_out(beats: &[Complex32], weights: &[f32]) -> Vec<f32> {
    let size: Vec<f32> = beats.iter().map(|b| b.norm()).collect();
    (0..size.len())
        .filter(|&m| weights[m] > 0.1)
        .map(|m| {
            let near = &size[m.saturating_sub(AROUND)..(m + AROUND + 1).min(size.len())];
            size[m] * near.len() as f32 / near.iter().sum::<f32>().max(f32::MIN_POSITIVE) - 1.0
        })
        .collect()
}

/// How alike the speeds of beating are in two windows, 0..1: near one for beats,
/// near zero for noise, whose envelope is new every time.
fn same_speeds(a: &[f32], b: &[f32]) -> f32 {
    let dot: f32 = a.iter().zip(b).map(|(x, y)| x * y).sum();
    let size = |v: &[f32]| v.iter().map(|x| x * x).sum::<f32>().sqrt();
    let scale = size(a) * size(b);
    if scale > 0.0 {
        (dot / scale).max(0.0)
    } else {
        0.0
    }
}

/// Seconds a wobble is judged over: two or more turns of the slowest that counts.
const WOBBLE_S: f32 = 2.0;

/// Puts the reference — a 1 kHz tone at 60 dB swelling fully four times a second
/// — at one vacil.
const VACIL: f32 = 0.405;

/// How fast wobble grows with how deep the swelling is (Osses and others, 2016).
const GROWTH: f32 = 1.7;

/// Fluctuation strength over time, in vacil, `every_s` seconds apart.
pub fn wobble(sound: &Excitation, every_s: f32) -> Vec<f32> {
    let span = (WOBBLE_S / sound.step_s) as usize;
    let size = span.next_power_of_two();
    let fft = FftPlanner::new().plan_fft_forward(size);
    let fade: Vec<f32> = (0..span)
        .map(|i| 0.5 - 0.5 * (std::f32::consts::TAU * i as f32 / span as f32).cos())
        .collect();
    let (weight, energy) = (
        fade.iter().sum::<f32>(),
        fade.iter().map(|w| w * w).sum::<f32>(),
    );
    let speed_hz = 1.0 / (sound.step_s * size as f32);

    let frames = sound.instant.len();
    let points = (frames as f32 * sound.step_s / every_s).ceil() as usize;
    (0..points)
        .map(|p| {
            let middle = ((p as f32 + 0.5) * every_s / sound.step_s) as usize;
            let start = middle
                .saturating_sub(span / 2)
                .min(frames.saturating_sub(span));
            let window = &sound.instant[start..(start + span).min(frames)];
            // One reading per Bark.
            let beats: Vec<Option<Beats>> = (0..BANDS / 4)
                .map(|bark| {
                    let envelope: Vec<f32> = window
                        .iter()
                        .map(|f| f[bark * 4..bark * 4 + 4].iter().sum::<f32>().sqrt())
                        .collect();
                    let steady =
                        envelope.iter().zip(&fade).map(|(e, w)| e * w).sum::<f32>() / weight;
                    // Only what is comfortably above the ear's own noise.
                    if db(steady * steady) < 15.0 {
                        return None;
                    }
                    let mut spectrum = vec![Complex32::new(0.0, 0.0); size];
                    for (slot, (e, w)) in spectrum.iter_mut().zip(envelope.iter().zip(&fade)) {
                        *slot = Complex32::new((e - steady) * w, 0.0);
                    }
                    fft.process(&mut spectrum);
                    spectrum.truncate(size / 2);
                    for (m, s) in spectrum.iter_mut().enumerate() {
                        let hz = m as f32 * speed_hz;
                        // Four swells a second count most (Zwicker and Fastl).
                        *s *= if m == 0 {
                            0.0
                        } else {
                            (2.0 / (hz / 4.0 + 4.0 / hz)).powf(1.0 / GROWTH)
                        };
                    }
                    let power: f32 = spectrum.iter().map(Complex32::norm_sqr).sum();
                    let rms = (2.0 * power / (size as f32 * energy)).sqrt();
                    Some(Beats {
                        spectrum,
                        depth: (rms / steady).min(1.0),
                        peaks: Vec::new(),
                    })
                })
                .collect();
            let total: f32 = beats
                .iter()
                .enumerate()
                .filter_map(|(i, b)| {
                    let b = b.as_ref()?;
                    let beside = beats.get(i + 1).and_then(Option::as_ref);
                    let together =
                        beside.map_or(1.0, |n| correlation(&b.spectrum, &n.spectrum).max(0.0));
                    Some((b.depth * together).powf(GROWTH))
                })
                .sum();
            VACIL * total
        })
        .collect()
}
