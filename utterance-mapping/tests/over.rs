//! One part played over another: its notes are the other's, its movement its own.

use utterance_mapping::over::{Ground, over};
use utterance_mapping::params::Params;
use utterance_mapping::score::{Event, Field, Score};

const HOP_S: f32 = 0.01;
const TONIC: f32 = 110.0;

fn hz(cents: f32) -> f32 {
    TONIC * 2f32.powf(cents / 1200.0)
}

/// What a score is to one over it that comes round as often.
fn ground(score: &Score) -> Option<Ground> {
    Ground::of(&[(0.0, score)], score.duration_s)
}

/// The place in the octave, in cents above the tonic.
fn class(hz: f32) -> f32 {
    (1200.0 * (hz / TONIC).log2()).rem_euclid(1200.0)
}

/// Voices holding a chord, given in cents, for some seconds each.
fn chords(each: &[(f32, &[f32])]) -> Score {
    let voices = each[0].1.len();
    let line = |v: usize| -> Vec<f32> {
        let held = each.iter();
        held.flat_map(|(s, chord)| vec![hz(chord[v]); (s / HOP_S).round() as usize])
            .collect()
    };
    let lines: Vec<Vec<f32>> = (0..voices).map(line).collect();
    let frames = lines[0].len();
    Score {
        duration_s: frames as f32 * HOP_S,
        palette: vec![vec![1.0]],
        detune_cents: 0.0,
        field: Some(Field {
            hop_s: HOP_S,
            voices: lines,
            gains: vec![vec![0.5; frames]; voices],
            colour: vec![0.5; frames],
            breath: vec![0.0; frames],
        }),
        events: Vec::new(),
        noise: Vec::new(),
        space: 0.0,
    }
}

fn melody(duration_s: f32, notes: &[(f32, f32)]) -> Score {
    let events = notes.iter().map(|&(start_s, cents)| Event {
        start_s,
        duration_s: 1.0,
        hz: hz(cents),
        amplitude: 1.0,
        colour_from: 0.0,
        colour_to: 0.0,
    });
    Score {
        duration_s,
        field: None,
        events: events.collect(),
        ..chords(&[(1.0, &[0.0])])
    }
}

fn is_in(class: f32, chord: &[f32]) -> bool {
    chord
        .iter()
        .any(|note| (class - note).abs() < 2.0 || (class - note).abs() > 1198.0)
}

const MAJOR: [f32; 3] = [0.0, 386.0, 702.0];
const FOURTH: [f32; 3] = [498.0, 884.0, 1200.0];

#[test]
fn every_note_is_one_of_the_chord_sounding_at_that_moment() {
    let below = chords(&[(2.0, &MAJOR), (2.0, &FOURTH)]);
    let ground = ground(&below).expect("notes");
    let notes: Vec<(f32, f32)> = (0..40).map(|i| (i as f32 * 0.1, i as f32 * 37.0)).collect();
    let bells = over(melody(4.0, &notes), &ground, 0.0, &Params::default());
    for bell in &bells.events {
        let chord = if bell.start_s < 1.995 { MAJOR } else { FOURTH };
        assert!(
            is_in(class(bell.hz), &chord),
            "{} at {}",
            class(bell.hz),
            bell.start_s
        );
    }
}

#[test]
fn a_part_keeps_its_own_movement() {
    // A line that climbs two octaves still climbs, by the notes there are.
    let ground = ground(&chords(&[(4.0, &MAJOR)])).expect("notes");
    let climbing: Vec<(f32, f32)> = (0..24)
        .map(|i| (i as f32 / 8.0, i as f32 * 100.0))
        .collect();
    let bells = over(melody(4.0, &climbing), &ground, 0.0, &Params::default());
    assert!(bells.events.windows(2).all(|w| w[1].hz >= w[0].hz));
    for (bell, (_, own)) in bells.events.iter().zip(&climbing) {
        let moved = 1200.0 * (bell.hz / hz(*own)).log2();
        assert!(moved.abs() <= 250.0, "{moved} cents from where it was");
    }
}

#[test]
fn a_texture_changes_chord_with_the_part_below() {
    let ground = ground(&chords(&[(2.0, &MAJOR), (2.0, &FOURTH)])).expect("notes");
    let own = chords(&[(4.0, &[1250.0, 1700.0, 2300.0])]);
    let field = over(own, &ground, 0.0, &Params::default())
        .field
        .expect("a texture");
    for line in &field.voices {
        assert!(is_in(class(line[100]), &MAJOR), "{}", class(line[100]));
        assert!(is_in(class(line[300]), &FOURTH), "{}", class(line[300]));
        // Sliding there, and not with a jump.
        let steps = line.windows(2).map(|w| 1200.0 * (w[1] / w[0]).log2().abs());
        assert!(steps.fold(0.0, f32::max) < 60.0);
    }
}

#[test]
fn voices_take_different_notes_while_there_are_any_near() {
    let ground = ground(&chords(&[(1.0, &MAJOR)])).expect("notes");
    let close = chords(&[(1.0, &[360.0, 400.0])]);
    let field = over(close, &ground, 0.0, &Params::default())
        .field
        .expect("a texture");
    let mut notes: Vec<f32> = field.voices.iter().map(|line| class(line[50])).collect();
    assert!((notes[1] - notes[0]).abs() > 100.0, "{notes:?}");
    // Twelve voices on three notes double them, and do not climb out of hearing.
    let many: Vec<f32> = (0..12).map(|v| v as f32 * 60.0).collect();
    let field = over(chords(&[(1.0, &many)]), &ground, 0.0, &Params::default())
        .field
        .expect("a texture");
    notes = field
        .voices
        .iter()
        .map(|line| 1200.0 * (line[50] / TONIC).log2())
        .collect();
    for (note, own) in notes.iter().zip(&many) {
        assert!((note - own).abs() < 900.0, "{own} went to {note}");
    }
}

#[test]
fn a_voice_between_two_notes_does_not_tremble() {
    // Just about halfway between two notes of the chord, a little to either side in turn.
    let ground = ground(&chords(&[(2.0, &MAJOR)])).expect("notes");
    let mut own = chords(&[(2.0, &[193.0])]);
    for (i, hz) in own.field.as_mut().expect("a texture").voices[0]
        .iter_mut()
        .enumerate()
    {
        *hz *= 2f32.powf(if i / 20 % 2 == 0 { 15.0 } else { -15.0 } / 1200.0);
    }
    let field = over(own, &ground, 0.0, &Params::default())
        .field
        .expect("a texture");
    let first = field.voices[0][0];
    assert!(
        field.voices[0]
            .iter()
            .all(|hz| (hz / first - 1.0).abs() < 1e-3)
    );
}

#[test]
fn a_part_that_joins_later_hears_the_chord_there() {
    let ground = ground(&chords(&[(2.0, &MAJOR), (2.0, &FOURTH)])).expect("notes");
    let one = |from_s: f32| {
        let bells = over(
            melody(1.0, &[(0.0, 450.0)]),
            &ground,
            from_s,
            &Params::default(),
        );
        class(bells.events[0].hz)
    };
    assert!(is_in(one(0.5), &[386.0]));
    assert!(is_in(one(2.5), &[498.0]));
    // And round again.
    assert!(is_in(one(4.5), &[386.0]));
    assert!(is_in(one(42.5), &[498.0]));
    // A texture as well, all along.
    let own = chords(&[(1.0, &[450.0])]);
    let field = over(own, &ground, 1.5, &Params::default()).field;
    let line = &field.expect("a texture").voices[0];
    assert!(is_in(class(line[20]), &[386.0]) && is_in(class(line[80]), &[498.0]));
}

#[test]
fn a_melody_is_a_chord_of_its_last_notes() {
    let below = melody(4.0, &[(0.0, 0.0), (1.0, 386.0), (2.0, 386.0), (3.0, 702.0)]);
    let ground = ground(&below).expect("notes");
    let texture = chords(&[(4.0, &[0.0, 300.0, 600.0])]);
    let field = over(texture, &ground, 0.0, &Params::default())
        .field
        .expect("a texture");
    // Three notes at every moment: before the last has come it still rings from the end.
    for frame in [50, 150, 250, 350] {
        let mut notes: Vec<f32> = field.voices.iter().map(|line| class(line[frame])).collect();
        notes.sort_by(f32::total_cmp);
        for (note, of) in notes.iter().zip(MAJOR) {
            assert!((note - of).abs() < 2.0, "{notes:?} at frame {frame}");
        }
    }
}

#[test]
fn there_is_no_playing_over_silence() {
    let silent = Score {
        field: None,
        ..chords(&[(1.0, &[0.0])])
    };
    assert!(ground(&silent).is_none());
}
