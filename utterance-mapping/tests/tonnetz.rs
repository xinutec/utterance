//! The lattice mapping: chords that hold while the mouth does, and move by a step
//! when it moves — the argument for it, since a tuning is only heard in a chord
//! that rings.

mod common;

use common::*;
use utterance_analysis::voiceprint::Voiceprint;
use utterance_mapping::field::VOICES;
use utterance_mapping::mapping::Mapping;
use utterance_mapping::params::Params;
use utterance_mapping::score::Field;
use utterance_mapping::tonnetz::harmonic_path;

fn compose(vp: &Voiceprint, params: Params) -> Field {
    Mapping::Tonnetz
        .score(vp, &voice(), params)
        .field
        .expect("a field")
}

/// Every chord of a piece in turn, once it has settled, in cents above the tonic.
fn chords(field: &Field) -> Vec<Vec<i32>> {
    let mut all: Vec<Vec<i32>> = Vec::new();
    let at = |i: usize| -> Vec<i32> {
        field
            .voices
            .iter()
            .map(|v| cents(v[i], 120.0).round() as i32)
            .collect()
    };
    for i in 1..field.frames() {
        if at(i) == at(i - 1) && all.last() != Some(&at(i)) {
            all.push(at(i));
        }
    }
    all
}

#[test]
fn a_held_vowel_is_a_held_chord() {
    let field = compose(&take(5 * SECOND), direct());
    assert_eq!(chords(&field).len(), 1);
}

#[test]
fn a_vowel_that_moves_moves_the_chord_a_step_at_a_time() {
    // Adjacent triangles share two notes of three. Nothing in the mapping enforces
    // it: it is what adjacency on the lattice is.
    let field = compose(
        &swept(20 * SECOND),
        Params {
            notes: 3,
            voices: 3,
            ..direct()
        },
    );
    let chords = chords(&field);
    assert!(chords.len() > 3, "{} chords in a whole sweep", chords.len());
    let classes =
        |chord: &[i32]| -> Vec<i32> { chord.iter().map(|c| c.rem_euclid(1200)).collect() };
    for pair in chords.windows(2) {
        let before = classes(&pair[0]);
        let kept = classes(&pair[1])
            .iter()
            .filter(|c| before.contains(c))
            .count();
        assert!(kept >= 1, "{:?} then {:?}", pair[0], pair[1]);
    }
}

#[test]
fn patience_makes_the_harmony_change_less_often() {
    let vp = swept(9 * SECOND);
    let changes = |hold: f32| chords(&compose(&vp, Params { hold, ..direct() })).len();
    assert!(changes(0.9) < changes(0.0));
}

#[test]
fn more_notes_make_a_richer_chord() {
    // A triad, then a seventh chord, then a ninth: the knob is alive all the way.
    let different = |notes: usize| {
        let field = compose(
            &take(SECOND),
            Params {
                notes,
                voices: 8,
                ..direct()
            },
        );
        let mut classes: Vec<i32> = chords(&field)[0]
            .iter()
            .map(|c| c.rem_euclid(1200))
            .collect();
        classes.sort_unstable();
        classes.dedup();
        classes.len()
    };
    assert_eq!([3, 7, 12].map(different), [3, 4, 5]);
}

#[test]
fn tuning_to_the_piano_moves_every_note_by_a_quarter_tone_at_most() {
    // And leaves the harmony where it was: two settings to compare must not be two
    // different pieces.
    let vp = swept(9 * SECOND);
    let own = compose(&vp, direct());
    let piano = compose(
        &vp,
        Params {
            bind: 0.0,
            ..direct()
        },
    );
    for (a, b) in chords(&own).iter().zip(chords(&piano)) {
        for (mine, theirs) in a.iter().zip(b) {
            assert_eq!(theirs % 100, 0, "{theirs} cents is not on the piano");
            // A chord may be voiced anew where a note crossed its neighbour.
            let apart = (mine - theirs).rem_euclid(1200);
            assert!(apart.min(1200 - apart) <= 50, "{mine} went to {theirs}");
        }
    }
}

#[test]
fn the_lips_tip_the_balance_and_not_the_harmony() {
    // Pitch here moves in lattice steps, so a stream reaching the harmony would be
    // silent for most of its travel and then jump.
    let at = |f3: f32| {
        let mut vp = take(2 * SECOND);
        vp.formants.f3.fill(Some(f3));
        compose(&vp, direct())
    };
    let (rounded, spread) = (at(2050.0), at(3150.0));
    assert!(spread.gains[VOICES - 1][100] > rounded.gains[VOICES - 1][100]);
    assert_eq!(rounded.voices, spread.voices);
}

#[test]
fn a_voice_with_one_interval_is_refused_with_a_reason() {
    let voice = plain_voice();
    let vp = take(SECOND);
    assert!(harmonic_path(&vp, &voice, Params::default()).is_none());
    assert!(
        Mapping::Tonnetz
            .score(&vp, &voice, Params::default())
            .field
            .is_none()
    );
    assert!(Mapping::Tonnetz.refusal(&voice).is_some());
    assert!(Mapping::Field.refusal(&voice).is_none());
}
