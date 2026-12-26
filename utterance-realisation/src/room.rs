//! The room it sounds in: how a clap would die away there, in each ear.

use std::sync::{Arc, LazyLock};

use rustfft::num_complex::Complex32;
use rustfft::{Fft, FftPlanner};

use crate::perform::{Noise, RENDER_RATE};

/// How long the room rings, in seconds, and how long it takes to fall 60 dB.
pub const LENGTH_S: f32 = 2.6;
const DECAY_S: f32 = 2.2;

/// Before the first echo: far enough off that the notes stay in front of it.
const GAP_S: f32 = 0.018;

/// Echoes run together over this long.
const GATHER_S: f32 = 0.03;

/// Highest frequency still ringing at the start and at the end, in Hz: air and
/// walls take the treble first.
const BRIGHT_HZ: [f32; 2] = [9_000.0, 1_200.0];

/// Below this the room adds nothing, or the low voices turn to mud.
const BASS_HZ: f32 = 180.0;

/// The room's answer to a click, left and right: different noises, so it surrounds
/// instead of sitting in the middle. Each has an energy of one.
pub fn echoes() -> &'static [Vec<f32>; 2] {
    static ECHOES: LazyLock<[Vec<f32>; 2]> = LazyLock::new(build);
    &ECHOES
}

fn build() -> [Vec<f32>; 2] {
    let rate = RENDER_RATE as f32;
    let samples = |seconds: f32| (seconds * rate) as usize;
    [101u32, 211].map(|seed| {
        let mut noise = Noise::seeded(seed);
        let (mut treble, mut bass) = (0.0f32, 0.0f32);
        let smoothing = |hz: f32| 1.0 - (-std::f32::consts::TAU * hz / rate).exp();
        let mut out = vec![0.0f32; samples(LENGTH_S)];
        let length = out.len() as f32;
        for (i, slot) in out.iter_mut().enumerate().skip(samples(GAP_S)) {
            let t = i as f32 / rate - GAP_S;
            let along = i as f32 / length;
            let fall = 10f32.powf(-3.0 * t / DECAY_S) * (t / GATHER_S).min(1.0);
            let bright = BRIGHT_HZ[0] * (BRIGHT_HZ[1] / BRIGHT_HZ[0]).powf(along);
            treble += smoothing(bright) * (noise.next() - treble);
            bass += smoothing(BASS_HZ) * (treble - bass);
            // Faded out, so its end is not a click of its own.
            *slot = (treble - bass) * fall * (1.0 - along.powi(8));
        }
        let energy: f32 = out.iter().map(|x| x * x).sum();
        for x in &mut out {
            *x /= energy.sqrt();
        }
        out
    })
}

/// Samples the room is taken apart in, and the frequencies that tells apart.
const SPECTRUM: usize = 1 << 17;
pub const BIN_HZ: f32 = RENDER_RATE as f32 / SPECTRUM as f32;

/// What the room does to a steady tone at every [`BIN_HZ`], in each ear: how much of it
/// comes back, and how late. No two frequencies fare alike.
pub fn spectra() -> &'static [Vec<Complex32>; 2] {
    static SPECTRA: LazyLock<[Vec<Complex32>; 2]> = LazyLock::new(|| {
        let forward = FftPlanner::<f32>::new().plan_fft_forward(SPECTRUM);
        echoes().each_ref().map(|echo| {
            let silence = std::iter::repeat(Complex32::new(0.0, 0.0));
            let mut spectrum: Vec<Complex32> = echo
                .iter()
                .map(|x| Complex32::new(*x, 0.0))
                .chain(silence)
                .take(SPECTRUM)
                .collect();
            forward.process(&mut spectrum);
            spectrum.truncate(SPECTRUM / 2);
            spectrum
        })
    });
    &SPECTRA
}

/// The room at one ear, which goes on ringing from one stretch of sound to the next.
pub struct Room {
    /// What the room does to every frequency.
    answer: Vec<Complex32>,
    forward: Arc<dyn Fft<f32>>,
    back: Arc<dyn Fft<f32>>,
    /// Samples in half a stretch.
    block: usize,
    /// What earlier stretches left ringing.
    ringing: Vec<f32>,
}

impl Room {
    pub fn new(echo: &[f32]) -> Self {
        let size = (2 * echo.len()).next_power_of_two();
        let mut planner = FftPlanner::<f32>::new();
        let forward = planner.plan_fft_forward(size);
        let mut answer = vec![Complex32::new(0.0, 0.0); size];
        for (slot, x) in answer.iter_mut().zip(echo) {
            *slot = Complex32::new(x / size as f32, 0.0);
        }
        forward.process(&mut answer);
        Self {
            answer,
            forward,
            back: planner.plan_fft_inverse(size),
            block: size - echo.len() + 1,
            ringing: Vec::new(),
        }
    }

    /// Samples it takes at a time.
    pub fn stretch(&self) -> usize {
        2 * self.block
    }

    /// The next stretch as the room answers it, over what was ringing already. Only
    /// the last one may be shorter than [`Room::stretch`].
    pub fn answer(&mut self, dry: &[f32]) -> Vec<f32> {
        // Both halves in one go, one as the real part and one as the imaginary: the
        // echo is real, so they do not mix.
        let (first, second) = dry.split_at(self.block.min(dry.len()));
        let mut buffer = vec![Complex32::new(0.0, 0.0); self.answer.len()];
        for (slot, x) in buffer.iter_mut().zip(first) {
            slot.re = *x;
        }
        for (slot, x) in buffer.iter_mut().zip(second) {
            slot.im = *x;
        }
        self.forward.process(&mut buffer);
        for (x, h) in buffer.iter_mut().zip(&self.answer) {
            *x *= h;
        }
        self.back.process(&mut buffer);

        let mut out = std::mem::take(&mut self.ringing);
        out.resize(self.block + buffer.len(), 0.0);
        for (slot, x) in out.iter_mut().zip(&buffer) {
            *slot += x.re;
        }
        for (slot, x) in out[self.block..].iter_mut().zip(&buffer) {
            *slot += x.im;
        }
        self.ringing = out.split_off(dry.len());
        out
    }
}
