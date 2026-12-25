//! Which differences a listener notices. The inaudible ones matter as much: each
//! changes every sample, and a tool that called any of them a difference could
//! not be believed about the rest.

mod common;

use common::{at, cents, chord, mix, mono, noise, note, pulsing, samples, scaled, tone};
use utterance_hearing::audio::Audio;
use utterance_hearing::compare::{Verdict, compare, listen};

fn verdict(a: &Audio, b: &Audio) -> (Verdict, f32) {
    let d = compare(&listen(a), &listen(b));
    (d.verdict, d.noticed)
}

#[track_caller]
fn same(why: &str, a: &Audio, b: &Audio) {
    let (v, noticed) = verdict(a, b);
    assert_eq!(
        v,
        Verdict::Same,
        "{why}: {:.0}% would notice",
        noticed * 100.0
    );
}

#[track_caller]
fn heard(why: &str, a: &Audio, b: &Audio) {
    let (v, noticed) = verdict(a, b);
    assert_ne!(
        v,
        Verdict::Same,
        "{why}: only {:.0}% would notice",
        noticed * 100.0
    );
}

/// The same sound, `db` louder.
fn gained(sound: &Audio, db: f32) -> Audio {
    let gain = 10f32.powf(db / 20.0);
    Audio {
        rate: sound.rate,
        channels: sound.channels.iter().map(|c| scaled(c, gain)).collect(),
    }
}

#[test]
fn what_changes_every_sample_but_not_the_sound() {
    let x = at(&note(220.0, 2.0), 65.0);
    same("itself", &x, &x);
    same(
        "turned upside down",
        &x,
        &mono(scaled(&x.channels[0], -1.0), x.rate),
    );
    same(
        "one sample late",
        &x,
        &mono(x.channels[0][1..].to_vec(), x.rate),
    );
    // The ear hardly hears how partials are lined up in time.
    let shifted: Vec<Vec<f32>> = (1..=10)
        .map(|k| {
            let late = 37 * k;
            let partial = tone(220.0 * k as f32, 2.1);
            scaled(&partial[late..late + samples(2.0)], 1.0 / k as f32)
        })
        .collect();
    same(
        "every partial at another phase",
        &x,
        &at(&mix(&shifted), 65.0),
    );
}

#[test]
fn two_takes_of_one_noise_are_the_same_noise() {
    let hiss = |seed| at(&noise(seed, 3.0), 60.0);
    same("white noise again", &hiss(11), &hiss(99));
    let under = |seed| {
        let (x, n) = (at(&note(220.0, 3.0), 65.0), at(&noise(seed, 3.0), 45.0));
        mono(mix(&[x.channels[0].clone(), n.channels[0].clone()]), x.rate)
    };
    same("a note over noise again", &under(5), &under(6));
    // ...while a noise that really is louder is.
    heard("the noise 3 dB up", &hiss(11), &gained(&hiss(99), 3.0));
}

#[test]
fn a_change_below_the_smallest_step_is_not_noticed() {
    let x = at(&note(220.0, 2.0), 65.0);
    same("a tenth of a decibel", &x, &gained(&x, 0.1));
    heard("one decibel", &x, &gained(&x, 1.0));
    // Nor is one the ear follows in time: a tone that swells and one that does not.
    heard(
        "a swell",
        &at(&tone(440.0, 2.0), 60.0),
        &at(&pulsing(440.0, 4.0, 2.0), 60.0),
    );
    let pure = at(&tone(1000.0, 2.0), 65.0);
    same(
        "two cents",
        &pure,
        &at(&tone(cents(1000.0, 2.0), 2.0), 65.0),
    );
    heard(
        "ten cents",
        &pure,
        &at(&tone(cents(1000.0, 10.0), 2.0), 65.0),
    );
}

#[test]
fn a_loud_sound_hides_a_quiet_one_beside_it() {
    let loud = at(&tone(1000.0, 2.0), 75.0);
    let with = |hz, db| {
        let quiet = at(&tone(hz, 2.0), db);
        mono(
            mix(&[loud.channels[0].clone(), quiet.channels[0].clone()]),
            loud.rate,
        )
    };
    same(
        "30 dB is masked a tenth of an octave up",
        &loud,
        &with(1070.0, 30.0),
    );
    heard(
        "30 dB is plain where nothing covers it",
        &loud,
        &with(3000.0, 30.0),
    );
}

#[test]
fn one_click_in_a_held_chord_is_noticed_and_placed() {
    let held = at(&chord(&[120.0, 180.0, 300.0], 4.0), 65.0);
    let mut clicked = held.clone();
    let at_sample = samples(2.5);
    for (i, s) in clicked.channels[0][at_sample..at_sample + 60]
        .iter_mut()
        .enumerate()
    {
        *s += 0.2 * (1.0 - i as f32 / 60.0);
    }
    let d = compare(&listen(&held), &listen(&clicked));
    assert_ne!(d.verdict, Verdict::Same);
    let loudest = (0..d.over_time.len())
        .max_by(|a, b| d.over_time[*a].total_cmp(&d.over_time[*b]))
        .unwrap();
    assert_eq!(
        loudest, 5,
        "the click is at 2.5 s, in the sixth half second: {:?}",
        d.over_time
    );
}
