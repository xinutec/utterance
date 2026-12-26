//! Whether a change is called by its name, and nothing else is.

mod common;

use common::{at, cents, chord, mix, mono, noise, pulsing, scaled, tone};
use utterance_hearing::audio::Audio;
use utterance_hearing::compare::{Change, Difference, compare, listen};
use utterance_hearing::quality::Quality;

const CHORD: [f32; 5] = [120.0, 150.0, 180.0, 240.0, 300.0];

fn between(a: &Audio, b: &Audio) -> Difference {
    compare(&listen(a), &listen(b))
}

fn of(d: &Difference, quality: Quality) -> Change {
    *d.changes
        .iter()
        .find(|c| c.quality == quality)
        .expect("every quality is reported")
}

fn plain() -> Audio {
    at(&chord(&CHORD, 3.0), 65.0)
}

#[test]
fn louder_is_only_louder() {
    let d = between(&plain(), &at(&chord(&CHORD, 3.0), 71.0));
    assert!(
        (of(&d, Quality::Loudness).steps - 6.0).abs() < 1.0,
        "{:?}",
        of(&d, Quality::Loudness)
    );
    for other in [
        Quality::Roughness,
        Quality::Breath,
        Quality::Pitch,
        Quality::Tuning,
        Quality::Notes,
    ] {
        assert!(
            !of(&d, other).heard(),
            "6 dB louder was also called {other:?}: {:?}",
            of(&d, other)
        );
    }
}

#[test]
fn noise_under_the_notes_is_breath() {
    let hiss = at(&noise(5, 3.0), 50.0);
    let breathy = mono(
        mix(&[plain().channels[0].clone(), hiss.channels[0].clone()]),
        hiss.rate,
    );
    let d = between(&plain(), &breathy);
    assert!(of(&d, Quality::Breath).steps > 2.0);
    assert!(d.sentence().contains("breathier"), "{}", d.sentence());
}

#[test]
fn what_comes_and_goes_is_not_what_changed() {
    // Brighter throughout, and breathy for half a second out of ten.
    let made = |falling: f32| {
        let tones: Vec<_> = (1..=10)
            .map(|k| scaled(&tone(150.0 * k as f32, 10.0), (k as f32).powf(-falling)))
            .collect();
        at(&mix(&tones), 65.0)
    };
    let mut bright = made(1.0);
    for (x, n) in bright.channels[0].iter_mut().zip(noise(1, 0.5)) {
        *x += 0.02 * n;
    }
    let d = between(&made(2.0), &bright);
    assert!(of(&d, Quality::Breath).heard(), "{d:?}");
    let words = d.words();
    assert!(words.contains(&"brighter"), "{words:?}");
    assert!(!words.contains(&"breathier"), "{words:?}");
}

#[test]
fn a_whole_chord_moved_is_pitch_and_one_note_moved_is_notes() {
    let up = between(
        &plain(),
        &at(&chord(&CHORD.map(|hz| cents(hz, 200.0)), 3.0), 65.0),
    );
    assert!(
        (of(&up, Quality::Pitch).amount - 200.0).abs() < 5.0,
        "{:?}",
        of(&up, Quality::Pitch)
    );
    assert!(
        !of(&up, Quality::Notes).heard(),
        "{:?}",
        of(&up, Quality::Notes)
    );

    let one = between(
        &plain(),
        &at(&chord(&[120.0, 160.0, 180.0, 240.0, 300.0], 3.0), 65.0),
    );
    assert!(!of(&one, Quality::Pitch).heard());
    assert!(of(&one, Quality::Notes).heard());
}

#[test]
fn a_note_next_to_another_is_discordant() {
    let d = between(
        &plain(),
        &at(
            &chord(&[120.0, 150.0, 180.0, 240.0, 255.0, 300.0], 3.0),
            65.0,
        ),
    );
    assert!(d.sentence().contains("more discordant"), "{}", d.sentence());
}

#[test]
fn a_brighter_chord_still_has_the_same_notes() {
    // Harmonics that were too weak to be heard are not notes that have arrived.
    let made = |falling: f32| {
        let harmonics = CHORD
            .iter()
            .flat_map(|hz| (1..=10).map(move |k| (hz * k as f32, (k as f32).powf(-falling))));
        let tones: Vec<_> = harmonics
            .map(|(hz, amplitude)| scaled(&tone(hz, 3.0), amplitude))
            .collect();
        at(&mix(&tones), 65.0)
    };
    let d = between(&made(5.0), &made(0.5));
    assert!(of(&d, Quality::Brightness).steps > 1.0);
    let notes = of(&d, Quality::Notes);
    assert!(!notes.heard(), "{notes:?}");
}

#[test]
fn the_same_notes_tempered_are_a_tuning() {
    // The two thirds 14 cents flat, as equal temperament has them.
    let tempered = [
        120.0,
        cents(150.0, -14.0),
        180.0,
        240.0,
        cents(300.0, -14.0),
    ];
    let d = between(&plain(), &at(&chord(&tempered, 3.0), 65.0));
    let tuning = of(&d, Quality::Tuning).amount;
    assert!((3.0..14.0).contains(&tuning), "read as {tuning} cents");
    // ...and what a listener has from it is the beating.
    assert!(of(&d, Quality::Wobble).steps > 0.0);
    assert!(
        !of(&d, Quality::Breath).heard(),
        "beating was called breath: {:?}",
        of(&d, Quality::Breath)
    );
}

#[test]
fn beating_is_rough_when_fast_and_wavering_when_slow() {
    let still = at(&tone(1000.0, 4.0), 60.0);
    let fast = between(&still, &at(&pulsing(1000.0, 70.0, 4.0), 60.0));
    assert!(fast.sentence().contains("rougher"), "{}", fast.sentence());
    let slow = between(&still, &at(&pulsing(1000.0, 4.0, 4.0), 60.0));
    assert!(
        slow.sentence().contains("more wavering"),
        "{}",
        slow.sentence()
    );
}

#[test]
fn a_difference_is_the_same_size_from_either_side() {
    let (a, b) = (plain(), at(&chord(&[100.0, 150.0, 225.0], 3.0), 68.0));
    let (there, back) = (between(&a, &b), between(&b, &a));
    assert_eq!(there.verdict, back.verdict);
    for q in [Quality::Loudness, Quality::Brightness, Quality::Fullness] {
        assert!(
            (of(&there, q).amount + of(&back, q).amount).abs() < 1e-3,
            "{q:?}"
        );
    }
}

#[test]
fn sounds_too_short_or_empty_are_answered_not_panicked_on() {
    for seconds in [0.0, 0.001, 0.1, 0.4] {
        let x = mono(tone(440.0, seconds), 44_100);
        let d = between(&x, &x);
        assert_eq!(d.sentence(), "Sounds the same.", "{seconds} s");
    }
}
