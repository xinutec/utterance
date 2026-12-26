//! The ear, up to the pattern of excitation along the cochlea.
//!
//! The FFT ear model of ITU-R BS.1387 (`PEAQ`), following Kabal's reading of it
//! (*An Examination and Interpretation of ITU-R BS.1387*, 2002): outer and
//! middle ear, quarter-Bark bands, internal noise, level-dependent spreading and
//! forward masking. What survives this is what a listener has to go on; what it
//! hides — a quiet partial beside a loud one, a click under a sustained chord —
//! no listener hears.

use crate::spectrum::{Shape, Stft};

/// Bands along the cochlea, a quarter of a Bark apart.
pub const BANDS: usize = 109;
const WIDTH_BARK: f32 = 0.25;

/// Lowest and highest frequency the bands cover.
const LOW_HZ: f32 = 80.0;
const HIGH_HZ: f32 = 18_000.0;

/// Window and hop: 46 and 23 ms at 44.1 kHz, about the ear's own integration
/// time for a change in level.
const WINDOW: usize = 2048;
pub const HOP: usize = 1024;

/// Partial loudnesses add as the 0.4 power of energy, not as energy.
const ADDITION: f32 = 0.4;

/// Decay of forward masking at 100 Hz and at the top, in seconds.
const DECAY_100_S: f32 = 0.030;
const DECAY_MIN_S: f32 = 0.008;

/// Schroeder's Bark scale, as BS.1387 uses it.
fn bark(hz: f32) -> f32 {
    7.0 * (hz / 650.0).asinh()
}

fn hertz(bark: f32) -> f32 {
    650.0 * (bark / 7.0).sinh()
}

/// Centre frequency of band `k`.
pub fn centre_hz(k: usize) -> f32 {
    let lo = bark(LOW_HZ) + k as f32 * WIDTH_BARK;
    let hi = (lo + WIDTH_BARK).min(bark(HIGH_HZ));
    hertz(f32::midpoint(lo, hi))
}

/// Transmission through the outer and middle ear, in dB.
fn transmission_db(hz: f32) -> f32 {
    let khz = hz / 1000.0;
    -2.184 * khz.powf(-0.8) + 6.5 * (-0.6 * (khz - 3.3).powi(2)).exp() - 0.001 * khz.powf(3.6)
}

/// The same as a factor on power; none of what lies outside hearing gets through.
pub fn transmission(hz: f32) -> f32 {
    if (20.0..=20_000.0).contains(&hz) {
        10f32.powf(transmission_db(hz) / 10.0)
    } else {
        0.0
    }
}

/// The same for every bin of a spectrum.
pub fn transmissions(bins: usize, bin_hz: f32) -> Vec<f32> {
    (0..bins).map(|k| transmission(k as f32 * bin_hz)).collect()
}

/// The ear's own noise, as power.
fn internal_noise(hz: f32) -> f32 {
    10f32.powf(0.1456 * (hz / 1000.0).powf(-0.8))
}

/// Excitation along the cochlea over time.
#[derive(Clone, Debug)]
pub struct Excitation {
    /// Seconds between frames.
    pub step_s: f32,
    /// Power per band per frame, forward masking included.
    pub masked: Vec<[f32; BANDS]>,
    /// The same without forward masking, which would fill in a flutter.
    pub instant: Vec<[f32; BANDS]>,
}

/// One bin's share in one band.
struct Share {
    band: usize,
    bin: usize,
    weight: f32,
}

/// The model's tables for one sample rate.
pub struct Ear {
    stft: Stft,
    shares: Vec<Share>,
    noise: [f32; BANDS],
    /// Per band, the part of its upward spread that does not depend on level.
    upward: [f32; BANDS],
    downward: f32,
    normal: [f32; BANDS],
    decay: [f32; BANDS],
    step_s: f32,
}

impl Ear {
    pub fn new(rate: u32) -> Self {
        let stft = Stft::new(WINDOW, HOP, Shape::Hann);
        let bin_hz = rate as f32 / WINDOW as f32;
        let step_s = HOP as f32 / rate as f32;

        let mut shares = Vec::new();
        for band in 0..BANDS {
            let lo = bark(LOW_HZ) + band as f32 * WIDTH_BARK;
            let hi = (lo + WIDTH_BARK).min(bark(HIGH_HZ));
            let (lo, hi) = (hertz(lo), hertz(hi));
            // Every bin is a rectangle one bin wide, split between the bands it
            // straddles.
            let first = ((lo / bin_hz - 0.5).floor().max(1.0)) as usize;
            let last = ((hi / bin_hz + 0.5).ceil() as usize).min(stft.bins() - 1);
            for bin in first..=last {
                let centre = bin as f32 * bin_hz;
                let overlap =
                    (hi.min(centre + bin_hz / 2.0) - lo.max(centre - bin_hz / 2.0)) / bin_hz;
                if overlap > 0.0 {
                    let weight = overlap * transmission(centre);
                    shares.push(Share { band, bin, weight });
                }
            }
        }

        let mut ear = Self {
            stft,
            shares,
            noise: std::array::from_fn(|k| internal_noise(centre_hz(k))),
            upward: std::array::from_fn(|k| 10f32.powf((-2.4 - 23.0 / centre_hz(k)) * WIDTH_BARK)),
            downward: 10f32.powf(-2.7 * WIDTH_BARK),
            normal: [1.0; BANDS],
            decay: std::array::from_fn(|k| {
                let tau = DECAY_MIN_S + 100.0 / centre_hz(k) * (DECAY_100_S - DECAY_MIN_S);
                (-step_s / tau).exp()
            }),
            step_s,
        };
        // Normalised so equal energy in every band spreads to itself.
        ear.normal = ear.spread(&[1.0; BANDS]);
        ear
    }

    /// Energy spread along the cochlea: steeply downward, and upward less
    /// steeply the louder it is.
    fn spread(&self, energy: &[f32; BANDS]) -> [f32; BANDS] {
        let mut out = [0.0f32; BANDS];
        let down = self.downward.powf(ADDITION);
        let mut own = [0.0f32; BANDS];
        for (l, &e) in energy.iter().enumerate() {
            let up = self.upward[l] * e.powf(0.2 * WIDTH_BARK);
            // Each band's spreading function has unit area.
            let below = (1.0 - self.downward.powi(l as i32 + 1)) / (1.0 - self.downward);
            let above = if (1.0 - up).abs() < 1e-6 {
                (BANDS - l) as f32
            } else {
                (1.0 - up.powi((BANDS - l) as i32)) / (1.0 - up)
            };
            own[l] = (e / (below + above - 1.0)).powf(ADDITION);
            let step = up.powf(ADDITION);
            let mut reaching = own[l] * step;
            for slot in &mut out[l + 1..] {
                *slot += reaching;
                reaching *= step;
            }
        }
        let mut reaching = 0.0;
        for (slot, own) in out.iter_mut().zip(&own).rev() {
            reaching = reaching * down + own;
            *slot += reaching;
        }
        std::array::from_fn(|k| out[k].powf(1.0 / ADDITION) / self.normal[k])
    }

    /// What `samples` excite.
    pub fn listen(&self, samples: &[f32]) -> Excitation {
        let frames = self.stft.count(samples.len());
        let mut masked = Vec::with_capacity(frames);
        let mut instant = Vec::with_capacity(frames);
        let mut lingering = [0.0f32; BANDS];
        self.stft.each(samples, |_, spectrum| {
            let mut energy = self.noise;
            for s in &self.shares {
                energy[s.band] += s.weight * spectrum[s.bin].norm_sqr();
            }
            let now = self.spread(&energy);
            // Rises are followed at once; falls linger.
            for (l, (&n, &d)) in lingering.iter_mut().zip(now.iter().zip(&self.decay)) {
                *l = d * *l + (1.0 - d) * n;
            }
            masked.push(std::array::from_fn(|k| now[k].max(lingering[k])));
            instant.push(now);
        });
        Excitation {
            step_s: self.step_s,
            masked,
            instant,
        }
    }
}
