//! The knobs, checked for changing what they name and nothing else.

use utterance_mapping::dissonance::Component;
use utterance_mapping::params::{KNOBS, KnobName, KnobQuery, Params, bind_cents, bind_scale};
use utterance_mapping::tuning::{self, Degree};

/// The scale of a bright harmonic spectrum.
fn scale(count: usize) -> Vec<Degree> {
    let spectrum: Vec<Component> = (1..=12)
        .map(|k| Component {
            hz: 200.0 * k as f32,
            amplitude: 0.9f32.powi(k),
        })
        .collect();
    tuning::from_spectrum(&spectrum)
        .expect("a scale")
        .scale(count)
}

#[test]
fn bound_to_the_voice_the_scale_is_the_voices() {
    assert_eq!(bind_scale(&scale(7), 1.0), scale(7));
}

#[test]
fn bound_to_the_piano_every_note_is_on_it_and_none_twice() {
    // Degrees that land on one note would double a voice.
    for count in [5, 12] {
        let piano = bind_scale(&scale(count), 0.0);
        assert!(piano.iter().all(|d| d.cents % 100.0 == 0.0));
        assert!(piano.windows(2).all(|w| w[1].cents >= w[0].cents + 100.0));
    }
    assert!(bind_scale(&scale(12), 0.0).len() < 12);
}

#[test]
fn between_the_two_a_note_is_between_them_in_cents() {
    assert!((bind_cents(386.0, 0.5) - 393.0).abs() < 0.01);
    assert!((bind_cents(702.0, 0.25) - 700.5).abs() < 0.01);
    for degree in bind_scale(&scale(7), 0.5) {
        let ratio = tuning::cents_to_ratio(degree.cents);
        assert!((degree.ratio - ratio).abs() < 1e-6);
    }
}

#[test]
fn every_knob_can_be_offered_as_it_stands() {
    for knob in KNOBS {
        assert!(
            knob.min <= knob.default && knob.default <= knob.max,
            "{}",
            knob.name
        );
        assert!(
            knob.step > 0.0 && knob.step <= knob.max - knob.min,
            "{}",
            knob.name
        );
        assert!(
            !knob.label.is_empty() && !knob.about.is_empty(),
            "{}",
            knob.name
        );
        assert!(knob.ends.iter().all(|end| !end.is_empty()), "{}", knob.name);
        assert!(!knob.mappings.is_empty(), "{} reaches nothing", knob.name);
        // A slider lands on its default and on both its ends.
        for (from, to) in [(knob.min, knob.default), (knob.min, knob.max)] {
            let steps = (to - from) / knob.step;
            assert!((steps - steps.round()).abs() < 1e-3, "{}", knob.name);
        }
    }
}

#[test]
fn every_knob_moves_its_own_field_and_no_other() {
    let start = Params::default();
    for knob in KNOBS {
        // The end furthest from where it starts, since some start at one.
        let far = if knob.max - knob.default >= knob.default - knob.min {
            knob.max
        } else {
            knob.min
        };
        let moved = start.with(knob.name, far);
        for other in KNOBS {
            let expected = if other.name == knob.name {
                far
            } else {
                other.default
            };
            assert_eq!(
                moved.get(other.name),
                expected,
                "{} after {}",
                other.name,
                knob.name
            );
        }
    }
}

#[test]
fn past_the_end_of_a_range_is_its_end() {
    // Out of range is someone exploring: answered with the nearest sound.
    assert_eq!(Params::default().sane(), Params::default());
    for knob in KNOBS {
        for (asked, got) in [(knob.max + 1000.0, knob.max), (knob.min - 1000.0, knob.min)] {
            assert_eq!(Params::default().with(knob.name, asked).get(knob.name), got);
        }
    }
    let wild = Params {
        voices: 900,
        reach: 50.0,
        tone: -7.0,
        ..Params::default()
    }
    .sane();
    assert_eq!((wild.voices, wild.reach, wild.tone), (12, 3.0, -1.0));
}

#[test]
fn a_count_rounds_to_the_nearest() {
    // A slider stopped just under 5 means 5 voices, not 4.
    for (asked, got) in [(4.7, 5), (4.4, 4), (5.0, 5)] {
        assert_eq!(Params::default().with(KnobName::VOICES, asked).voices, got);
        assert_eq!(Params::default().with(KnobName::NOTES, asked).notes, got);
    }
}

#[test]
fn a_knob_has_one_spelling_everywhere() {
    // So a query parameter, a field and a wire value are the same word.
    for knob in KNOBS {
        assert_eq!(KnobName::from_name(knob.name.name()), Some(knob.name));
    }
    assert_eq!(KnobName::from_name("bnid"), None);
}

#[test]
fn an_empty_query_is_the_defaults() {
    assert_eq!(KnobQuery::default().params(), Params::default());
}

#[test]
fn a_mood_moves_knobs_to_places_they_can_be() {
    use utterance_mapping::moods::{MOODS, ROLES};
    for mood in MOODS.iter().chain(ROLES) {
        for (name, to) in mood.knobs {
            let knob = KNOBS.iter().find(|k| k.name == *name).expect("a knob");
            assert_eq!(knob.clamped(*to), *to, "{} {name}", mood.name);
            // One that does nothing there is a claim about the sound that is false.
            assert!(
                mood.mappings.iter().any(|m| knob.reaches(*m)),
                "{} moves {name} and does not play it",
                mood.name
            );
            let steps = (to - knob.min) / knob.step;
            assert!((steps - steps.round()).abs() < 1e-3, "{} {name}", mood.name);
        }
    }
    assert_eq!(
        MOODS[0].settings().split('&').next(),
        Some("mapping=tonnetz")
    );
}
