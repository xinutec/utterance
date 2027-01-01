//! A way over the map, and what a take sounds like along it.

mod common;

use common::{BACK, FRONT, SECOND, take, three, voice};
use utterance_mapping::course::Course;
use utterance_mapping::map::place;
use utterance_mapping::mapping::{Mapping, score};
use utterance_mapping::params::{KnobName, Params};
use utterance_mapping::path::Path;
use utterance_mapping::score::Score;

const EVERY: [&[Mapping]; 3] = [
    &[Mapping::Field],
    &[Mapping::Tonnetz, Mapping::Notes],
    &[Mapping::Notes],
];

fn path(written: &str) -> Path {
    written.parse().expect("a path")
}

#[test]
fn a_path_is_read_back_as_it_was_written() {
    for written in ["0.500.400", "0.0.0_250.1000.1000_250.3.4_1000.500.1"] {
        assert_eq!(path(written).to_string(), written);
    }
    for nonsense in [
        "",
        "_",
        "0.1",
        "0.1.2.3",
        "0.1.1001",
        "0.-1.5",
        "0.1.x",
        "500.1.1_400.1.1",
        &["0.1.1"; 201].join("_"),
    ] {
        assert!(nonsense.parse::<Path>().is_err(), "{nonsense}");
    }
}

#[test]
fn it_goes_straight_from_stop_to_stop_and_waits_at_the_ends() {
    let path = path("200.0.1000_600.1000.500");
    let near = |at: [f64; 2], to: [f64; 2]| {
        assert!(
            (at[0] - to[0]).abs() + (at[1] - to[1]).abs() < 1e-9,
            "{at:?}"
        );
    };
    near(path.at(0.0), [0.0, 1.0]);
    near(path.at(0.3), [0.25, 0.875]);
    near(path.at(0.6), [1.0, 0.5]);
    near(path.at(1.0), [1.0, 0.5]);
}

#[test]
fn where_it_is_on_the_map_is_where_it_sounds() {
    let (mappings, own) = ([Mapping::Tonnetz], Params::default());
    let path = path("0.200.300_1000.800.700");
    let settings = path.along(&mappings, &own);
    for (when, wanted) in [(0.0, [0.2, 0.3]), (0.5, [0.5, 0.5]), (1.0, [0.8, 0.7])] {
        let got = place(&mappings, &settings(when));
        // To the nearest step of every slider.
        assert!((got[0] - wanted[0]).abs() < 0.03, "{got:?} at {when}");
        assert!((got[1] - wanted[1]).abs() < 0.03, "{got:?} at {when}");
    }
}

#[test]
fn what_the_map_leaves_alone_stays() {
    let own = Params::default()
        .with(KnobName::BIND, 0.0)
        .with(KnobName::HEIGHT, 1.0);
    let path = path("0.100.100_1000.900.900");
    let settings = path.along(&[Mapping::Field], &own);
    for when in [0.0, 0.5, 1.0] {
        assert_eq!((settings(when).bind, settings(when).height), (0.0, 1.0));
    }
}

/// The largest difference between two scores' curves, and the number of their notes.
fn apart(one: &Score, other: &Score) -> f32 {
    let curves = |s: &Score| -> Vec<f32> {
        let field = s.field.iter();
        let lines = field.flat_map(|f| f.voices.iter().chain(&f.gains).flatten().copied());
        let notes = s
            .events
            .iter()
            .flat_map(|e| [e.start_s, e.hz, e.duration_s]);
        let noise = s.noise.iter().flat_map(|n| [n.start_s, n.amplitude]);
        lines
            .chain(notes)
            .chain(noise)
            .chain([s.duration_s])
            .collect()
    };
    let (one, other) = (curves(one), curves(other));
    assert_eq!(one.len(), other.len());
    one.iter()
        .zip(&other)
        .map(|(a, b)| (a - b).abs() / a.abs().max(1.0))
        .fold(0.0, f32::max)
}

#[test]
fn settings_that_do_not_change_on_the_way_sound_as_they_do_throughout() {
    let vp = three([BACK, FRONT, BACK]);
    for mappings in EVERY {
        for pace in [0.5, 1.0, 1.6] {
            let params = Params {
                pace,
                ..Params::default()
            };
            let (count, hop_s) = (vp.frame.count, vp.frame.hop_s);
            let moving = Course::along(count, hop_s, |_, _| params);
            let still = score(mappings, &vp, &voice(), params);
            let other = score(mappings, &vp, &voice(), moving);
            assert!(apart(&still, &other) < 1e-3, "{mappings:?} at {pace}");
        }
    }
}

#[test]
fn a_moment_and_its_frame_are_found_from_each_other() {
    let course = Course::along(1000, 0.01, |through, _| Params {
        pace: 0.5 + through,
        ..Params::default()
    });
    for frame in [0.0, 3.5, 499.0, 996.0] {
        let back = course.frame(course.seconds(frame, 0.01), 0.01);
        assert!((back - frame).abs() < 0.05, "{frame} became {back}");
    }
    // Ten seconds at a pace from a half to one and a half: 10 ln 3.
    let whole = course.seconds(1000.0, 0.01);
    assert!((whole - 10.986).abs() < 0.1, "{whole}");
}

#[test]
fn a_course_is_told_how_long_it_has_been_going() {
    let mut told = Vec::new();
    Course::along(1000, 0.01, |through, seconds| {
        told.push((through, seconds));
        Params {
            pace: 2.0,
            ..Params::default()
        }
    });
    assert!(told.len() > 50);
    for (through, seconds) in told {
        assert!(
            (seconds - through * 5.0).abs() < 0.01,
            "{through} at {seconds}"
        );
    }
}

#[test]
fn voices_join_in_without_moving_the_others_far() {
    let vp = take(6 * SECOND);
    for mapping in [Mapping::Field, Mapping::Tonnetz] {
        let course = Course::along(vp.frame.count, vp.frame.hop_s, |through, _| Params {
            voices: if through < 0.5 { 3 } else { 8 },
            ..Params::default()
        });
        let field = score(&[mapping], &vp, &voice(), course)
            .field
            .expect("a texture");
        assert_eq!(field.voice_count(), 8);
        let (early, late) = (field.frames() / 4, 3 * field.frames() / 4);
        let heard = |at: usize| field.gains.iter().filter(|g| g[at] > 0.01).count();
        assert!(heard(early) <= 3, "{mapping:?}: {} early", heard(early));
        assert!(heard(late) > 3, "{mapping:?}: {} late", heard(late));
        for line in &field.voices {
            assert!(line.iter().all(|hz| hz.is_finite() && *hz > 0.0));
        }
    }
}

#[test]
fn notes_that_change_on_the_way_are_notes_of_the_scale() {
    let vp = three([BACK, FRONT, BACK]);
    let course = Course::along(vp.frame.count, vp.frame.hop_s, |through, _| Params {
        notes: if through < 0.5 { 3 } else { 12 },
        drift: 0.0,
        ..Params::default()
    });
    let (voice, whole) = (
        voice(),
        Params {
            notes: 12,
            ..Params::default()
        },
    );
    let scale = voice.tuning.scale(whole.notes);
    for event in score(&[Mapping::Notes], &vp, &voice, course).events {
        let cents = (1200.0 * (event.hz / voice.tonic_hz).log2()).rem_euclid(1200.0);
        let near = scale.iter().any(|d| {
            let off = (d.cents - cents).abs();
            off.min(1200.0 - off) < 1.0
        });
        assert!(near, "{cents} is no note");
    }
}

#[test]
fn a_voice_stays_where_it_is_when_there_are_other_notes() {
    let vp = take(4 * SECOND);
    let course = Course::along(vp.frame.count, vp.frame.hop_s, |through, _| Params {
        notes: if through < 0.5 { 12 } else { 4 },
        // Long enough to see where it was put, before it goes where it wants to be.
        settle: 0.5,
        ..Params::default()
    });
    let field = score(&[Mapping::Field], &vp, &voice(), course)
        .field
        .expect("a texture");
    for line in &field.voices {
        let moved = 1200.0 * (line[225] / line[190]).log2().abs();
        assert!(moved < 350.0, "{moved} cents");
    }
}

#[test]
fn the_texture_goes_by_as_the_clock_does() {
    // Soft, and loud from halfway on, at a pace four times as fast by the end.
    let mut vp = take(8 * SECOND);
    vp.rms_db[..400].fill(-40.0);
    let (count, hop_s) = (vp.frame.count, vp.frame.hop_s);
    let course = Course::along(count, hop_s, |through, _| Params {
        pace: 0.5 + 1.5 * through,
        ..Params::default()
    });
    let when = course.seconds(400.0, hop_s);
    let field = score(&[Mapping::Field], &vp, &voice(), course)
        .field
        .expect("a texture");
    let loud = field.gains[0].iter().position(|g| *g > 0.5);
    let loud_s = loud.expect("it gets loud") as f32 * field.hop_s;
    assert!((loud_s - when).abs() < 0.2, "{loud_s} and not {when}");
}

#[test]
fn a_setting_that_jumps_is_heard_to_slide() {
    // One voice, that goes up with the front of the mouth as far as it is told to.
    let mut vp = take(4 * SECOND);
    common::say(&mut vp, 0..400, FRONT);
    let course = Course::along(vp.frame.count, vp.frame.hop_s, |through, _| Params {
        voices: 1,
        reach: if through < 0.5 { 0.0 } else { 2.0 },
        ..Params::default()
    });
    let field = score(&[Mapping::Field], &vp, &voice(), course)
        .field
        .expect("a texture");
    let line = &field.voices[0];
    let cents = |a: f32, b: f32| 1200.0 * (b / a).log2();
    let whole = cents(line[100], line[300]);
    assert!(whole > 900.0, "{whole} cents");
    for (i, two) in line.windows(2).enumerate() {
        let moved = cents(two[0], two[1]).abs();
        assert!(moved < whole / 8.0, "{moved} of {whole} cents at {i}");
    }
}

#[test]
fn a_voice_swells_in_on_a_note_of_the_chord() {
    let vp = take(4 * SECOND);
    let (voice, drift) = (voice(), 0.0);
    let params = |voices: usize| Params {
        voices,
        drift,
        ..Params::default()
    };
    let course = Course::along(vp.frame.count, vp.frame.hop_s, |through, _| {
        params(if through < 0.5 { 3 } else { 4 })
    });
    let field = score(&[Mapping::Tonnetz], &vp, &voice, course)
        .field
        .expect("a texture");
    let joins = &field.gains[3];
    let loudest = joins[300];
    assert!(joins[150] == 0.0 && loudest > 0.1, "{loudest}");
    for (i, two) in joins.windows(2).enumerate() {
        assert!((two[1] - two[0]).abs() < loudest / 5.0, "at {i}");
    }
    // Where four sing, it is this note it has, and it has it from when it is first heard.
    let all = score(&[Mapping::Tonnetz], &vp, &voice, params(4));
    let its = all.field.expect("a texture").voices[3][300];
    for (hz, gain) in field.voices[3].iter().zip(joins) {
        assert!(
            *gain < 0.01 * loudest || (hz / its - 1.0).abs() < 0.01,
            "{hz} and not {its}"
        );
    }
}
