//! How voices are placed and moved, whatever the harmony.

mod common;

use common::direct;
use utterance_mapping::params::Params;
use utterance_mapping::voicing::{Held, aims, glide, lay};

/// A minor triad and its neighbours on a just lattice, in cents.
const TRIAD: [f32; 3] = [0.0, 702.0, 316.0];
const NEXT: [f32; 3] = [702.0, 316.0, 1018.0];

#[test]
fn voices_reach_as_far_as_asked_and_crowd_toward_the_top() {
    let aims = aims(5, 2.0);
    assert_eq!((aims[0], aims[4]), (0.0, 2400.0));
    let gaps: Vec<f32> = aims.windows(2).map(|w| w[1] - w[0]).collect();
    assert!(gaps.windows(2).all(|w| w[1] < w[0]), "{gaps:?}");
}

#[test]
fn a_single_voice_is_the_lowest() {
    assert_eq!(aims(1, 4.0), [0.0]);
    assert_eq!(lay(&aims(1, 4.0), &TRIAD), [0.0]);
}

#[test]
fn every_note_of_the_chord_is_sung() {
    for voices in 3..=12 {
        for spread in [0.5, 1.0, 2.0, 4.0] {
            for chord in [TRIAD, NEXT] {
                let laid = lay(&aims(voices, spread), &chord);
                for class in chord {
                    let sung = laid
                        .iter()
                        .any(|c| (c.rem_euclid(1200.0) - class).abs() < 0.1);
                    assert!(sung, "{class} is missing from {laid:?}");
                }
            }
        }
    }
}

#[test]
fn no_two_voices_come_near_enough_to_beat() {
    // Even in a chord with a pair of notes 40 cents apart.
    for voices in 2..=12 {
        for spread in [0.5, 1.0, 2.0, 4.0] {
            for chord in [&TRIAD[..], &[0.0, 40.0, 700.0, 740.0]] {
                let laid = lay(&aims(voices, spread), chord);
                assert!(
                    laid.windows(2).all(|w| w[1] >= w[0] + 49.99),
                    "{voices} voices over {spread}: {laid:?}"
                );
            }
        }
    }
}

#[test]
fn a_chord_change_moves_the_voices_that_must_and_by_little() {
    // One note of three changes. The two that do not should stay put.
    let aims = aims(5, 2.0);
    let (was, is) = (lay(&aims, &TRIAD), lay(&aims, &NEXT));
    let moves: Vec<f32> = was.iter().zip(&is).map(|(a, b)| (a - b).abs()).collect();
    assert!(moves.iter().filter(|m| **m > 1.0).count() <= 2, "{moves:?}");
    assert!(moves.iter().all(|m| *m < 500.0), "{moves:?}");
}

#[test]
fn the_same_chord_is_always_voiced_the_same_way() {
    // From the chord alone, never from the one before: a singer can only learn an
    // instrument that answers the same way twice.
    let aims = aims(6, 2.5);
    assert_eq!(lay(&aims, &TRIAD), lay(&aims, &[702.0, 0.0, 316.0]));
}

#[test]
fn a_note_is_kept_until_the_aim_has_clearly_left_it() {
    let mut held = Held::at(3.0);
    // Halfway is the boundary; patience asks for more.
    assert_eq!(held.step(3.6, 0.5, 1), 3);
    assert_eq!(held.step(3.6, 0.0, 1), 4);
    // At full patience, only a whole note away.
    let mut held = Held::at(3.0);
    assert_eq!(held.step(3.95, 1.0, 1), 3);
    assert_eq!(held.step(4.05, 1.0, 1), 4);
}

#[test]
fn an_aim_that_comes_straight_back_changes_nothing() {
    let mut held = Held::at(3.0);
    for _ in 0..10 {
        for _ in 0..4 {
            assert_eq!(held.step(5.0, 0.0, 5), 3);
        }
        assert_eq!(held.step(3.0, 0.0, 5), 3);
    }
    let moved: Vec<usize> = (0..6).map(|_| held.step(5.0, 0.0, 5)).collect();
    assert_eq!(moved, [3, 3, 3, 3, 5, 5]);
}

#[test]
fn a_voice_slides_to_its_next_note_and_arrives() {
    let mut line = vec![0.0f32; 200];
    line[100..].fill(500.0);
    let slid = glide(&line, 0.01, &direct());
    assert_eq!((slid[80], slid[120]), (0.0, 500.0));
    assert!(slid.windows(2).all(|w| w[1] >= w[0] - 1e-3));
    let steepest = slid.windows(2).map(|w| w[1] - w[0]).fold(0.0, f32::max);
    assert!(steepest < 200.0, "a jump of {steepest:.0} cents in 10 ms");

    // Smoother takes longer.
    let slower = glide(
        &line,
        0.01,
        &Params {
            smooth: 1.0,
            ..direct()
        },
    );
    assert!(slower[90] > 1.0 && slid[90] < 1.0);
}
