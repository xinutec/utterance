//! The flowing field: every stream reaches the output and moves the right thing.
//! That the result is musical, these cannot say.

mod common;

use common::*;
use utterance_analysis::voiceprint::Voiceprint;
use utterance_mapping::field::VOICES;
use utterance_mapping::mapping::Mapping;
use utterance_mapping::params::Params;
use utterance_mapping::score::Field;
use utterance_mapping::voice::Voice;

fn compose_as(voice: &Voice, vp: &Voiceprint, params: Params) -> Field {
    Mapping::Field
        .score(vp, voice, params)
        .field
        .expect("a field")
}

fn compose(vp: &Voiceprint, params: Params) -> Field {
    compose_as(&voice(), vp, params)
}

/// The chord at a frame, in cents above its lowest voice.
fn chord(field: &Field, frame: usize) -> Vec<f32> {
    field
        .voices
        .iter()
        .map(|v| cents(v[frame], field.voices[0][frame]))
        .collect()
}

#[test]
fn every_frame_of_the_take_sounds() {
    // Nothing is cut into events, so the field is as long as the measurement and
    // never falls quite silent, even where the speaker does.
    let mut vp = take(5 * SECOND);
    vp.rms_db[200..300].fill(-90.0);
    let field = compose(&vp, Params::default());
    assert_eq!(field.frames(), 5 * SECOND);
    assert_eq!(field.voice_count(), VOICES);
    assert!(field.gains[0].iter().all(|g| *g > 0.0));
}

#[test]
fn every_note_of_the_chord_is_one_of_the_scale() {
    // Including while the voices move: the chord changes by notes, not by degrees
    // in between, or it would be out of tune most of the time.
    let voice = voice();
    let params = Params {
        notes: 5,
        ..direct()
    };
    let scale = voice.tuning.scale(params.notes);
    let vp = take(2 * SECOND);
    for (v, height) in chord(&compose_as(&voice, &vp, params), SECOND)
        .iter()
        .enumerate()
    {
        let off = scale
            .iter()
            .map(|d| (height.rem_euclid(1200.0) - d.cents).abs())
            .fold(f32::INFINITY, f32::min);
        assert!(
            off.min(1200.0 - off) < 0.5,
            "voice {v} at {height:.0} cents"
        );
    }
}

#[test]
fn no_two_voices_ever_share_a_note() {
    // Two on one note is one voice, twice as loud: a third of the time, once, with
    // twelve voices.
    let vp = swept(4 * SECOND);
    for voices in [2, 5, 12] {
        for notes in [3, 7, 12] {
            for spread in [0.5, 2.0, 4.0] {
                let field = compose(
                    &vp,
                    Params {
                        voices,
                        notes,
                        spread,
                        ..Params::default()
                    },
                );
                for frame in 0..field.frames() {
                    assert!(
                        chord(&field, frame).windows(2).all(|w| w[1] > w[0] + 1.0),
                        "{voices} voices of {notes} notes over {spread} octaves"
                    );
                }
            }
        }
    }
}

#[test]
fn a_louder_voice_brings_in_more_voices() {
    // Otherwise the dynamics are a volume knob and not something musical.
    let mut vp = take(4 * SECOND);
    vp.rms_db[200..].fill(-24.0);
    let field = compose(&vp, direct());
    let audible = |frame: usize| field.gains.iter().filter(|g| g[frame] > 0.01).count();
    assert!(audible(300) < audible(100));
    assert_eq!(audible(100), VOICES);
}

#[test]
fn one_knock_on_the_microphone_does_not_thin_the_rest() {
    let mut knocked = take(4 * SECOND);
    knocked.rms_db[350] = 0.0;
    let plain = compose(&take(4 * SECOND), direct());
    let field = compose(&knocked, direct());
    assert_eq!(field.gains[VOICES - 1][100], plain.gains[VOICES - 1][100]);
}

#[test]
fn the_pitch_of_the_voice_carries_the_whole_chord() {
    let at = |hz: f32, drift: f32| {
        let mut vp = take(6 * SECOND);
        vp.pitch.hz.fill(Some(hz));
        compose(&vp, Params { drift, ..direct() })
    };
    let (low, high) = (at(120.0, 0.5), at(240.0, 0.5));
    // Half an octave for an octave, and the chord itself unchanged.
    assert!((cents(high.voices[0][300], low.voices[0][300]) - 600.0).abs() < 1.0);
    for (a, b) in chord(&low, 300).iter().zip(chord(&high, 300)) {
        assert!((a - b).abs() < 0.1);
    }
    assert_eq!(at(120.0, 0.0).voices, at(240.0, 0.0).voices);
}

#[test]
fn a_fronter_vowel_lifts_the_root() {
    let at = |vowel| {
        let mut vp = take(2 * SECOND);
        say(&mut vp, 0..200, vowel);
        compose(&vp, direct()).voices[0][100]
    };
    assert!(cents(at(FRONT), at(BACK)) > 900.0);
}

#[test]
fn an_opener_vowel_spreads_the_chord() {
    let top = |vowel| {
        let mut vp = take(2 * SECOND);
        say(&mut vp, 0..200, vowel);
        chord(&compose(&vp, direct()), 100)[VOICES - 1]
    };
    assert!(top(OPEN) > top(CLOSED) + 500.0);
}

#[test]
fn a_consonant_does_not_move_the_vowel() {
    // The vowel is still that vowel while a consonant interrupts it; falling back
    // to the middle would make every consonant a lurch.
    let mut vp = take(4 * SECOND);
    say(&mut vp, 0..400, FRONT);
    let whole = compose(&vp, direct());
    hiss(&mut vp, 200..240, 6000.0, 0.8);
    let field = compose(&vp, direct());
    assert!(cents(field.voices[0][220], whole.voices[0][220]).abs() < 1.0);
    // Nor flash the tone white: consonants sound as themselves.
    assert!((field.colour[220] - whole.colour[220]).abs() < 0.01);
}

#[test]
fn a_mouth_that_hovers_does_not_make_the_chord_flicker() {
    // Trembling about a boundary changed a note up to twenty times a second.
    let mut vp = take(10 * SECOND);
    for i in 0..10 * SECOND {
        let tremble = 25.0 * (i as f32 * 0.21).sin();
        vp.formants.f1[i] = Some(MIDDLE.0 + tremble);
    }
    let changes = |hold: f32| {
        let field = compose(&vp, Params { hold, ..direct() });
        (1..field.frames())
            .map(|i| {
                let (was, is) = (chord(&field, i - 1), chord(&field, i));
                was.iter()
                    .zip(&is)
                    .filter(|(a, b)| (*a - *b).abs() > 0.5)
                    .count()
            })
            .sum::<usize>()
    };
    assert!(changes(0.0) > 0, "the fixture never crosses a boundary");
    assert_eq!(changes(1.0), 0);
}

#[test]
fn colour_follows_how_bright_the_voice_is_and_not_its_vowel() {
    // A voice can hold one vowel and change tone completely, murmured against
    // pressed. Read from the vowel, the timbre could only change with the harmony.
    let mut brighter = take(4 * SECOND);
    brighter.texture.centroid_hz[200..].fill(2400.0);
    let field = compose(&brighter, direct());
    assert!(field.colour[300] > field.colour[100] + 0.2);

    let mut other_vowel = take(4 * SECOND);
    say(&mut other_vowel, 200..400, FRONT);
    let field = compose(&other_vowel, direct());
    assert_eq!(field.colour[300], field.colour[100]);
}

#[test]
fn a_speaker_with_no_measured_brightness_gets_one_colour() {
    // An absence of information, which no other stream stands in for.
    let voice = Voice {
        brightness: None,
        ..voice()
    };
    let mut vp = take(4 * SECOND);
    vp.texture.centroid_hz[200..].fill(2400.0);
    let field = compose_as(&voice, &vp, direct());
    assert_eq!(field.colour[300], field.colour[100]);
}

#[test]
fn the_lips_pull_the_top_of_the_chord_and_leave_its_root() {
    let at = |f3: f32, voicing: f32| {
        let mut vp = take(2 * SECOND);
        vp.formants.f3.fill(Some(f3));
        compose(
            &vp,
            Params {
                voicing,
                ..direct()
            },
        )
    };
    let (rounded, spread) = (at(2050.0, 1.0), at(3150.0, 1.0));
    assert!(chord(&spread, 100)[VOICES - 1] > chord(&rounded, 100)[VOICES - 1]);
    assert_eq!(rounded.voices[0], spread.voices[0]);
    assert_eq!(at(2050.0, 0.0).voices, at(3150.0, 0.0).voices);
}

#[test]
fn a_busy_mouth_lifts_the_upper_voices_and_not_the_root() {
    let mut vp = take(4 * SECOND);
    vp.events.flux[200..300].fill(0.9);
    // Half as loud, so there is room above.
    let field = compose(&vp, direct());
    let top = VOICES - 1;
    assert!(field.gains[top][250] > 1.2 * field.gains[top][50]);
    assert_eq!(field.gains[0][250], field.gains[0][50]);

    let still = compose(
        &vp,
        Params {
            articulation: 0.0,
            ..direct()
        },
    );
    assert_eq!(still.gains[top][250], still.gains[top][50]);
}

#[test]
fn a_quiet_take_stirs_as_much_as_a_loud_one() {
    // Flux has no scale of its own. Unmeasured against the take, half the sung
    // takes never stirred at all.
    let stirred = |loudest: f32| {
        let mut vp = take(4 * SECOND);
        for i in 0..4 * SECOND {
            vp.events.flux[i] = loudest * (i % 100) as f32 / 100.0;
        }
        compose(&vp, direct()).gains
    };
    for (a, b) in stirred(0.9)
        .iter()
        .flatten()
        .zip(stirred(0.01).iter().flatten())
    {
        assert!((a - b).abs() < 1e-4);
    }
}

#[test]
fn a_take_with_nothing_in_it_has_no_field() {
    let score = Mapping::Field.score(&take(0), &voice(), Params::default());
    assert!(score.field.is_none());
}
