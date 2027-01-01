//! What comes out of the oscillators, the filter and the room, checked against
//! what was asked for: the right pitch, length and moment, and nothing added.

mod common;

use common::*;
use utterance_mapping::score::{Event, Score};
use utterance_realisation::arrange::arrange;
use utterance_realisation::perform::{RENDER_RATE, stretches};
use utterance_realisation::room::Room;
use utterance_realisation::wav;

#[test]
fn a_note_sounds_at_the_pitch_the_score_asked_for() {
    // 582 cents above 200 Hz: a pitch no sampled instrument has.
    for hz in [440.0f32, 200.0 * 2f32.powf(582.0 / 1200.0)] {
        let sound = render(&notes(2.0, vec![1.0], vec![note(0.0, 2.0, hz)]));
        let off = cents_off(&sound.left, f64::from(hz), 0);
        assert!(off.abs() < 0.5, "{hz} Hz sounded {off:.2} cents out");
    }
}

#[test]
fn a_held_voice_keeps_its_pitch_for_a_minute() {
    // A scale whose notes sit a dozen cents from anyone else's is lost if the
    // synthesiser cannot hold one. Shorter tests all passed while a voice sank a
    // semitone and a half in 45 seconds, each partial by its own amount.
    for (hz, partial) in [(120.0f32, 1usize), (120.0, 3), (269.4, 4), (403.0, 7)] {
        let mut spectrum = vec![0.0; 12];
        spectrum[partial - 1] = 1.0;
        let sound = render(&sustained(held(61.0, &[hz]), spectrum));
        for from_s in [1, 30, 59] {
            let off = cents_off(&sound.left, f64::from(hz) * partial as f64, from_s);
            assert!(
                off.abs() < 0.5,
                "partial {partial} of {hz} Hz is {off:.1} cents out after {from_s} s"
            );
        }
    }
}

#[test]
fn harmonics_come_out_at_the_strengths_the_spectrum_gives() {
    let spectrum = [1.0f32, 0.5, 0.0, 0.25];
    let sound = render(&sustained(held(1.0, &[300.0]), spectrum.to_vec()));
    let middle = &sound.left[sample(0.2)..sample(0.8)];
    let first = amplitude_at(middle, 300.0);
    for (k, wanted) in spectrum.iter().enumerate() {
        let got = amplitude_at(middle, 300.0 * (k + 1) as f64) / first;
        assert!(
            (got - f64::from(*wanted)).abs() < 0.01,
            "harmonic {} came out at {got:.3}, not {wanted}",
            k + 1
        );
    }
}

#[test]
fn nothing_folds_back_from_above_what_can_be_rendered() {
    // The ninth harmonic of 5 kHz would come back as a 900 Hz whistle.
    let bright: Vec<f32> = vec![1.0; 24];
    let sound = render(&sustained(held(1.0, &[5000.0]), bright));
    let middle = &sound.left[sample(0.2)..sample(0.8)];
    for alias in [900.0, 5900.0, 10_900.0] {
        let share = amplitude_at(middle, alias) / amplitude_at(middle, 5000.0);
        assert!(share < 0.001, "{alias} Hz at {share:.4} of the note");
    }
}

#[test]
fn a_note_is_silent_outside_its_time_and_makes_no_click() {
    let sound = render(&notes(2.0, vec![1.0], vec![note(1.0, 0.5, 300.0)]));
    assert_eq!(level(&sound, 0.0, 0.99), 0.0);
    assert_eq!(level(&sound, 1.6, 2.0), 0.0);
    assert!(level(&sound, 1.0, 1.2) > 0.05);
    // The most a clean tone this loud moves between samples.
    let smooth = peak(&sound) * std::f32::consts::TAU * 300.0 / RENDER_RATE as f32;
    assert!(largest_step(&sound.left) < 1.5 * smooth);
}

#[test]
fn a_voice_that_moves_glides_without_clicking() {
    let mut field = held(2.0, &[200.0]);
    for (i, hz) in field.voices[0].iter_mut().enumerate() {
        *hz += i as f32;
    }
    let sound = render(&sustained(field, vec![1.0]));
    let smooth = peak(&sound) * std::f32::consts::TAU * 400.0 / RENDER_RATE as f32;
    assert!(largest_step(&sound.left) < 1.5 * smooth);
}

#[test]
fn a_louder_note_is_louder_by_what_the_score_says() {
    let quiet = Event {
        amplitude: 0.25,
        ..note(0.5, 0.4, 300.0)
    };
    let sound = render(&notes(1.0, vec![1.0], vec![note(0.0, 0.4, 300.0), quiet]));
    let ratio = level(&sound, 0.1, 0.3) / level(&sound, 0.6, 0.8);
    // Compared by both ears together, since the two sit in different places.
    assert!((ratio - 4.0).abs() < 0.1, "{ratio:.2} times");
}

#[test]
fn a_piece_never_reaches_full_scale() {
    let crowd: Vec<Event> = (0..40)
        .map(|i| note(0.02 * i as f32, 2.0, 150.0 + 20.0 * i as f32))
        .collect();
    let mut piece = arrange(&notes(3.0, vec![1.0, 0.5, 0.25], crowd));
    // Far hotter than any arrangement asks for.
    piece.dry[0] *= 10.0;
    assert!(peak(&alone(&piece)) <= 1.0);
}

#[test]
fn a_piece_lasts_as_long_as_its_score() {
    // The WAV header, the playhead and any analysis read the length back.
    for duration_s in [0.0f32, 0.5001, 0.10005, 1.333] {
        let sound = render(&notes(duration_s, vec![1.0], vec![note(0.05, 9.0, 220.0)]));
        assert_eq!(sound.left.len(), sound.right.len());
        let over = sound.left.len() as f32 / RENDER_RATE as f32 - duration_s;
        assert!((0.0..1.0 / RENDER_RATE as f32).contains(&over), "{over} s");
    }
    // A held voice has a point every fiftieth of a second, and here the last of them
    // lies past the end.
    let held = render(&sustained(held(1.01, &[220.0]), vec![1.0]));
    assert_eq!(held.left.len(), sample(1.01));
}

#[test]
fn what_outlasts_the_score_sounds_up_to_its_end() {
    let score = Score {
        noise: vec![consonant(0.45, 10.0, 5000.0, 3000.0)],
        ..notes(0.5, vec![1.0], vec![note(0.4, 10.0, 220.0)])
    };
    assert!(level(&render(&score), 0.48, 0.5) > 0.0);
}

#[test]
fn a_note_with_no_pitch_makes_no_sound() {
    for hz in [0.0f32, -110.0] {
        let sound = render(&notes(0.5, vec![1.0], vec![note(0.0, 0.5, hz)]));
        assert!(sound.left.iter().all(|s| *s == 0.0));
    }
}

#[test]
fn a_consonant_sounds_when_the_score_says_and_where_its_band_is() {
    let burst = |centre| {
        render(&Score {
            noise: vec![consonant(0.5, 0.2, centre, 1500.0)],
            ..blank(1.0, vec![vec![1.0]])
        })
    };
    let sound = burst(3000.0);
    assert_eq!(level(&sound, 0.0, 0.49), 0.0);
    assert_eq!(level(&sound, 0.75, 1.0), 0.0);
    // The speaker's own s and sh come out as different sounds.
    let steps = |hz| largest_step(&burst(hz).left) / peak(&burst(hz));
    assert!(steps(7000.0) > 1.3 * steps(3000.0));
}

#[test]
fn breath_is_noise_in_the_tone_and_not_hiss_over_it() {
    let at = |breath: f32| {
        let mut field = held(2.0, &[200.0]);
        field.breath.fill(breath);
        render(&sustained(field, vec![1.0, 0.3, 0.05])).left
    };
    let (clean, breathy) = (at(0.0), at(0.6));
    assert!(periodicity(&clean[..sample(1.9)], 200.0) > 0.98);
    assert!(periodicity(&breathy[..sample(1.9)], 200.0) < 0.85);
    // White noise as loud would be thirty times as busy as the tone.
    let busy = |x: &[f32]| {
        x.windows(2)
            .map(|w| (w[1] - w[0]).powi(2))
            .sum::<f32>()
            .sqrt()
    };
    assert!(busy(&breathy) < 3.0 * busy(&clean));
}

#[test]
fn a_voice_sits_where_its_line_says() {
    let sound = alone(&aside(220.0, 1.0, -0.8));
    let power = |x: &[f32]| x.iter().map(|s| s * s).sum::<f32>();
    assert!(power(&sound.left) > 20.0 * power(&sound.right));
}

#[test]
fn a_room_rings_on_after_the_sound_and_no_room_does_not() {
    let ending = |space: f32| {
        let mut field = held(3.0, &[220.0, 330.0]);
        for gain in &mut field.gains {
            gain[100..].fill(0.0);
        }
        render(&Score {
            space,
            ..sustained(field, vec![1.0, 0.5])
        })
    };
    assert_eq!(level(&ending(0.0), 1.1, 3.0), 0.0);
    let hall = ending(1.0);
    let (soon, later) = (level(&hall, 1.1, 1.4), level(&hall, 2.6, 2.9));
    assert!(
        soon > 0.0 && later < 0.1 * soon,
        "{soon:.4} then {later:.4}"
    );
}

#[test]
fn nothing_is_heard_where_one_stretch_ends_and_the_next_begins() {
    // A voice, and a bell struck just before the end of the first and ringing far into
    // the second.
    let voice = arrange(&sustained(held(8.0, &[220.0]), vec![1.0]));
    let bell = arrange(&notes(8.0, vec![1.0], vec![note(6.5, 1.5, 220.0)]));
    for piece in [voice, bell] {
        let first = stretches(&piece.clone().into(), 8.0)
            .next()
            .expect("sound")
            .left
            .len();
        assert!((sample(6.55)..sample(7.0)).contains(&first), "{first}");
        let sound = alone(&piece);
        assert_eq!(sound.left.len(), sample(8.0));
        let smooth = peak(&sound) * std::f32::consts::TAU * 220.0 / RENDER_RATE as f32;
        assert!(largest_step(&sound.left) < 1.1 * smooth);
    }
    let sound = render(&sustained(held(8.0, &[220.0]), vec![1.0]));
    let off = cents_off(&sound.left, 220.0, 6);
    assert!(off.abs() < 0.1, "{off:.2} cents out across it");
}

#[test]
fn an_echo_is_the_echo_of_every_sample() {
    // The transform works in blocks; done by hand on a sound that spans several.
    let sound: Vec<f32> = (0..700)
        .map(|i| ((i * i) % 23) as f32 / 23.0 - 0.5)
        .collect();
    let echo: Vec<f32> = (0..50).map(|i| ((i * 7) % 11) as f32 / 11.0).collect();
    let mut room = Room::new(&echo);
    let stretch = room.stretch();
    let answers = sound.chunks(stretch).flat_map(|s| room.answer(s));
    for (i, got) in answers.enumerate() {
        let wanted: f32 = (0..=i.min(49)).map(|k| echo[k] * sound[i - k]).sum();
        assert!(
            (got - wanted).abs() < 1e-3,
            "sample {i}: {got} for {wanted}"
        );
    }
}

#[test]
fn the_same_score_gives_the_same_samples() {
    let mut field = held(1.0, &[220.0, 330.0]);
    field.breath.fill(0.3);
    let score = Score {
        space: 0.5,
        noise: vec![consonant(0.2, 0.2, 4000.0, 2000.0)],
        ..sustained(field, vec![1.0, 0.5])
    };
    assert_eq!(render(&score), render(&score));
}

#[test]
fn an_empty_score_is_silence_of_the_right_length() {
    let sound = render(&blank(1.0, vec![vec![1.0]]));
    assert_eq!(sound.left.len(), RENDER_RATE as usize);
    assert_eq!(peak(&sound), 0.0);
}

#[test]
fn the_wav_holds_both_ears() {
    let sound = alone(&aside(440.0, 0.5, 0.7));
    let bytes = wav::encode(&sound);
    let mut reader = hound::WavReader::new(bytes.as_slice()).expect("a WAV file");
    assert_eq!(
        (reader.spec().channels, reader.spec().sample_rate),
        (2, RENDER_RATE)
    );
    let read: Vec<f32> = reader
        .samples::<i16>()
        .map(|s| f32::from(s.expect("a sample")) / f32::from(i16::MAX))
        .collect();
    for (pair, (left, right)) in read.chunks(2).zip(sound.left.iter().zip(&sound.right)) {
        assert!((pair[0] - left).abs() < 1e-4 && (pair[1] - right).abs() < 1e-4);
    }
}
