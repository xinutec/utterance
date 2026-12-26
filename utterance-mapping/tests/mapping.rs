//! The mappings as a set: what they promise about themselves, and what they sound
//! like together.

mod common;

use common::*;
use utterance_mapping::mapping::{self, CONTINUOUS, Mapping, Material, STRUCK};
use utterance_mapping::params::Params;
use utterance_mapping::score::centroid;

#[test]
fn name_round_trips_through_serde() {
    for mapping in Mapping::ALL {
        assert_eq!(Mapping::from_name(mapping.name()), Some(mapping));
    }
}

#[test]
fn an_unknown_name_is_not_a_mapping() {
    // Rendering the default instead is how someone ends up describing a mapping
    // they never heard.
    for name in ["feild", "", "Field"] {
        assert_eq!(Mapping::from_name(name), None, "{name:?}");
    }
}

#[test]
fn the_sets_agree_with_what_each_mapping_makes() {
    // Written out because a `const` cannot filter an array. One missing from its
    // set is a panel of sliders that do nothing.
    let making = |material| -> Vec<Mapping> {
        Mapping::ALL
            .into_iter()
            .filter(|m| m.makes() == material)
            .collect()
    };
    assert_eq!(CONTINUOUS, making(Material::Texture));
    assert_eq!(STRUCK, making(Material::Events));
}

#[test]
fn every_mapping_says_what_it_is() {
    for mapping in Mapping::ALL {
        assert!(!mapping.label().is_empty() && !mapping.about().is_empty());
    }
}

#[test]
fn two_ways_of_making_one_thing_are_rivals() {
    use Mapping::{Field, Notes, Tonnetz};
    assert_eq!(
        mapping::rivals(&[Notes, Field, Tonnetz]),
        Some((Field, Tonnetz))
    );
    assert_eq!(mapping::rivals(&[Field, Notes]), None);
    assert_eq!(mapping::rivals(&[Field, Field]), None);
}

#[test]
fn a_texture_and_struck_notes_sound_together_as_they_do_alone() {
    let mut vp = swept(3 * SECOND);
    onsets(&mut vp, &[20, 150]);
    hiss(&mut vp, 80..95, 6000.0, 0.8);
    let voice = voice();
    let params = Params::default();
    let both = mapping::score(&[Mapping::Tonnetz, Mapping::Notes], &vp, &voice, params);
    let chords = alone(Mapping::Tonnetz, &vp, &voice, params);
    let bells = alone(Mapping::Notes, &vp, &voice, params);
    assert_eq!(both.field, chords.field);
    assert_eq!(both.events, bells.events);
    // The consonants are the speaker's, once, and not each mapping's.
    assert_eq!(both.noise, chords.noise);
    assert_eq!(both.noise.len(), 1);
    assert!(chords.events.is_empty() && bells.field.is_none());
}

#[test]
fn a_slower_pace_is_the_same_piece_taking_longer() {
    let mut vp = swept(3 * SECOND);
    onsets(&mut vp, &[20, 150]);
    hiss(&mut vp, 80..95, 6000.0, 0.8);
    let at = |pace: f32| {
        mapping::score(
            &[Mapping::Field, Mapping::Notes],
            &vp,
            &voice(),
            Params {
                pace,
                ..Params::default()
            },
        )
    };
    let (usual, slow) = (at(1.0), at(0.5));
    assert_eq!(slow.duration_s, 2.0 * usual.duration_s);
    let (a, b) = (usual.field.expect("a field"), slow.field.expect("a field"));
    assert_eq!(a.voices, b.voices);
    assert_eq!(b.hop_s, 2.0 * a.hop_s);
    // What moves is when things happen: a bell rings and a consonant hisses as
    // long as it did.
    for (a, b) in usual.events.iter().zip(&slow.events) {
        assert_eq!((b.start_s, b.duration_s), (2.0 * a.start_s, a.duration_s));
    }
    for (a, b) in usual.noise.iter().zip(&slow.noise) {
        assert_eq!((b.start_s, b.duration_s), (2.0 * a.start_s, a.duration_s));
    }
}

#[test]
fn a_score_carries_the_speakers_own_sound() {
    // A tuning is only consonant for tones with its spectrum.
    let voice = voice();
    let score = alone(Mapping::Field, &take(SECOND), &voice, Params::default());
    assert_eq!(score.palette, voice.palette);
    assert_eq!(score.detune_cents, voice.detune_cents);
}

#[test]
fn a_voice_known_from_one_vowel_still_has_a_darker_and_a_brighter_tone() {
    let palette = plain_voice().palette;
    let brightness: Vec<f32> = palette.iter().map(|s| centroid(s)).collect();
    assert_eq!(palette.len(), 3);
    assert!(brightness.windows(2).all(|w| w[1] > w[0]), "{brightness:?}");
}

#[test]
fn the_same_take_gives_the_same_score() {
    let mut vp = swept(3 * SECOND);
    onsets(&mut vp, &[20, 150]);
    for mapping in Mapping::ALL {
        assert_eq!(
            alone(mapping, &vp, &voice(), Params::default()),
            alone(mapping, &vp, &voice(), Params::default())
        );
    }
}
