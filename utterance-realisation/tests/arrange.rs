//! What is decided when a score is arranged: how loud, how bright, where each
//! voice sits, and that nothing clicks.

mod common;

use common::*;
use utterance_mapping::score::{Event, Score};
use utterance_realisation::arrange::{Arrangement, arrange};
use utterance_realisation::perform::perform;

/// A dark tone and a bright one.
fn palette() -> Vec<Vec<f32>> {
    vec![
        vec![1.0, 0.3, 0.05],
        vec![0.05, 0.1, 0.2, 0.4, 0.7, 1.0, 0.7, 0.4],
    ]
}

/// Loudness of a whole performance, in dB.
fn loudness(piece: &Arrangement) -> f32 {
    db(level(&perform(piece), 0.0, piece.duration_s))
}

#[test]
fn a_quiet_voice_and_a_loud_one_make_pieces_equally_loud() {
    let at = |gain: f32| {
        let mut field = held(2.0, &[220.0, 330.0]);
        for line in &mut field.gains {
            line.fill(gain);
        }
        loudness(&arrange(&sustained(field, vec![1.0, 0.5])))
    };
    assert!((at(0.05) - at(1.0)).abs() < 0.2);
}

#[test]
fn pauses_do_not_make_a_piece_louder() {
    // Measured over everything, a take that is half silence would come out 3 dB
    // hotter than the same speech without the pauses.
    let speaking = |frames: std::ops::Range<usize>| {
        let mut field = held(6.0, &[220.0]);
        for (i, gain) in field.gains[0].iter_mut().enumerate() {
            *gain = if frames.contains(&i) { 0.6 } else { 0.0 };
        }
        arrange(&sustained(field, vec![1.0])).dry
    };
    let ratio = db(speaking(0..300) / speaking(0..600));
    assert!(ratio.abs() < 0.3, "{ratio:.2} dB apart");
}

#[test]
fn every_consonant_is_as_loud_as_the_score_says() {
    // Just under the loudest tone at full amplitude, whatever the band: a whistled
    // consonant and an airy one came out 24 dB apart before its width counted.
    let levels = [
        (500.0, 250.0),
        (1500.0, 4000.0),
        (3000.0, 1000.0),
        (6000.0, 250.0),
        (9000.0, 4000.0),
    ]
    .map(|(centre, width)| {
        let mut field = held(1.0, &[220.0]);
        field.gains[0][45..].fill(0.0);
        let sound = perform(&arrange(&Score {
            noise: vec![consonant(0.5, 0.45, centre, width)],
            ..sustained(field, vec![1.0])
        }));
        db(level(&sound, 0.52, 0.93) / level(&sound, 0.1, 0.4))
    });
    assert!(
        levels.iter().all(|db| (-3.9..=-2.3).contains(db)),
        "{levels:?} dB against the same tone"
    );
}

#[test]
fn breath_replaces_tone_and_does_not_add_to_it() {
    let at = |breath: f32| {
        let mut field = held(3.0, &[220.0, 277.0, 330.0]);
        field.breath.fill(breath);
        let mut piece = arrange(&sustained(field, vec![1.0, 0.5, 0.25]));
        piece.dry = 1.0;
        loudness(&piece)
    };
    assert!((at(0.3) - at(0.0)).abs() < 0.3, "{} {}", at(0.3), at(0.0));
}

#[test]
fn a_sustained_piece_opens_and_closes_from_silence() {
    // A tone switched on or off mid-cycle clicks.
    let mut field = held(1.0, &[220.0, 330.0]);
    field.breath.fill(0.3);
    let piece = arrange(&sustained(field, vec![1.0, 0.5]));
    let chorus = chorus(&piece);
    let edges = |curve: &[f32]| (curve[0], curve[curve.len() - 1]);
    for line in &chorus.lines {
        assert_eq!(edges(&line.gain), (0.0, 0.0));
    }
    let breath = chorus.breath.as_ref().expect("breath");
    assert_eq!(edges(&breath.gain), (0.0, 0.0));
}

#[test]
fn a_struck_note_darkens_as_it_dies_away() {
    let score = Score {
        palette: palette(),
        events: vec![Event {
            colour_from: 0.8,
            colour_to: 0.8,
            ..note(0.0, 1.0, 220.0)
        }],
        ..blank(1.0, Vec::new())
    };
    let [struck, gone] = arrange(&score).strikes[0].colour;
    assert_eq!(struck, 0.8);
    assert!(gone < 0.5 * struck);
}

#[test]
fn a_piece_of_struck_notes_is_as_loud_as_a_sustained_one() {
    let struck: Vec<Event> = (0..20)
        .map(|i| note(0.25 * i as f32, 1.5, 200.0 + 13.7 * i as f32))
        .collect();
    let bells = arrange(&notes(5.0, vec![1.0, 0.5], struck));
    let sung = arrange(&sustained(held(5.0, &[220.0]), vec![1.0, 0.5]));
    let (bells, sung) = (loudness(&bells), loudness(&sung));
    assert!((bells - sung).abs() < 1.0, "{bells:.1} and {sung:.1} dB");
}

#[test]
fn a_slow_piece_takes_no_more_points_than_a_fast_one() {
    // The browser downloads it, and a chord held for a minute says no more than one
    // held for a second.
    let points = |slower: f32| {
        let mut field = held(10.0, &[220.0]);
        field.hop_s *= slower;
        chorus(&arrange(&Score {
            field: Some(field),
            ..blank(10.0 * slower, vec![vec![1.0]])
        }))
        .colour
        .len()
    };
    assert!(points(5.0) <= points(1.0) + 1);
}

#[test]
fn more_room_sets_the_voices_further_apart() {
    let widest = |space: f32| {
        let score = Score {
            space,
            ..sustained(held(1.0, &[110.0, 165.0, 220.0, 275.0]), vec![1.0])
        };
        let pans: Vec<f32> = chorus(&arrange(&score))
            .lines
            .iter()
            .map(|l| l.pan)
            .collect();
        // The lowest carries the chord, and belongs in the middle.
        assert!(pans[0].abs() < 1e-6, "{pans:?}");
        // Neither side holds all the rest.
        assert!(pans.iter().any(|p| *p > 0.0) && pans.iter().any(|p| *p < 0.0));
        pans.iter().fold(0.0f32, |most, p| most.max(p.abs()))
    };
    assert!(widest(1.0) > 2.0 * widest(0.0));
}

#[test]
fn voices_drift_by_what_the_speaker_does_and_not_together() {
    let drifting = Score {
        detune_cents: 8.0,
        ..sustained(held(20.0, &[220.0, 220.0]), vec![1.0])
    };
    let cents: Vec<Vec<f32>> = chorus(&arrange(&drifting))
        .lines
        .iter()
        .map(|l| l.hz.iter().map(|hz| 1200.0 * (hz / 220.0).log2()).collect())
        .collect();
    let furthest = |x: &[f32]| x.iter().fold(0.0f32, |most, c| most.max(c.abs()));
    for voice in &cents {
        let most = furthest(voice);
        assert!((4.0..=8.01).contains(&most), "{most:.1} cents");
    }
    let apart: Vec<f32> = cents[0].iter().zip(&cents[1]).map(|(a, b)| a - b).collect();
    assert!(furthest(&apart) > 4.0, "both voices drift as one");

    let steady = sustained(held(1.0, &[220.0]), vec![1.0]);
    assert!(
        chorus(&arrange(&steady)).lines[0]
            .hz
            .iter()
            .all(|hz| *hz == 220.0)
    );
}

#[test]
fn a_voice_with_no_spectrum_makes_no_tone_and_still_has_consonants() {
    // Inventing a spectrum would put energy where the tract put none.
    let score = Score {
        field: Some(held(1.0, &[220.0])),
        events: vec![note(0.0, 0.5, 300.0)],
        noise: vec![consonant(0.2, 0.2, 5000.0, 2000.0)],
        ..blank(1.0, Vec::new())
    };
    let piece = arrange(&score);
    assert!(piece.chorus.is_none() && piece.strikes.is_empty());
    assert_eq!(piece.bursts.len(), 1);
    assert!(peak(&perform(&piece)) > 0.05);
}

#[test]
fn what_the_browser_downloads_is_what_is_played_here() {
    // The wire rounds; it must not round away anything heard.
    let mut field = held(2.0, &[110.3, 164.81, 277.18]);
    field.breath.fill(0.2);
    for (i, hz) in field.voices[2].iter_mut().enumerate() {
        *hz *= 1.0 + 0.001 * i as f32;
    }
    let piece = arrange(&sustained(field, vec![1.0, 0.5]));
    let wire = serde_json::to_value(&piece).expect("an arrangement is plain numbers");
    let numbers = |value: &serde_json::Value| -> Vec<f32> {
        value
            .as_array()
            .expect("a curve")
            .iter()
            .map(|v| v.as_f64().expect("a finite number") as f32)
            .collect()
    };
    let chorus = chorus(&piece);
    for (v, line) in chorus.lines.iter().enumerate() {
        let sent = &wire["chorus"]["lines"][v];
        for (a, b) in numbers(&sent["hz"]).iter().zip(&line.hz) {
            assert!((1200.0 * (a / b).log2()).abs() < 0.1);
        }
        for (a, b) in numbers(&sent["gain"]).iter().zip(&line.gain) {
            assert!((a - b).abs() <= 0.0006);
        }
    }
    let breath = chorus.breath.as_ref().expect("breath");
    for (a, b) in numbers(&wire["chorus"]["breath"]["gain"])
        .iter()
        .zip(&breath.gain)
    {
        assert!((a - b).abs() <= 0.0001);
    }
}
