//! Every piece as loud as every other, measured on the finished sound by the standard
//! broadcasters use: of two things compared, the louder always seems the better.

mod common;

use common::*;
use utterance_mapping::score::Score;
use utterance_realisation::loudness::gain_to_match;
use utterance_realisation::perform::Stereo;
use utterance_realisation::render;

const TARGET_LUFS: f32 = -20.0;

fn assert_as_loud(name: &str, score: &Score) {
    let off = lufs(&render(score)) - TARGET_LUFS;
    assert!(off.abs() < 1.0, "{name} is {off:+.1} dB out");
}

/// A dark voice, and a bright one with most of what it has where the ear is keenest.
fn colours() -> [(&'static str, Vec<f32>); 2] {
    let falling = |by: f32| (1..=24).map(|k| (k as f32).powf(-by)).collect();
    [("dark", falling(3.0)), ("bright", falling(0.3))]
}

#[test]
fn a_piece_is_as_loud_whatever_its_colour_and_its_room() {
    for (name, spectrum) in colours() {
        for space in [0.0, 0.5, 1.0] {
            for chord in [&[110.0][..], &[130.0, 197.0, 262.0, 330.0, 523.0, 660.0]] {
                let score = Score {
                    space,
                    ..sustained(held(5.0, chord), spectrum.clone())
                };
                let voices = chord.len();
                assert_as_loud(&format!("{voices} {name} voices, space {space}"), &score);
            }
        }
    }
}

#[test]
fn bells_are_as_loud_as_voices() {
    for (name, spectrum) in colours() {
        for space in [0.0, 1.0] {
            let struck = (0..20)
                .map(|i| note(0.25 * i as f32, 1.5, 200.0 + 13.7 * i as f32))
                .collect();
            let score = Score {
                space,
                ..notes(5.0, spectrum.clone(), struck)
            };
            assert_as_loud(&format!("{name} bells, space {space}"), &score);
        }
    }
}

#[test]
fn breath_alone_is_as_loud_as_notes() {
    let mut field = held(5.0, &[330.0]);
    field.breath.fill(1.0);
    assert_as_loud("breath", &sustained(field, vec![1.0, 0.5]));
}

#[test]
fn the_recording_can_be_played_as_loud_as_the_piece() {
    // A tone at -12 dBFS with as much silence after it, in both ears.
    let mut rms_db = vec![-12.0f32; 600];
    rms_db[300..].fill(-90.0);
    let peak = 10f32.powf(-12.0 / 20.0) * std::f32::consts::SQRT_2 * gain_to_match(&rms_db);
    let ear: Vec<f32> = (0..6 * sample(1.0))
        .map(|i| {
            let on = if i < 3 * sample(1.0) { peak } else { 0.0 };
            on * (std::f32::consts::TAU * 400.0 * i as f32 / 44_100.0).sin()
        })
        .collect();
    let off = lufs(&Stereo {
        left: ear.clone(),
        right: ear,
    }) - TARGET_LUFS;
    assert!(off.abs() < 1.0, "{off:+.1} dB out");
    assert_eq!(gain_to_match(&[-120.0; 50]), 1.0);
}
