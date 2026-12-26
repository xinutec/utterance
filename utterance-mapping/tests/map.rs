//! The map: that a place has the sound that belongs there, by the numbers. Whether the
//! numbers are right is for `tests/map.rs` of the whole, which listens.

use utterance_mapping::map::{Landmark, Place, place, sound};
use utterance_mapping::mapping::Mapping::{self, Field, Notes, Tonnetz};
use utterance_mapping::moods::MOODS;
use utterance_mapping::params::{KNOBS, KnobName, Params};

/// Every way of playing that has a map.
const PLAYED: [&[Mapping]; 4] = [&[Field], &[Tonnetz], &[Notes], &[Tonnetz, Notes]];

fn landmarks() -> Vec<Landmark> {
    let moods = MOODS.iter();
    moods
        .map(|mood| Landmark {
            mappings: mood.mappings.to_vec(),
            params: mood.params(),
        })
        .collect()
}

/// These knobs, and the rest where they start.
fn params(knobs: &[(KnobName, f64)]) -> Params {
    knobs
        .iter()
        .fold(Params::default(), |p, (knob, to)| p.with(*knob, *to as f32))
}

fn apart(a: Place, b: Place) -> f64 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}

/// Places all over the map, to its very corners.
fn everywhere() -> impl Iterator<Item = Place> {
    let along = || (0..=10).map(|i| f64::from(i) / 10.0);
    along().flat_map(move |x| along().map(move |y| [x, y]))
}

#[test]
fn every_mood_is_on_the_map_and_sounds_like_itself_there() {
    let marks = landmarks();
    for (mood, mark) in MOODS.iter().zip(&marks) {
        let at = place(&mark.mappings, &mark.params);
        assert!(
            at.iter().all(|x| (0.05..=0.95).contains(x)),
            "{} at {at:?}",
            mood.name
        );
        for (knob, value) in sound(at, &mark.mappings, &marks) {
            let own = f64::from(mark.params.get(knob));
            assert!(
                (value - own).abs() < 1e-4,
                "{} has {knob} at {value}, not {own}",
                mood.name
            );
        }
    }
}

#[test]
fn moods_are_far_enough_apart_to_be_told_apart_and_near_every_corner() {
    let marks = landmarks();
    let at: Vec<Place> = marks
        .iter()
        .map(|m| place(&m.mappings, &m.params))
        .collect();
    for (i, a) in at.iter().enumerate() {
        for (j, b) in at.iter().enumerate().skip(i + 1) {
            assert!(
                apart(*a, *b) > 0.07,
                "{} is on {}",
                MOODS[i].name,
                MOODS[j].name
            );
        }
    }
    for corner in [[0.0, 0.0], [0.0, 1.0], [1.0, 0.0], [1.0, 1.0]] {
        let near = at
            .iter()
            .map(|a| apart(*a, corner))
            .fold(f64::INFINITY, f64::min);
        assert!(near < 0.4, "nothing nearer to {corner:?} than {near:.2}");
    }
}

#[test]
fn a_place_has_the_sound_that_lies_there() {
    let marks = landmarks();
    for mappings in PLAYED {
        for at in everywhere() {
            let there = place(mappings, &params(&sound(at, mappings, &marks)));
            // As near as the steps of the sliders let it come.
            assert!(
                apart(there, at) < 0.055,
                "{mappings:?} at {at:?} is at {there:?}"
            );
        }
    }
}

#[test]
fn nothing_jumps_under_a_finger() {
    let marks = landmarks();
    let named = |name: KnobName| KNOBS.iter().find(|k| k.name == name).expect("a knob");
    for mappings in PLAYED {
        for [x, y] in everywhere() {
            for next in [[(x + 0.01).min(1.0), y], [x, (y + 0.01).min(1.0)]] {
                let (here, there) = (
                    sound([x, y], mappings, &marks),
                    sound(next, mappings, &marks),
                );
                for ((knob, a), (_, b)) in here.iter().zip(&there) {
                    let k = named(*knob);
                    // A step, or an eighth of the way for a knob with small ones.
                    let most = f64::from(k.step).max(f64::from(k.max - k.min) / 8.0) + 1e-3;
                    assert!(
                        (a - b).abs() <= most,
                        "{knob} from {a} to {b} at {x:.2}, {y:.2}"
                    );
                }
            }
        }
    }
}

#[test]
fn bells_sound_like_bells_round_about_and_textures_like_textures() {
    let marks = landmarks();
    for mappings in PLAYED {
        let bells = mappings == [Notes];
        let alike: Vec<Landmark> = marks
            .iter()
            .filter(|m| (m.mappings == [Notes]) == bells)
            .cloned()
            .collect();
        for at in everywhere() {
            assert_eq!(
                sound(at, mappings, &marks),
                sound(at, mappings, &alike),
                "{mappings:?} at {at:?}"
            );
        }
    }
}

#[test]
fn what_somebody_made_themselves_is_a_place_to_come_back_to() {
    // Where no mood is anywhere near.
    let own = Landmark {
        mappings: vec![Tonnetz],
        params: Params {
            voices: 11,
            spread: 0.75,
            tone: -0.5,
            ..Params::default()
        },
    };
    let at = place(&own.mappings, &own.params);
    let marks: Vec<Landmark> = landmarks().into_iter().chain([own.clone()]).collect();
    for (knob, value) in sound(at, &own.mappings, &marks) {
        assert!(
            (value - f64::from(own.params.get(knob))).abs() < 1e-4,
            "{knob}"
        );
    }
    // And a little way off it is still felt.
    let near = params(&sound([at[0] - 0.03, at[1]], &own.mappings, &marks));
    assert!(near.voices > 8, "{} voices next to it", near.voices);
}

#[test]
fn the_map_leaves_alone_what_is_no_part_of_how_it_sounds() {
    for mappings in PLAYED {
        for (knob, _) in sound([0.5, 0.5], mappings, &landmarks()) {
            assert!(![KnobName::BIND, KnobName::HEIGHT].contains(&knob));
            let knob = KNOBS.iter().find(|k| k.name == knob).expect("a knob");
            assert!(
                mappings.iter().any(|m| knob.reaches(*m)),
                "{} does nothing",
                knob.label
            );
        }
    }
}
