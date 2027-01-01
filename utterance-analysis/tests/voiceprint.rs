//! The whole pipeline: audio in, a coherent voiceprint out.

mod common;

use common::{sine, vowel, wav_bytes};
use utterance_analysis::frame::Frame;
use utterance_analysis::resample::ANALYSIS_RATE;
use utterance_analysis::voiceprint::{Source, Voiceprint};
use utterance_analysis::{AnalysisError, analyse, analyse_wav, energy};

fn source(secs: f32) -> Source {
    Source {
        sample_rate_hz: ANALYSIS_RATE,
        channels: 1,
        duration_s: secs,
        peak: 1.0,
        clipped_fraction: 0.0,
    }
}

#[test]
fn every_series_is_the_length_the_grid_declares() {
    // The invariant the whole document rests on: series are read side by side by
    // frame index, so a length mismatch is a silent misalignment.
    let vp = analyse(&vowel(120.0, 2.0), source(2.0));
    assert_eq!(vp.pitch.hz.len(), vp.frame.count);
    assert_eq!(vp.pitch.aperiodicity.len(), vp.frame.count);
    assert_eq!(vp.pitch.high_band_aperiodicity.len(), vp.frame.count);
    assert_eq!(vp.rms_db.len(), vp.frame.count);
    assert_eq!(vp.events.flux.len(), vp.frame.count);
}

#[test]
fn the_high_band_is_measured_exactly_where_the_voice_is() {
    // A period is needed to measure against, so an unvoiced frame has no value
    // rather than a guess.
    let vp = analyse(&vowel(120.0, 2.0), source(2.0));
    for (hz, high) in vp.pitch.hz.iter().zip(&vp.pitch.high_band_aperiodicity) {
        assert_eq!(hz.is_some(), high.is_some());
    }
    assert!(vp.pitch.high_band_aperiodicity.iter().any(Option::is_some));
}

#[test]
fn onset_frames_and_times_agree() {
    let vp = analyse(&vowel(120.0, 2.0), source(2.0));
    assert_eq!(vp.events.onset_frames.len(), vp.events.onset_times_s.len());
    for (&Frame(f), &t) in vp.events.onset_frames.iter().zip(&vp.events.onset_times_s) {
        assert!((t - f as f32 * vp.frame.hop_s).abs() < 1e-6);
        assert!(
            f < vp.frame.count,
            "onset frame {f} is off the end of the grid"
        );
    }
}

#[test]
fn analysis_is_deterministic() {
    // Byte for byte, not approximately. Fixtures are worthless otherwise, and so
    // is telling "the mapping changed" apart from "the analyser drifted".
    let x = vowel(140.0, 1.0);
    let a = serde_json::to_string(&analyse(&x, source(1.0))).unwrap();
    let b = serde_json::to_string(&analyse(&x, source(1.0))).unwrap();
    assert_eq!(a, b);
}

#[test]
fn a_sustained_vowel_is_mostly_voiced() {
    let vp = analyse(&vowel(120.0, 2.0), source(2.0));
    assert!(
        vp.pitch.voiced_fraction() > 0.9,
        "got {}",
        vp.pitch.voiced_fraction()
    );
}

#[test]
fn silence_is_entirely_unvoiced() {
    let vp = analyse(&vec![0.0f32; ANALYSIS_RATE as usize], source(1.0));
    assert_eq!(vp.pitch.voiced_fraction(), 0.0);
    assert!(vp.events.onset_frames.is_empty());
    assert!(vp.rms_db.iter().all(|&d| d == energy::SILENCE_DB));
}

#[test]
fn voiceprint_survives_a_json_round_trip() {
    let vp = analyse(&vowel(120.0, 0.5), source(0.5));
    let json = serde_json::to_string(&vp).unwrap();
    let back: Voiceprint = serde_json::from_str(&json).unwrap();
    assert_eq!(serde_json::to_string(&back).unwrap(), json);
}

#[test]
fn a_recording_shorter_than_the_minimum_is_rejected() {
    // Rejected loudly rather than analysed into a grid of edge artefacts.
    let short = wav_bytes(&vowel(120.0, 0.1), ANALYSIS_RATE);
    assert!(matches!(
        analyse_wav(&short),
        Err(AnalysisError::TooShort { .. })
    ));
}

#[test]
fn the_wav_path_and_the_sample_path_agree() {
    let x = vowel(150.0, 1.0);
    let from_wav = analyse_wav(&wav_bytes(&x, ANALYSIS_RATE)).unwrap();
    let direct = analyse(&x, source(1.0));
    // The WAV path round-trips through 16-bit ints, so pitch shifts by fractions
    // of a hertz; the frame grid must match exactly.
    assert_eq!(from_wav.frame.count, direct.frame.count);
    assert!((from_wav.pitch.voiced_fraction() - direct.pitch.voiced_fraction()).abs() < 0.05);
}

#[test]
fn a_recording_at_another_rate_lands_on_the_same_grid() {
    // The reason resampling exists: frame indices must mean the same thing
    // whatever the recording device produced. A 48 kHz take and a 16 kHz take of
    // the same duration must produce the same number of frames, and report the
    // same pitch, while remembering the rate they arrived at.
    let seconds = 1.0;
    let at_48k = analyse_wav(&wav_bytes(&sine(150.0, 48_000, seconds), 48_000)).unwrap();
    let at_16k = analyse_wav(&wav_bytes(
        &sine(150.0, ANALYSIS_RATE, seconds),
        ANALYSIS_RATE,
    ))
    .unwrap();

    assert_eq!(at_48k.source.sample_rate_hz, 48_000);
    assert_eq!(at_48k.frame.analysis_rate_hz, ANALYSIS_RATE);
    assert_eq!(at_48k.frame.count, at_16k.frame.count);
    assert!((at_48k.frame.hop_s - 0.01).abs() < 1e-6);

    let median = |vp: &Voiceprint| {
        let mut hz: Vec<f32> = vp.pitch.hz.iter().flatten().copied().collect();
        hz.sort_by(f32::total_cmp);
        hz[hz.len() / 2]
    };
    assert!((median(&at_48k) - median(&at_16k)).abs() < 1.0);
}

#[test]
fn a_stretch_is_the_same_frames_in_every_series() {
    let sung: Vec<f32> = [vowel(120.0, 1.0), vowel(180.0, 1.5)].concat();
    let vp = analyse(&sung, source(2.5));
    let some = vp.between(0.5..2.0);
    assert_eq!((some.frame.count, some.source.duration_s), (150, 1.5));
    assert_eq!(some.pitch.hz, vp.pitch.hz[50..200]);
    assert_eq!(some.pitch.aperiodicity, vp.pitch.aperiodicity[50..200]);
    let high = (
        &some.pitch.high_band_aperiodicity,
        &vp.pitch.high_band_aperiodicity,
    );
    assert_eq!(*high.0, high.1[50..200]);
    for (some, all) in [
        (&some.formants.f1, &vp.formants.f1),
        (&some.formants.f2, &vp.formants.f2),
        (&some.formants.f3, &vp.formants.f3),
    ] {
        assert_eq!(*some, all[50..200]);
    }
    for (some, all) in [
        (&some.rms_db, &vp.rms_db),
        (&some.events.flux, &vp.events.flux),
        (&some.texture.centroid_hz, &vp.texture.centroid_hz),
        (&some.texture.flatness, &vp.texture.flatness),
        (
            &some.texture.tilt_db_per_octave,
            &vp.texture.tilt_db_per_octave,
        ),
    ] {
        assert_eq!(*some, all[50..200]);
    }
    let within = |f: &&Frame| (50..200).contains(&f.0);
    let moved = vp.events.onset_frames.iter().filter(within);
    let moved: Vec<Frame> = moved.map(|f| Frame(f.0 - 50)).collect();
    assert!(!moved.is_empty(), "nothing happens in it");
    assert_eq!(some.events.onset_frames, moved);
    for (Frame(f), t) in moved.iter().zip(&some.events.onset_times_s) {
        assert!((t - *f as f32 * 0.01).abs() < 1e-5);
    }
}

#[test]
fn a_stretch_is_no_more_than_there_is() {
    let vp = analyse(&vowel(120.0, 1.0), source(1.0));
    let written = |vp: &Voiceprint| serde_json::to_string(vp).unwrap();
    assert_eq!(written(&vp.between(0.0..60.0)), written(&vp));
    assert_eq!(written(&vp.between(-1.0..1.0)), written(&vp));
    for nothing in [0.5..0.5, 7.0..9.0] {
        assert_eq!(vp.between(nothing).frame.count, 0);
    }
}

#[test]
fn a_voice_is_found_between_what_is_not_one() {
    // A knock as loud as the voice, a second after it.
    let quiet = |secs: f32| vec![0.0; (secs * ANALYSIS_RATE as f32) as usize];
    let (sung, knock) = (vowel(140.0, 1.0), common::noise(0.06));
    let all = [quiet(0.5), sung, quiet(1.0), knock, quiet(0.14)].concat();
    let voice = analyse(&all, source(2.7)).voice_s();
    assert!((voice.start - 0.5).abs() < 0.06, "{voice:?}");
    assert!((voice.end - 1.5).abs() < 0.06, "{voice:?}");
    // Somebody who stops for breath, and goes on, is one voice from the first to the last.
    let (one, other) = (vowel(140.0, 0.6), vowel(160.0, 0.6));
    let phrases = [quiet(0.2), one, quiet(0.9), other, quiet(0.4)].concat();
    let voice = analyse(&phrases, source(2.7)).voice_s();
    assert!((voice.start - 0.2).abs() < 0.06, "{voice:?}");
    assert!((voice.end - 2.3).abs() < 0.06, "{voice:?}");
    // What runs into it is a part of it, pitch or none.
    let breath = [
        quiet(0.3),
        common::noise(0.3),
        quiet(0.2),
        common::noise(0.2),
    ]
    .concat();
    let breathed = [breath, vowel(140.0, 1.0), quiet(0.7)].concat();
    let voice = analyse(&breathed, source(2.7)).voice_s();
    assert!((voice.start - 0.3).abs() < 0.06, "{voice:?}");
    assert!((voice.end - 2.0).abs() < 0.06, "{voice:?}");
    // But not the music they sang over, out of a loudspeaker.
    let music: Vec<f32> = vowel(220.0, 2.7).iter().map(|x| 0.05 * x).collect();
    let both: Vec<f32> = all.iter().zip(&music).map(|(a, b)| a + b).collect();
    let over = analyse(&both, source(2.7)).voice_s();
    assert!((over.start - 0.5).abs() < 0.06, "{over:?}");
    assert!((over.end - 1.5).abs() < 0.06, "{over:?}");
    // By itself it is what there is.
    let music = analyse(&music, source(2.7)).voice_s();
    assert!(music.start < 0.1 && music.end > 2.6, "{music:?}");
    // And without one it is all of it: a whisper is somebody too.
    let whisper = analyse(&common::noise(1.0), source(1.0));
    assert_eq!(whisper.voice_s(), 0.0..1.0);
}
