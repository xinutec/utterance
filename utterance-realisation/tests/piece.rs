//! Several parts at once, each coming round in its own time.

mod common;

use common::*;
use utterance_realisation::arrange::{Arrangement, arrange};
use utterance_realisation::perform::{perform, stretches};
use utterance_realisation::piece::{Loop, Piece, Round, balance};

/// A short bell at `hz`, at the start of a part this long.
fn bell(hz: f32, duration_s: f32) -> Arrangement {
    arrange(&notes(duration_s, vec![1.0], vec![note(0.0, 0.4, hz)]))
}

fn part(arrangements: Vec<Arrangement>, rounds: &[(f32, usize)]) -> Loop {
    let rounds = rounds.iter();
    Loop {
        arrangements,
        rounds: rounds
            .map(|&(start_s, plays)| Round { start_s, plays })
            .collect(),
    }
}

#[test]
fn a_part_sounds_every_time_it_comes_round_and_not_between() {
    let piece = Piece {
        duration_s: 9.0,
        parts: vec![(
            part(vec![bell(440.0, 3.0)], &[(0.0, 0), (3.0, 0), (6.0, 0)]),
            1.0,
        )],
    };
    let sound = perform(&piece, 9.0);
    for start in [0.0, 3.0, 6.0] {
        assert!(
            level(&sound, start, start + 0.1) > 0.05,
            "nothing at {start} s"
        );
        assert!(
            level(&sound, start + 1.0, start + 2.9) < 1e-4,
            "more after {start} s"
        );
    }
}

#[test]
fn a_part_can_play_something_else_each_time() {
    let low_then_high = part(
        vec![bell(300.0, 2.0), bell(500.0, 2.0)],
        &[(0.0, 0), (2.0, 1)],
    );
    let sound = perform(
        &Piece {
            duration_s: 4.0,
            parts: vec![(low_then_high, 1.0)],
        },
        4.0,
    );
    let heard = |from: f32| &sound.left[sample(from)..sample(from + 0.3)];
    for (from, plays, other) in [(0.0, 300.0, 500.0), (2.0, 500.0, 300.0)] {
        let [there, not] = [plays, other].map(|hz| amplitude_at(heard(from), hz));
        assert!(there > 20.0 * not, "{plays} Hz {there}, {other} Hz {not}");
    }
}

#[test]
fn parts_are_as_loud_against_each_other_as_asked_and_together_as_one() {
    for levels in [&[1.0][..], &[1.0, 1.0], &[1.0, 0.5, 0.25]] {
        let gains = balance(levels);
        let power: f32 = gains.iter().map(|g| g * g).sum();
        assert!((power - 1.0).abs() < 1e-5, "{levels:?} came to {power}");
        for (gain, level) in gains.iter().zip(levels) {
            assert!((gain / gains[0] - level / levels[0]).abs() < 1e-5);
        }
    }
    assert!(balance(&[0.0, 0.0]).iter().all(|gain| *gain == 0.0));
}

#[test]
fn a_part_the_piece_is_too_short_for_fades_out() {
    let voice = arrange(&sustained(held(10.0, &[220.0]), vec![1.0]));
    let whole = alone(&voice);
    let cut = voice.up_to(6.0);
    let sound = alone(&cut);
    assert_eq!(sound.left.len(), sample(6.0));
    let same = level(&sound, 1.0, 3.5) / level(&whole, 1.0, 3.5);
    assert!((same - 1.0).abs() < 0.01, "{same} of it before the end");
    assert!(level(&sound, 5.9, 6.0) < 0.1 * level(&sound, 1.0, 3.5));
}

#[test]
fn what_rings_when_a_round_ends_rings_on() {
    let late = arrange(&notes(1.0, vec![1.0], vec![note(0.9, 2.0, 440.0)]));
    let piece = Piece {
        duration_s: 1.0,
        parts: vec![(part(vec![late], &[(0.0, 0)]), 1.0)],
    };
    assert!((piece.ends_s() - 2.9).abs() < 0.01);
    let sound = perform(&piece, piece.ends_s());
    assert!(level(&sound, 1.1, 1.3) > 0.01);
}

#[test]
fn an_excerpt_is_what_is_heard_there() {
    let voice = arrange(&sustained(held(4.0, &[220.0, 331.0]), vec![1.0, 0.5]));
    let piece = Piece {
        duration_s: 12.0,
        parts: vec![
            (part(vec![voice], &[(0.0, 0), (4.0, 0), (8.0, 0)]), 0.8),
            (part(vec![bell(500.0, 5.0)], &[(1.0, 0), (6.0, 0)]), 0.6),
        ],
    };
    let whole = perform(&piece, 12.0);
    // Over the end of one round and the beginning of the next, of both parts.
    let from = 3.0;
    let there = perform(&piece.excerpt(from, 5.0), 5.0);
    assert_eq!(there.left.len(), sample(5.0));
    for tenth in 1..50 {
        let at = tenth as f32 / 10.0;
        let (got, want) = (
            level(&there, at, at + 0.1),
            level(&whole, from + at, from + at + 0.1),
        );
        assert!((got - want).abs() < 0.03, "{got} and not {want} at {at} s");
    }
}

#[test]
fn a_piece_of_several_parts_is_worked_out_a_stretch_at_a_time() {
    let bells = |hz: f32| {
        part(
            vec![bell(hz, 5.0)],
            &[(0.0, 0), (5.0, 0), (10.0, 0), (15.0, 0)],
        )
    };
    let piece = Piece {
        duration_s: 20.0,
        parts: vec![(bells(300.0), 0.7), (bells(450.0), 0.7)],
    };
    let lengths: Vec<usize> = stretches(&piece, 20.0).map(|s| s.left.len()).collect();
    assert!(lengths.len() > 2, "{lengths:?}");
    assert_eq!(lengths.iter().sum::<usize>(), sample(20.0));
}
