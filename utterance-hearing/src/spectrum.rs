//! Short-time spectra, scaled so a bin's power is on the sound-pressure scale.

use rustfft::num_complex::Complex32;
use rustfft::{Fft, FftPlanner};
use std::sync::Arc;

use crate::audio::FULL_SCALE_DB;

/// A window's shape. Which one is a trade between seeing in time and telling
/// neighbouring partials apart.
#[derive(Clone, Copy, Debug)]
pub enum Shape {
    /// Narrow main lobe.
    Hann,
    /// Sidelobes 58 dB down: a weak noise floor stays visible between partials.
    Blackman,
}

/// Successive windows of a signal, transformed one at a time so a long piece is
/// never held in memory as a spectrogram.
pub struct Stft {
    pub size: usize,
    pub hop: usize,
    window: Vec<f32>,
    fft: Arc<dyn Fft<f32>>,
    /// Turns a squared magnitude into power, where 1.0 is 0 dB SPL.
    power: f32,
}

impl Stft {
    pub fn new(size: usize, hop: usize, shape: Shape) -> Self {
        let window: Vec<f32> = (0..size)
            .map(|i| {
                let x = std::f32::consts::TAU * i as f32 / size as f32;
                match shape {
                    Shape::Hann => 0.5 - 0.5 * x.cos(),
                    Shape::Blackman => 0.42 - 0.5 * x.cos() + 0.08 * (2.0 * x).cos(),
                }
            })
            .collect();
        let energy: f32 = window.iter().map(|w| w * w).sum();
        // Parseval with the window divided out: the bins' powers sum to the
        // signal's, with a full-scale sine (mean square one half) at
        // `FULL_SCALE_DB`.
        let mean_square = 2.0 / (size as f32 * energy);
        Self {
            size,
            hop,
            window,
            fft: FftPlanner::new().plan_fft_forward(size),
            power: mean_square * 2.0 * 10f32.powf(FULL_SCALE_DB / 10.0),
        }
    }

    /// Windows covering `len` samples.
    pub fn count(&self, len: usize) -> usize {
        if len < self.size {
            usize::from(len > 0)
        } else {
            (len - self.size) / self.hop + 1
        }
    }

    /// Bins from zero up to and including Nyquist.
    pub fn bins(&self) -> usize {
        self.size / 2 + 1
    }

    /// Hand `each` every window's spectrum in order, non-negative bins only and
    /// scaled so `norm_sqr` is power on the sound-pressure scale.
    pub fn each(&self, samples: &[f32], mut each: impl FnMut(usize, &[Complex32])) {
        let scale = self.power.sqrt();
        let mut buffer = vec![Complex32::new(0.0, 0.0); self.size];
        for n in 0..self.count(samples.len()) {
            let start = n * self.hop;
            for (i, (slot, w)) in buffer.iter_mut().zip(&self.window).enumerate() {
                let s = samples.get(start + i).copied().unwrap_or(0.0);
                *slot = Complex32::new(s * w * scale, 0.0);
            }
            self.fft.process(&mut buffer);
            each(n, &buffer[..self.bins()]);
        }
    }
}

/// Power as a level in dB, floored so silence is quiet rather than infinite.
pub fn db(power: f32) -> f32 {
    10.0 * power.max(1e-12).log10()
}
