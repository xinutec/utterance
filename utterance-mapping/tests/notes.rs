//! Struck notes, checked against the rules their module documents. A rule changed
//! on purpose should change its test, not delete it.

mod common;

use common::*;
use utterance_analysis::voiceprint::Voiceprint;
use utterance_mapping::mapping::Mapping;
use utterance_mapping::params::Params;
use utterance_mapping::score::Event;

fn compose(vp: &Voiceprint, params: Params) -> Vec<Event> {
    alone(Mapping::Notes, vp, &voice(), params).events
}

/// Three seconds, a vowel to each, struck at the start of every one.
fn three(vowels: [(f32, f32); 3]) -> Voiceprint {
    let mut vp = take(3 * SECOND);
    onsets(&mut vp, &[0, 100, 200]);
    for (i, vowel) in vowels.into_iter().enumerate() {
        say(&mut vp, i * 100..(i + 1) * 100, vowel);
    }
    vp
}

#[test]
fn a_note_is_struck_at_every_onset() {
    let events = compose(&three([BACK, MIDDLE, FRONT]), direct());
    let starts: Vec<f32> = events.iter().map(|e| e.start_s).collect();
    assert_eq!(starts, [0.0, 1.0, 2.0]);
}

#[test]
fn a_voice_that_slides_strikes_each_note_it_comes_to() {
    // One long phrase, with no onset after the first: it is not one note long.
    let mut vp = take(8 * SECOND);
    onsets(&mut vp, &[0]);
    for i in 0..8 * SECOND {
        vp.formants.f2[i] = Some(950.0 + 1400.0 * i as f32 / (8 * SECOND) as f32);
    }
    let hz: Vec<f32> = compose(&vp, direct()).iter().map(|e| e.hz).collect();
    assert_eq!(hz.len(), 7, "{hz:?}");
    assert!(hz.windows(2).all(|w| w[1] > w[0]), "{hz:?}");
    // Patience asks for more of a move, and holding still for none.
    let patient = Params {
        hold: 1.0,
        settle: 0.5,
        ..direct()
    };
    assert!(compose(&vp, patient).len() < 7);
    assert_eq!(compose(&take(8 * SECOND), direct()).len(), 0);
}

#[test]
fn a_fronter_vowel_takes_a_higher_note() {
    let hz: Vec<f32> = compose(&three([BACK, MIDDLE, FRONT]), direct())
        .iter()
        .map(|e| e.hz)
        .collect();
    assert!(hz[0] < hz[1] && hz[1] < hz[2], "{hz:?}");
}

#[test]
fn an_opener_vowel_drops_a_register() {
    let hz: Vec<f32> = compose(&three([CLOSED, CLOSED, OPEN]), direct())
        .iter()
        .map(|e| e.hz)
        .collect();
    assert!((cents(hz[0], hz[2]) - 1200.0).abs() < 1.0, "{hz:?}");
}

#[test]
fn reach_decides_how_many_octaves_the_notes_cover() {
    let vowels = [(320.0, 950.0), (550.0, 1650.0), (780.0, 2350.0)];
    let covered = |reach: f32| {
        let hz: Vec<f32> = compose(&three(vowels), Params { reach, ..direct() })
            .iter()
            .map(|e| e.hz)
            .collect();
        cents(
            hz.iter().copied().fold(0.0, f32::max),
            hz.iter().copied().fold(f32::INFINITY, f32::min),
        )
    };
    assert!(covered(3.0) > covered(1.0) && covered(1.0) > covered(0.0));
    assert!(covered(0.0) < 1200.0);
}

#[test]
fn every_note_stays_where_a_person_can_hear_it() {
    // Vowels far outside the speaker's usual reach, at the widest setting.
    let wild = three([(100.0, 200.0), (2000.0, 5000.0), (-50.0, 900.0)]);
    for event in compose(
        &wild,
        Params {
            reach: 3.0,
            ..direct()
        },
    ) {
        assert!((100.0..4000.0).contains(&event.hz), "{} Hz", event.hz);
    }
}

#[test]
fn an_onset_in_the_silence_strikes_nothing() {
    // Onsets fire in near-silence too; those are the detector's.
    let mut vp = three([MIDDLE; 3]);
    vp.rms_db[90..190].fill(-60.0);
    assert_eq!(compose(&vp, direct()).len(), 2);
}

#[test]
fn an_onset_with_no_vowel_strikes_nothing() {
    let mut vp = three([MIDDLE; 3]);
    hiss(&mut vp, 100..160, 6000.0, 0.8);
    assert_eq!(compose(&vp, direct()).len(), 2);
}

#[test]
fn an_onset_on_a_consonant_waits_for_the_vowel_after_it() {
    let mut vp = three([MIDDLE; 3]);
    hiss(&mut vp, 100..106, 6000.0, 0.8);
    let events = compose(&vp, direct());
    assert_eq!(events.len(), 3);
    assert_eq!(events[1].start_s, 1.0);
}

#[test]
fn a_note_is_as_loud_as_the_voice_was() {
    let mut vp = three([MIDDLE; 3]);
    vp.rms_db[100..200].fill(-18.0);
    let events = compose(&vp, direct());
    // 12 dB down is a quarter of the amplitude; the whole take quieter is nothing.
    let ratio = events[1].amplitude / events[0].amplitude;
    assert!((ratio - 0.25).abs() < 0.05, "{ratio:.3}");
    for level in &mut vp.rms_db {
        *level -= 20.0;
    }
    for (a, b) in compose(&vp, direct()).iter().zip(&events) {
        assert!((a.amplitude - b.amplitude).abs() < 1e-4);
    }
}

#[test]
fn a_note_rings_as_long_as_asked_whenever_the_next_comes() {
    for ring in [0.2, 6.0] {
        let events = compose(&three([MIDDLE; 3]), Params { ring, ..direct() });
        assert!(events.iter().all(|e| e.duration_s == ring));
    }
}

#[test]
fn a_note_changes_colour_as_the_voice_does() {
    let mut vp = three([MIDDLE; 3]);
    vp.texture.centroid_hz[30..100].fill(2700.0);
    let events = compose(&vp, direct());
    assert!(events[0].colour_to > events[0].colour_from + 0.2);
    assert!((events[2].colour_to - events[2].colour_from).abs() < 0.01);
}
