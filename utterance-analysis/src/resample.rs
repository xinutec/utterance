//! Band-limited sample-rate conversion.
//!
//! Everything downstream analyses at [`ANALYSIS_RATE`], so a voiceprint means the
//! same thing whatever the recording device produced. Frame indices are only
//! comparable across recordings if the rate underneath them is fixed.

use crate::sums::dot;

/// The rate all analysis runs at.
///
/// 16 kHz is the speech-analysis convention: it carries the whole f0 range and
/// the first three formants with room to spare, and the 8 kHz ceiling only
/// clips fricative energy we measure in aggregate rather than resolve.
pub const ANALYSIS_RATE: u32 = 16_000;

/// Zero crossings of the sinc kernel retained on each side. Higher is a longer
/// filter and a sharper transition; 16 puts the stopband well below the noise
/// floor of any real microphone.
const ZERO_CROSSINGS: usize = 16;

/// Resample `input` from `from_rate` to `to_rate` by windowed-sinc interpolation.
///
/// The kernel is a Blackman-windowed sinc, widened by the conversion ratio when
/// downsampling so it doubles as the anti-alias filter. Equal rates return the
/// input untouched — not merely approximately, exactly, so a 16 kHz recording is
/// never degraded by a no-op conversion.
pub fn resample(input: &[f32], from_rate: u32, to_rate: u32) -> Vec<f32> {
    if from_rate == to_rate || input.is_empty() || from_rate == 0 || to_rate == 0 {
        return input.to_vec();
    }

    // In lowest terms: every `from` samples in give `to` out, and an output sample
    // falls at one of `to` places between two inputs, so there are that many
    // kernels and each is worked out once.
    let common = gcd(from_rate, to_rate);
    let (from, to) = ((from_rate / common) as usize, (to_rate / common) as usize);
    let ratio = to as f64 / from as f64;
    // Relative to the *input* Nyquist. Upsampling needs no filtering (the band
    // is already narrower than the new Nyquist); downsampling must cut to the
    // new Nyquist or the discarded band folds back as alias.
    let cutoff = ratio.min(1.0);
    let half = (ZERO_CROSSINGS as f64 / cutoff).ceil() as usize;
    let kernels: Vec<Vec<f32>> = (0..to)
        .map(|place| {
            (0..2 * half)
                .map(|k| {
                    // From the output sample to the k-th input the kernel covers.
                    let t = place as f64 / to as f64 + half as f64 - 1.0 - k as f64;
                    (blackman(t / half as f64) * sinc(cutoff * t) * cutoff) as f32
                })
                .collect()
        })
        .collect();

    let out_len = (input.len() as f64 * ratio).round() as usize;
    (0..out_len)
        .map(|n| {
            // Where this output sample sits on the input timeline.
            let (before, kernel) = (n * from / to, &kernels[n * from % to]);
            // The kernel starts `half - 1` samples back, which at the start of the
            // take is before it: that much of it is skipped, as it is at the end.
            let first = (before + 1).saturating_sub(half);
            let skipped = (half - 1).saturating_sub(before);
            let covered = input.get(first..).unwrap_or_default();
            dot(covered, &kernel[skipped..])
        })
        .collect()
}

fn gcd(a: u32, b: u32) -> u32 {
    // Euclid's, whose remainders halve every two steps: 64 is past any pair of u32s.
    let (gcd, _) = (0..64).fold((a, b), |(a, b), _| if b == 0 { (a, 0) } else { (b, a % b) });
    gcd
}

/// Normalised sinc, sin(pi x) / (pi x), with the removable singularity filled in.
fn sinc(x: f64) -> f64 {
    if x.abs() < 1e-12 {
        1.0
    } else {
        let pix = std::f64::consts::PI * x;
        pix.sin() / pix
    }
}

/// Blackman window over `u` in [-1, 1]; zero outside.
fn blackman(u: f64) -> f64 {
    if u.abs() > 1.0 {
        return 0.0;
    }
    // Map [-1, 1] onto [0, 1] for the standard form.
    let x = f64::midpoint(u, 1.0);
    let two_pi_x = 2.0 * std::f64::consts::PI * x;
    0.42 - 0.5 * two_pi_x.cos() + 0.08 * (2.0 * two_pi_x).cos()
}

/// Mix interleaved multi-channel samples down to mono by averaging, where they are.
///
/// Averaging, not picking channel 0: a stereo recording of one voice usually has
/// the signal in both channels, and dropping one throws away 3 dB of SNR.
pub fn to_mono(mut interleaved: Vec<f32>, channels: u16) -> Vec<f32> {
    let ch = usize::from(channels.max(1));
    if ch > 1 {
        let frames = interleaved.len() / ch;
        for i in 0..frames {
            let sum: f32 = interleaved[i * ch..(i + 1) * ch].iter().sum();
            interleaved[i] = sum / ch as f32;
        }
        interleaved.truncate(frames);
        interleaved.shrink_to_fit();
    }
    interleaved
}
