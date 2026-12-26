//! The models against the sounds that define their units, and against published
//! curves. These are what make a figure mean something: were one to move, every
//! verdict built on it would quietly mean something else.

mod common;

use common::{at, cents, chord, mono, noise, pulsing, tone};
use utterance_hearing::audio::Audio;
use utterance_hearing::compare::listen;
use utterance_hearing::loudness;

/// Mean of one quality over a sound, leaving out its first and last moment.
fn typical(audio: &Audio, of: fn(&utterance_hearing::compare::Moment) -> f32) -> f32 {
    let moments = listen(audio).moments;
    let inner = &moments[1..moments.len() - 1];
    inner.iter().map(of).sum::<f32>() / inner.len() as f32
}

#[track_caller]
fn near(what: &str, got: f32, want: f32, within: f32) {
    assert!(
        (got - want).abs() <= within,
        "{what}: {got:.3}, should be {want} ± {within}"
    );
}

#[test]
fn loudness_is_the_level_of_the_1_khz_tone_that_sounds_as_loud() {
    // The definition of the phon (ISO 532-1), at four levels.
    for db in [40.0, 50.0, 60.0, 70.0] {
        near(
            &format!("1 kHz at {db} dB"),
            typical(&at(&tone(1000.0, 2.0), db), |m| m.loudness),
            db,
            0.7,
        );
    }
}

#[test]
fn ten_decibels_sound_twice_as_loud() {
    near("sones at 40 phon", loudness::phons(1.0), 40.0, 0.01);
    near("sones at 50 phon", loudness::phons(2.0), 50.0, 0.01);
}

#[test]
fn a_wide_sound_is_louder_than_a_narrow_one_at_the_same_level() {
    // White noise at 60 dB is as loud as a 1 kHz tone at about 73.
    near(
        "white noise at 60 dB",
        typical(&at(&noise(3, 2.0), 60.0), |m| m.loudness),
        73.4,
        1.5,
    );
}

#[test]
fn brightness_follows_where_the_sound_sits() {
    // One acum is a narrow noise at 1 kHz, which a tone there comes close to;
    // the others are DIN 45692 as an independent implementation works it out.
    for (hz, acum) in [(250.0, 0.37), (1000.0, 1.02), (4000.0, 2.83)] {
        near(
            &format!("{hz} Hz"),
            typical(&at(&tone(hz, 2.0), 60.0), |m| m.brightness),
            acum,
            0.06 * acum,
        );
    }
    near(
        "white noise",
        typical(&at(&noise(3, 2.0), 60.0), |m| m.brightness),
        2.7,
        0.1,
    );
}

#[test]
fn roughness_is_strongest_at_seventy_beats_a_second() {
    let rough = |times: f32| typical(&at(&pulsing(1000.0, times, 2.0), 60.0), |m| m.roughness);
    // The definition of the asper, and the curve either side of it (Daniel and
    // Weber 1997).
    near("70 a second", rough(70.0), 1.0, 0.05);
    near("40 a second", rough(40.0), 0.65, 0.1);
    near("100 a second", rough(100.0), 0.78, 0.1);
    near("160 a second", rough(160.0), 0.32, 0.1);
    near("4 a second", rough(4.0), 0.0, 0.08);
}

#[test]
fn wobble_is_strongest_at_four_swells_a_second() {
    let wobble = |times: f32| typical(&at(&pulsing(1000.0, times, 5.0), 60.0), |m| m.wobble);
    // The definition of the vacil, and the curve either side (Zwicker and Fastl).
    near("4 a second", wobble(4.0), 1.0, 0.1);
    near("1 a second", wobble(1.0), 0.47, 0.15);
    near("8 a second", wobble(8.0), 0.8, 0.2);
    near("70 a second", wobble(70.0), 0.0, 0.05);
}

#[test]
fn neither_a_steady_tone_nor_noise_is_rough() {
    near(
        "a tone",
        typical(&at(&tone(1000.0, 2.0), 60.0), |m| m.roughness),
        0.0,
        0.02,
    );
    near(
        "noise",
        typical(&at(&noise(3, 2.0), 60.0), |m| m.roughness),
        0.0,
        0.12,
    );
}

#[test]
fn a_semitone_is_the_roughest_way_to_combine_two_notes() {
    // Where the published model fails for music, and this one departs from it.
    let rough = |apart: f32| {
        let chord = chord(&[200.0, cents(200.0, apart)], 2.0);
        typical(&at(&chord, 65.0), |m| m.roughness)
    };
    let semitone = rough(100.0);
    for (name, upper) in [("fifth", 702.0), ("major third", 386.0), ("tritone", 600.0)] {
        assert!(
            semitone > rough(upper),
            "a {name} came out rougher than a semitone"
        );
    }
}

/// Three or fewer notes, in semitones above 250 Hz.
fn notes(semitones: &[f32]) -> Vec<f32> {
    let notes: Vec<f32> = semitones.iter().map(|s| cents(250.0, 100.0 * s)).collect();
    chord(&notes, 2.0)
}

#[test]
fn a_cluster_is_rougher_than_a_chord_in_tune() {
    let rough = |semitones: &[f32]| typical(&at(&notes(semitones), 65.0), |m| m.roughness);
    let (major, cluster) = (rough(&[0.0, 3.863, 7.02]), rough(&[0.0, 1.0, 2.0]));
    assert!(
        cluster > major,
        "a cluster {cluster:.2}, a chord {major:.2}"
    );
}

fn harmony(m: &utterance_hearing::compare::Moment) -> f32 {
    m.harmony.expect("something with a pitch")
}

#[test]
fn notes_go_together_in_the_order_people_say() {
    // Rated 3.9, 3.5, 2.4, 1.3 and 1.1 by them (Bowling, Purves and Gill 2018).
    let points = [
        &[0.0, 12.0][..],
        &[0.0, 7.0],
        &[0.0, 3.0, 6.0],
        &[0.0, 1.0],
        &[0.0, 1.0, 2.0],
    ]
    .map(|semitones| typical(&at(&notes(semitones), 65.0), harmony));
    assert!(
        points.windows(2).all(|p| p[0] > p[1] + 0.2),
        "an octave, a fifth, a diminished chord, a semitone, a cluster: {points:.2?}"
    );
    near("an octave", points[0], 3.9, 0.5);
    near("a cluster", points[4], 1.1, 0.5);
}

#[test]
fn neither_level_nor_breath_changes_how_notes_go_together() {
    let major = notes(&[0.0, 4.0, 7.0]);
    let usual = typical(&at(&major, 65.0), harmony);
    near(
        "15 dB softer",
        typical(&at(&major, 50.0), harmony),
        usual,
        0.1,
    );
    let (tones, hiss) = (at(&major, 65.0), at(&noise(5, 2.0), 55.0));
    let both = common::mix(&[tones.channels[0].clone(), hiss.channels[0].clone()]);
    near(
        "breath over it",
        typical(&mono(both, common::RATE), harmony),
        usual,
        0.1,
    );
}

#[test]
fn noise_has_no_harmony() {
    let heard = listen(&at(&noise(3, 2.0), 60.0));
    assert!(heard.moments.iter().all(|m| m.harmony.is_none()));
}

#[test]
fn a_chord_fills_more_of_the_ear_than_a_tone() {
    let width = |x: &[f32]| typical(&at(x, 65.0), |m| m.fullness);
    let (one, five) = (
        width(&tone(200.0, 2.0)),
        width(&chord(&[120.0, 150.0, 180.0, 240.0, 300.0], 2.0)),
    );
    assert!(
        five > 2.0 * one,
        "a tone fills {one:.1} Bark and a chord {five:.1}"
    );
}

#[test]
fn breath_reads_the_noise_that_was_mixed_in() {
    let notes = chord(&[120.0, 150.0, 180.0, 240.0, 300.0], 2.0);
    for db in [-20.0f32, -10.0, 0.0] {
        let (tones, hiss) = (at(&notes, 65.0), at(&noise(5, 2.0), 65.0 + db));
        let both = mono(
            common::mix(&[tones.channels[0].clone(), hiss.channels[0].clone()]),
            common::RATE,
        );
        // The ear passes a white noise and these notes a little differently.
        near(
            &format!("noise {db} dB under the notes"),
            typical(&both, |m| m.breath),
            db,
            4.0,
        );
    }
    near(
        "no noise",
        typical(&at(&notes, 65.0), |m| m.breath),
        -30.0,
        0.5,
    );
}
