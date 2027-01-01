//! A take set to a steady beat.

mod common;

use common::{BACK, FRONT, SECOND, onsets, say, take, voice};
use utterance_analysis::voiceprint::Voiceprint;
use utterance_mapping::beat::{Beat, IN_A_BAR, IN_A_BEAT, syllables};
use utterance_mapping::course::Course;
use utterance_mapping::mapping::{Mapping, score};
use utterance_mapping::params::Params;
use utterance_mapping::score::Score;

/// Somebody who talks: a syllable from each of these frames on, so loud in decibels, two at
/// the back of the mouth and two at the front in turns, with silence after each.
fn talking(frames: usize, said: &[(usize, f32)]) -> Voiceprint {
    let mut vp = take(frames);
    vp.rms_db.fill(-60.0);
    for (i, &(from, db)) in said.iter().enumerate() {
        vp.rms_db[from..from + 16].fill(db);
        say(&mut vp, from..from + 16, [BACK, FRONT][i / 2 % 2]);
    }
    onsets(
        &mut vp,
        &said.iter().map(|(from, _)| *from).collect::<Vec<_>>(),
    );
    vp
}

/// Eight seconds of it, by somebody who keeps no beat, every other syllable loud.
fn loose() -> Voiceprint {
    let at = [
        20, 53, 92, 118, 161, 190, 234, 262, 300, 335, 371, 401, 446, 470, 512, 549, 580, 618, 655,
        690, 722, 757,
    ];
    let loud = |i: usize| if i.is_multiple_of(2) { -6.0 } else { -16.0 };
    let said: Vec<(usize, f32)> = at.iter().enumerate().map(|(i, f)| (*f, loud(i))).collect();
    talking(8 * SECOND, &said)
}

/// What it sounds like on the beat it is nearest to, as strictly as the settings say.
fn on_its_beat(mapping: Mapping, vp: &Voiceprint, params: Params) -> (Score, Beat) {
    let course = Course::steady(params).on(vp, None);
    let (beat, _) = course.beat().expect("a beat");
    (score(&[mapping], vp, &voice(), course), beat)
}

fn strict() -> Params {
    Params {
        beat: 1.0,
        ..Params::default()
    }
}

/// How far from the nearest place on the beat something is, as a share of a place.
fn off(beat: Beat, seconds: f32) -> f32 {
    let place = beat.place(seconds);
    (place - place.round()).abs()
}

#[test]
fn a_syllable_is_where_the_voice_sets_in_and_as_heavy_as_it_is_loud() {
    let found = syllables(&talking(300, &[(40, -6.0), (110, -20.0), (200, -12.0)]));
    assert_eq!(found.len(), 3, "{found:?}");
    for (syllable, at) in found.iter().zip([40usize, 110, 200]) {
        assert!(
            syllable.frame.abs_diff(at) <= 4,
            "{syllable:?} and not {at}"
        );
    }
    assert!((found[0].weight - 1.0).abs() < 1e-3);
    assert!(found[2].weight < 0.8 && found[1].weight < found[2].weight);
    assert!(syllables(&take(300)).len() <= 1, "nothing happens");
}

#[test]
fn bells_ring_on_the_beat_and_a_round_is_whole_bars() {
    let (score, beat) = on_its_beat(Mapping::Notes, &loose(), strict());
    assert!(score.events.len() > 15, "{}", score.events.len());
    for event in &score.events {
        assert!(off(beat, event.start_s) < 0.01, "{}", event.start_s);
    }
    let bars = score.duration_s / beat.bar_s();
    assert!(
        bars >= 1.0 && (bars - bars.round()).abs() < 0.01,
        "{bars} bars"
    );
    // Not by standing still or running: about as long as it was.
    assert!((score.duration_s - 8.0).abs() < beat.bar_s() * 0.75);
}

#[test]
fn whoever_asks_for_a_beat_gets_one() {
    let (kept, _) = on_its_beat(Mapping::Notes, &loose(), strict());
    assert_eq!(score(&[Mapping::Notes], &loose(), &voice(), strict()), kept);
}

#[test]
fn a_foot_could_tap_to_it() {
    for pace in [0.3, 1.0, 2.0] {
        let (_, beat) = on_its_beat(Mapping::Notes, &loose(), Params { pace, ..strict() });
        let a_minute = 60.0 / (beat.place_s * IN_A_BEAT as f32);
        assert!((69.0..=121.0).contains(&a_minute), "{a_minute} at {pace}");
    }
}

#[test]
fn what_is_loud_comes_where_the_beat_is_strong() {
    let (score, beat) = on_its_beat(Mapping::Notes, &loose(), strict());
    let strong = |seconds: f32| {
        let place = beat.place(seconds).round() as usize % IN_A_BAR;
        place.is_multiple_of(IN_A_BEAT)
    };
    let share = |loud: bool| {
        let mine = score.events.iter().filter(|e| (e.amplitude > 0.6) == loud);
        let (on, all) = mine.fold((0.0, 0.0), |(on, all), e| {
            (on + f32::from(u8::from(strong(e.start_s))), all + 1.0)
        });
        on / all
    };
    assert!(
        share(true) > 0.8 && share(true) > share(false) + 0.4,
        "{} of the loud ones and {} of the soft",
        share(true),
        share(false)
    );
}

#[test]
fn it_can_be_kept_loosely() {
    let free = score(&[Mapping::Notes], &loose(), &voice(), Params::default());
    let params = |beat: f32| Params { beat, ..strict() };
    let (half, _) = on_its_beat(Mapping::Notes, &loose(), params(0.5));
    let (whole, _) = on_its_beat(Mapping::Notes, &loose(), params(1.0));
    let starts = |s: &Score| s.events.iter().map(|e| e.start_s).collect::<Vec<f32>>();
    let (free, half, whole) = (starts(&free), starts(&half), starts(&whole));
    assert_eq!((free.len(), half.len()), (whole.len(), whole.len()));
    for ((free, half), whole) in free.iter().zip(&half).zip(&whole) {
        // Both the time it goes by in and what is placed in it go half the way.
        assert!(
            (half - (free + whole) / 2.0).abs() < 0.08,
            "{free} {half} {whole}"
        );
    }
}

#[test]
fn chords_change_with_the_beat_and_pulse_along() {
    let params = Params {
        smooth: 0.0,
        hold: 0.0,
        settle: 0.0,
        drift: 0.0,
        ..strict()
    };
    let (score, beat) = on_its_beat(Mapping::Tonnetz, &loose(), params);
    let field = score.field.expect("chords");
    let line = &field.voices[2];
    let moved: Vec<f32> = (1..line.len())
        .filter(|i| (line[*i] / line[i - 1]).log2().abs() > 0.02)
        .map(|i| i as f32 * field.hop_s)
        .collect();
    assert!(!moved.is_empty());
    for at_s in moved {
        // A voice takes a tenth of a second to slide to its next note, half of it before.
        let beats = beat.place(at_s) / IN_A_BEAT as f32;
        let near = (beats - beats.round()).abs() * IN_A_BEAT as f32 * beat.place_s;
        assert!(near < 0.08, "{at_s} is {near} s from a beat");
    }
}

#[test]
fn a_held_note_pulses_and_is_as_loud_as_before_on_the_whole() {
    let vp = take(8 * SECOND);
    let free = score(&[Mapping::Field], &vp, &voice(), Params::default());
    let (kept, beat) = on_its_beat(Mapping::Field, &vp, strict());
    let power = |s: &Score| {
        let gains = &s.field.as_ref().expect("a texture").gains[0];
        gains.iter().map(|g| g * g).sum::<f32>() / gains.len() as f32
    };
    let ratio = power(&kept) / power(&free);
    assert!((ratio - 1.0).abs() < 0.05, "{ratio}");
    let field = kept.field.expect("a texture");
    let at = |beats: f32| {
        field.gains[0][(beats * IN_A_BEAT as f32 * beat.place_s / field.hop_s) as usize]
    };
    for count in 1..6 {
        let count = count as f32;
        assert!(at(count + 0.1) > 1.5 * at(count + 0.9), "beat {count}");
    }
}
