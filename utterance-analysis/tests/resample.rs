//! Sample-rate conversion: does it preserve what is in band and reject what is not.

mod common;

use common::{cycles, rms, sine};
use utterance_analysis::resample::{ANALYSIS_RATE, resample, to_mono};

#[test]
fn equal_rates_are_an_exact_noop() {
    let x = sine(440.0, 48_000, 0.05);
    assert_eq!(resample(&x, 48_000, 48_000), x);
}

#[test]
fn downsampling_preserves_frequency() {
    // 1 second of 440 Hz at 48k -> 16k should still be 440 cycles.
    let y = resample(&sine(440.0, 48_000, 1.0), 48_000, ANALYSIS_RATE);
    assert_eq!(y.len(), 16_000);
    // Allow one cycle of slop at the truncated edges.
    let c = cycles(&y);
    assert!((439..=441).contains(&c), "expected ~440 cycles, got {c}");
}

#[test]
fn upsampling_preserves_frequency() {
    let y = resample(&sine(200.0, 16_000, 1.0), 16_000, 48_000);
    assert_eq!(y.len(), 48_000);
    let c = cycles(&y);
    assert!((199..=201).contains(&c), "expected ~200 cycles, got {c}");
}

#[test]
fn downsampling_rejects_content_above_the_new_nyquist() {
    // 7 kHz survives a 48k -> 16k conversion (under the 8 kHz Nyquist); 12 kHz
    // must be filtered out rather than folded back to 4 kHz.
    let keep = resample(&sine(7_000.0, 48_000, 0.5), 48_000, ANALYSIS_RATE);
    let dropped = resample(&sine(12_000.0, 48_000, 0.5), 48_000, ANALYSIS_RATE);
    assert!(
        rms(&keep) > 0.5,
        "in-band tone was attenuated: {}",
        rms(&keep)
    );
    assert!(
        rms(&dropped) < 0.02,
        "out-of-band tone aliased through: {}",
        rms(&dropped)
    );
}

#[test]
fn an_empty_signal_resamples_to_nothing() {
    assert!(resample(&[], 48_000, ANALYSIS_RATE).is_empty());
}

#[test]
fn mono_mixdown_averages_channels() {
    let stereo = vec![1.0, 0.0, 0.5, 0.5, -1.0, 1.0];
    assert_eq!(to_mono(stereo, 2), [0.5, 0.5, 0.0]);
    // Half a moment at the end belongs to none.
    assert_eq!(to_mono(vec![3.0, 0.0, 0.0, 1.0], 3), [1.0]);
}

#[test]
fn mono_input_passes_through_the_mixdown() {
    let mono = vec![0.1f32, -0.2, 0.3];
    assert_eq!(to_mono(mono.clone(), 1), mono);
}

/// The same conversion as the textbook writes it: every output sample its own sum,
/// with nothing worked out beforehand.
fn by_the_book(input: &[f32], from: u32, to: u32) -> Vec<f32> {
    use std::f64::consts::PI;
    let ratio = f64::from(to) / f64::from(from);
    let cutoff = ratio.min(1.0);
    let half = (16.0 / cutoff).ceil();
    (0..(input.len() as f64 * ratio).round() as usize)
        .map(|n| {
            let centre = n as f64 / ratio;
            let sum: f64 = input
                .iter()
                .enumerate()
                .map(|(j, x)| (centre - j as f64, f64::from(*x)))
                .filter(|(t, _)| *t > -half && *t <= half)
                .map(|(t, x)| {
                    let turn = PI * (t / half + 1.0);
                    let window = 0.42 - 0.5 * turn.cos() + 0.08 * (2.0 * turn).cos();
                    let at = PI * cutoff * t;
                    let sinc = if at.abs() < 1e-12 { 1.0 } else { at.sin() / at };
                    x * window * sinc * cutoff
                })
                .sum();
            sum as f32
        })
        .collect()
}

#[test]
fn every_rate_a_recorder_uses_is_converted_by_the_book() {
    // Including ones whose samples and ours almost never coincide, from the first
    // sample to the last.
    for from in [8_000, 11_025, 22_050, 44_056, 44_100, 48_000, 96_000] {
        let input: Vec<f32> = (0..from as usize / 20)
            .map(|i| ((i * 7919) % 211) as f32 / 105.0 - 1.0)
            .collect();
        let got = resample(&input, from, ANALYSIS_RATE);
        let wanted = by_the_book(&input, from, ANALYSIS_RATE);
        assert_eq!(got.len(), wanted.len());
        for (i, (a, b)) in got.iter().zip(&wanted).enumerate() {
            assert!((a - b).abs() < 2e-5, "{from} Hz, sample {i}: {a} for {b}");
        }
    }
}
