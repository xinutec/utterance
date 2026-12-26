//! Scores with known answers, and ways to measure what came out.

// Each test binary compiles this module in full but uses only the parts it needs,
// so anything another binary uses reads as dead code here.
#![expect(dead_code, reason = "each test binary uses only the parts it needs")]

use utterance_mapping::score::{Event, Field, NoiseEvent, Score};
use utterance_realisation::arrange::{Arrangement, Chorus, arrange};
use utterance_realisation::perform::{RENDER_RATE, Stereo, perform};

/// Seconds between frames of every field here.
const HOP_S: f32 = 0.01;

/// One arrangement played by itself, for as long as it lasts.
pub fn alone(piece: &Arrangement) -> Stereo {
    perform(&piece.clone().into(), piece.duration_s)
}

/// A score played by itself.
pub fn render(score: &Score) -> Stereo {
    alone(&arrange(score))
}

/// A dry score with nothing in it.
pub fn blank(duration_s: f32, palette: Vec<Vec<f32>>) -> Score {
    Score {
        duration_s,
        palette,
        detune_cents: 0.0,
        space: 0.0,
        field: None,
        events: Vec::new(),
        noise: Vec::new(),
    }
}

pub fn notes(duration_s: f32, spectrum: Vec<f32>, events: Vec<Event>) -> Score {
    Score {
        events,
        ..blank(duration_s, vec![spectrum])
    }
}

pub fn note(start_s: f32, duration_s: f32, hz: f32) -> Event {
    Event {
        start_s,
        duration_s,
        hz,
        amplitude: 1.0,
        colour_from: 0.0,
        colour_to: 0.0,
    }
}

/// Voices holding still for the whole piece.
pub fn held(duration_s: f32, voices: &[f32]) -> Field {
    let frames = (duration_s / HOP_S).round() as usize;
    Field {
        hop_s: HOP_S,
        voices: voices.iter().map(|hz| vec![*hz; frames]).collect(),
        gains: vec![vec![0.6; frames]; voices.len()],
        colour: vec![0.0; frames],
        breath: vec![0.0; frames],
    }
}

pub fn sustained(field: Field, spectrum: Vec<f32>) -> Score {
    let duration_s = field.frames() as f32 * field.hop_s;
    Score {
        field: Some(field),
        ..blank(duration_s, vec![spectrum])
    }
}

pub fn consonant(start_s: f32, duration_s: f32, centre_hz: f32, bandwidth_hz: f32) -> NoiseEvent {
    NoiseEvent {
        start_s,
        duration_s,
        centre_hz,
        bandwidth_hz,
        amplitude: 1.0,
    }
}

/// The part of a piece that sounds throughout.
pub fn chorus(piece: &Arrangement) -> &Chorus {
    piece.chorus.as_ref().expect("a chorus")
}

/// One voice held where a listener would have to turn to it.
pub fn aside(hz: f32, duration_s: f32, pan: f32) -> Arrangement {
    let mut piece = arrange(&sustained(held(duration_s, &[hz]), vec![1.0]));
    for line in piece.chorus.iter_mut().flat_map(|t| &mut t.lines) {
        line.pan = pan;
    }
    piece
}

pub fn sample(seconds: f32) -> usize {
    (seconds * RENDER_RATE as f32) as usize
}

/// Level of both ears together over a stretch.
pub fn level(sound: &Stereo, from_s: f32, to_s: f32) -> f32 {
    let span = sample(from_s)..sample(to_s).min(sound.left.len());
    let power = |x: &[f32]| x.iter().map(|s| s * s).sum::<f32>() / x.len().max(1) as f32;
    (power(&sound.left[span.clone()]) + power(&sound.right[span])).sqrt()
}

pub fn db(ratio: f32) -> f32 {
    20.0 * ratio.log10()
}

pub fn peak(sound: &Stereo) -> f32 {
    sound
        .left
        .iter()
        .chain(&sound.right)
        .fold(0.0, |most, s| most.max(s.abs()))
}

/// Loudness of a finished sound in LUFS, as ITU-R BS.1770 measures it: its two filters
/// run over the samples, and what falls ten below the rest left out.
pub fn lufs(sound: &Stereo) -> f32 {
    let rate = f64::from(RENDER_RATE);
    let filter = |x: &[f64], corner: f64, q: f64, above: fn(f64, f64) -> [f64; 3]| -> Vec<f64> {
        let k = (std::f64::consts::PI * corner / rate).tan();
        let a0 = 1.0 + k / q + k * k;
        let [b0, b1, b2] = above(k, q);
        let (a1, a2) = (2.0 * (k * k - 1.0) / a0, (1.0 - k / q + k * k) / a0);
        let (mut x1, mut x2, mut y1, mut y2) = (0.0, 0.0, 0.0, 0.0);
        x.iter()
            .map(|&x0| {
                let y0 = (b0 * x0 + b1 * x1 + b2 * x2) / a0 - a1 * y1 - a2 * y2;
                (x2, x1, y2, y1) = (x1, x0, y1, y0);
                y0
            })
            .collect()
    };
    let weighed = |x: &[f32]| -> Vec<f64> {
        let x: Vec<f64> = x.iter().map(|s| f64::from(*s)).collect();
        let shelved = filter(&x, 1_681.974_45, 0.707_175_24, |k, q| {
            let top = 10f64.powf(3.999_843_85 / 20.0);
            let middle = top.powf(0.499_666_77) * k / q;
            [
                top + middle + k * k,
                2.0 * (k * k - top),
                top - middle + k * k,
            ]
        });
        // The standard leaves this one's gain a hair above one.
        filter(&shelved, 38.135_47, 0.500_327_04, |k, q| {
            let a0 = 1.0 + k / q + k * k;
            [a0, -2.0 * a0, a0]
        })
    };
    let (left, right) = (weighed(&sound.left), weighed(&sound.right));
    let power = |x: &[f64]| x.iter().map(|s| s * s).sum::<f64>() / x.len() as f64;
    let blocks: Vec<f64> = left
        .windows(17_640)
        .zip(right.windows(17_640))
        .step_by(4_410)
        .map(|(l, r)| power(l) + power(r))
        .collect();
    let mean = |p: &[f64]| p.iter().sum::<f64>() / p.len() as f64;
    let lufs = |p: f64| -0.691 + 10.0 * p.log10();
    let loud: Vec<f64> = blocks.into_iter().filter(|p| lufs(*p) > -70.0).collect();
    let gate = mean(&loud) / 10.0;
    let kept: Vec<f64> = loud.into_iter().filter(|p| *p > gate).collect();
    lufs(mean(&kept)) as f32
}

/// Amplitude at one frequency, over a stretch faded in and out so its ends do not
/// show as other frequencies.
pub fn amplitude_at(x: &[f32], hz: f64) -> f64 {
    let (re, im, weight) = x.iter().enumerate().fold((0.0, 0.0, 0.0), |sum, (i, s)| {
        let fade = (std::f64::consts::PI * i as f64 / x.len() as f64)
            .sin()
            .powi(2);
        let turn = std::f64::consts::TAU * hz * i as f64 / f64::from(RENDER_RATE);
        let s = f64::from(*s) * fade;
        (sum.0 + s * turn.cos(), sum.1 - s * turn.sin(), sum.2 + fade)
    });
    2.0 * re.hypot(im) / weight
}

/// How far a partial sits from `hz` over the second starting at `from_s`, in
/// cents: how fast its phase turns against a true tone's.
pub fn cents_off(x: &[f32], hz: f64, from_s: usize) -> f64 {
    let rate = f64::from(RENDER_RATE);
    let hop = RENDER_RATE as usize / 100;
    let phases: Vec<f64> = (0..100)
        .map(|h| {
            let start = from_s * RENDER_RATE as usize + h * hop;
            let (re, im) = (start..start + hop).fold((0.0, 0.0), |(re, im), i| {
                let turn = std::f64::consts::TAU * hz * i as f64 / rate;
                let fade = (std::f64::consts::PI * (i - start) as f64 / hop as f64).sin();
                let s = f64::from(x[i]) * fade * fade;
                (re + s * turn.cos(), im - s * turn.sin())
            });
            im.atan2(re)
        })
        .collect();
    let turned: f64 = phases
        .windows(2)
        .map(|w| {
            let step = w[1] - w[0];
            step - std::f64::consts::TAU * (step / std::f64::consts::TAU).round()
        })
        .sum();
    1200.0 * ((hz + turned / 0.99 / std::f64::consts::TAU) / hz).log2()
}

/// How periodic a stretch is: correlation with itself one period later, near 1 for
/// a tone and near 0 for noise.
pub fn periodicity(x: &[f32], hz: f32) -> f32 {
    let lag = (RENDER_RATE as f32 / hz).round() as usize;
    let dot: f32 = x.windows(lag + 1).map(|w| w[0] * w[lag]).sum();
    let energy: f32 = x[..x.len() - lag].iter().map(|s| s * s).sum();
    dot / energy.max(f32::MIN_POSITIVE)
}

/// The largest jump between neighbouring samples.
pub fn largest_step(x: &[f32]) -> f32 {
    x.windows(2)
        .fold(0.0, |most, w| most.max((w[1] - w[0]).abs()))
}
