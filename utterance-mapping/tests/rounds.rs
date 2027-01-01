//! When the parts of a piece come round.

use utterance_mapping::rounds::{Clock, Length, Returns, Round, rounds};

/// Four rounds of ten seconds, and a part this long over them.
fn over(own_s: f32, at: f32, returns: Returns) -> Vec<(f32, f32)> {
    let all = rounds(&Clock::even(10.0, 4), at, returns, |_| own_s);
    let tenths = |s: f32| (s * 10.0).round() / 10.0;
    all.iter()
        .map(|Round { start_s, lasts_s }| (tenths(*start_s), tenths(*lasts_s)))
        .collect()
}

#[test]
fn the_first_part_comes_round_without_a_gap() {
    let first = over(10.0, 0.0, Returns::Together);
    assert_eq!(
        first,
        [(0.0, 10.0), (10.0, 10.0), (20.0, 10.0), (30.0, 10.0)]
    );
}

#[test]
fn a_part_that_returns_together_waits_for_the_first() {
    // Shorter than a round: once in each. Longer: once in as many as it needs.
    assert_eq!(
        over(6.0, 0.0, Returns::Together),
        [(0.0, 6.0), (10.0, 6.0), (20.0, 6.0), (30.0, 6.0)]
    );
    assert_eq!(
        over(13.0, 0.0, Returns::Together),
        [(0.0, 13.0), (20.0, 13.0)]
    );
}

#[test]
fn a_hand_that_stops_a_little_late_has_not_sung_two_rounds() {
    assert_eq!(over(10.4, 0.0, Returns::Together).len(), 4);
    assert_eq!(over(10.7, 0.0, Returns::Together).len(), 2);
    // However late: the round is over when the voice is, and what comes after it is cut off.
    let sung = |voice_s: f32| {
        let length = |_| Length {
            own_s: 14.0,
            voice_s,
        };
        rounds(&Clock::even(10.0, 4), 0.0, Returns::Together, length)
    };
    assert_eq!(sung(9.8).len(), 4);
    assert!(sung(9.8).iter().all(|round| round.lasts_s <= 10.0));
    // But no more of the voice than that.
    assert_eq!(sung(10.7).len(), 2);
    assert!(sung(10.7).iter().all(|round| round.lasts_s >= 14.0));
}

#[test]
fn a_short_round_forgives_less() {
    let over = |own_s: f32| rounds(&Clock::even(2.0, 4), 0.0, Returns::Together, |_| own_s);
    assert_eq!(over(2.08).len(), 4);
    assert_eq!(over(2.3).len(), 2);
}

#[test]
fn a_part_that_returns_freely_meets_the_first_elsewhere_each_time() {
    let free = over(7.0, 0.0, Returns::Freely);
    let starts: Vec<f32> = free.iter().map(|(start, _)| start % 10.0).collect();
    assert_eq!(starts, [0.0, 7.0, 4.0, 1.0, 8.0, 5.0]);
}

#[test]
fn a_part_joins_where_it_was_sung_and_sounds_on_over_the_beginning() {
    // From eight seconds in, six long: it ends four into the next round.
    let sung = over(6.0, 0.8, Returns::Together);
    assert_eq!(sung, [(8.0, 6.0), (18.0, 6.0), (28.0, 6.0), (38.0, 6.0)]);
    // As much later as it joins may what returns freely go on, and no more, or it would
    // sound over itself.
    let free = over(7.0, 0.8, Returns::Freely);
    assert_eq!(free.last(), Some(&(36.0, 7.0)));
    assert_eq!(over(9.0, 0.3, Returns::Freely).last(), Some(&(39.0, 4.0)));
}

#[test]
fn a_part_can_join_in_a_later_round() {
    assert_eq!(
        over(10.0, 2.0, Returns::Together),
        [(20.0, 10.0), (30.0, 10.0)]
    );
}

#[test]
fn nothing_is_too_short_to_come_round() {
    for returns in [Returns::Together, Returns::Freely] {
        assert!(rounds(&Clock::even(0.0, 0), -1.0, returns, |_| 0.0).len() < 100);
    }
}
