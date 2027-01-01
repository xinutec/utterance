//! A speaker and takes with every measurement known, so that a test can move one
//! and see what follows.

// Each test binary compiles this module in full but uses only the parts it needs,
// so anything another binary uses reads as dead code here.
#![expect(dead_code, reason = "each test binary uses only the parts it needs")]

use utterance_analysis::frame::Frame;
use utterance_analysis::partials::{Partial, Partials};
use utterance_analysis::speaker::{Brightness, Span, VowelSpace};
use utterance_analysis::texture::Texture;
use utterance_analysis::voiceprint::{Events, Formants, FrameGrid, Pitch, Source, Voiceprint};
use utterance_mapping::mapping::{Mapping, score};
use utterance_mapping::params::Params;
use utterance_mapping::score::Score;
use utterance_mapping::voice::Voice;

/// Frames in a second of every take here.
pub const SECOND: usize = 100;

/// Vowels at the corners and the middle of [`voice`]'s space, as `(f1, f2)`.
pub const MIDDLE: (f32, f32) = (550.0, 1650.0);
pub const BACK: (f32, f32) = (550.0, 950.0);
pub const FRONT: (f32, f32) = (550.0, 2350.0);
pub const OPEN: (f32, f32) = (780.0, 1650.0);
pub const CLOSED: (f32, f32) = (320.0, 1650.0);

/// What one mapping makes of a take by itself.
pub fn alone(mapping: Mapping, vp: &Voiceprint, voice: &Voice, params: Params) -> Score {
    score(&[mapping], vp, voice, params)
}

/// A harmonic series with these amplitudes.
pub fn partials(amplitude: impl Fn(u32) -> f32) -> Partials {
    Partials {
        frames_used: 500,
        f0_hz: Some(120.0),
        partials: (1..=16)
            .map(|k| Partial {
                number: k,
                ratio: k as f32,
                amplitude: amplitude(k),
                presence: 1.0,
            })
            .collect(),
    }
}

/// A speaker at 120 Hz with a rich scale, a dark vowel and a bright one.
pub fn voice() -> Voice {
    let dark = partials(|k| 0.9f32.powi(k as i32));
    let bright = partials(|k| 0.2 + 0.05 * k as f32);
    Voice::from_calibration(
        &dark,
        &[&dark, &bright],
        4.0,
        VowelSpace::new(300.0, 800.0, 900.0, 2400.0)
            .expect("a space")
            .with_f3(Span::new(2000.0, 3200.0)),
        Brightness::new(300.0, 3000.0),
        120.0,
    )
    .expect("a rich spectrum gives a voice")
}

/// A speaker with one interval to their name, which spans no lattice.
pub fn plain_voice() -> Voice {
    let thin = Partials {
        partials: partials(|_| 1.0).partials[..2].to_vec(),
        ..partials(|_| 1.0)
    };
    Voice::from_calibration(
        &thin,
        &[&thin],
        2.0,
        VowelSpace::new(300.0, 800.0, 900.0, 2400.0).expect("a space"),
        None,
        120.0,
    )
    .expect("a voice")
}

/// A take holding [`MIDDLE`] at 120 Hz, clear and loud, in which nothing happens.
pub fn take(frames: usize) -> Voiceprint {
    Voiceprint {
        schema_version: 9,
        source: Source {
            sample_rate_hz: 16_000,
            channels: 1,
            duration_s: frames as f32 / SECOND as f32,
            peak: 0.5,
            clipped_fraction: 0.0,
        },
        frame: FrameGrid {
            analysis_rate_hz: 16_000,
            hop_s: 1.0 / SECOND as f32,
            count: frames,
        },
        pitch: Pitch {
            hz: vec![Some(120.0); frames],
            aperiodicity: vec![0.05; frames],
            high_band_aperiodicity: vec![None; frames],
        },
        formants: Formants {
            f1: vec![Some(MIDDLE.0); frames],
            f2: vec![Some(MIDDLE.1); frames],
            f3: vec![Some(2600.0); frames],
        },
        rms_db: vec![-6.0; frames],
        events: Events {
            flux: vec![0.0; frames],
            onset_frames: Vec::new(),
            onset_times_s: Vec::new(),
        },
        partials: Partials {
            frames_used: 0,
            f0_hz: None,
            partials: Vec::new(),
        },
        // Tonal and dark, so no consonants unless a test adds them.
        texture: Texture {
            centroid_hz: vec![1000.0; frames],
            flatness: vec![0.01; frames],
            tilt_db_per_octave: vec![-9.0; frames],
        },
    }
}

/// Hold a vowel over some of a take.
pub fn say(vp: &mut Voiceprint, frames: std::ops::Range<usize>, vowel: (f32, f32)) {
    vp.formants.f1[frames.clone()].fill(Some(vowel.0));
    vp.formants.f2[frames].fill(Some(vowel.1));
}

/// Replace the voice with noise over some of a take.
pub fn hiss(vp: &mut Voiceprint, frames: std::ops::Range<usize>, centroid_hz: f32, flatness: f32) {
    vp.pitch.hz[frames.clone()].fill(None);
    vp.formants.f1[frames.clone()].fill(None);
    vp.formants.f2[frames.clone()].fill(None);
    vp.texture.centroid_hz[frames.clone()].fill(centroid_hz);
    vp.texture.flatness[frames].fill(flatness);
}

/// Mark where the sound changed.
pub fn onsets(vp: &mut Voiceprint, frames: &[usize]) {
    vp.events.onset_frames = frames.iter().copied().map(Frame).collect();
    vp.events.onset_times_s = frames.iter().map(|f| *f as f32 / SECOND as f32).collect();
}

/// Three seconds, a vowel to each, struck at the start of every one.
pub fn three(vowels: [(f32, f32); 3]) -> Voiceprint {
    let mut vp = take(3 * SECOND);
    onsets(&mut vp, &[0, 100, 200]);
    for (i, vowel) in vowels.into_iter().enumerate() {
        say(&mut vp, i * 100..(i + 1) * 100, vowel);
    }
    vp
}

/// The vowel swept slowly across the speaker's whole space.
pub fn swept(frames: usize) -> Voiceprint {
    let mut vp = take(frames);
    for i in 0..frames {
        let t = i as f32 / frames as f32;
        vp.formants.f1[i] = Some(320.0 + t * 460.0);
        vp.formants.f2[i] = Some(950.0 + t * 1400.0);
    }
    vp
}

/// The knobs at their defaults, except that nothing is smoothed, drifts or waits:
/// for tests of what a stream does rather than how fast.
pub fn direct() -> Params {
    Params {
        smooth: 0.0,
        drift: 0.0,
        settle: 0.0,
        ..Params::default()
    }
}

/// How far one pitch is above another, in cents.
pub fn cents(above: f32, below: f32) -> f32 {
    1200.0 * (above / below).log2()
}
