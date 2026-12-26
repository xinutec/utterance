//! What a person would hear, judged by the ear model of `utterance-hearing`: the
//! claims about sound that nobody is at hand to check by listening.

mod common;

use utterance_analysis::analyse_wav;
use utterance_analysis::speaker;
use utterance_hearing::audio::Audio;
use utterance_hearing::compare::{Difference, Heard, MOMENT_S, Verdict, compare, listen};
use utterance_hearing::quality::Quality;
use utterance_mapping::mapping::{Mapping, score};
use utterance_mapping::over::Ground;
use utterance_mapping::params::{KNOBS, KnobName, Params};
use utterance_mapping::score::Score;
use utterance_mapping::voice::Voice;
use utterance_realisation::arrange::arrange;
use utterance_realisation::perform::{RENDER_RATE, perform};
use utterance_realisation::piece::{Loop, Piece, Round};

use utterance_analysis::voiceprint::Voiceprint;

/// A take of something like speech and the voice it gives.
fn speaking() -> (Voiceprint, Voice) {
    let vp = analyse_wav(&common::talking(8.0)).expect("a take");
    let profile = speaker::profile(&[&vp]);
    let voice = Voice::from_calibration(
        &vp.partials,
        &[&vp.partials],
        2.0,
        profile.vowel_space.expect("a vowel space"),
        profile.brightness,
        profile.f0.expect("a pitch").median_hz,
    )
    .expect("a voice");
    (vp, voice)
}

fn hear(vp: &Voiceprint, voice: &Voice, mapping: Mapping, params: Params) -> Heard {
    let sound = perform(
        &arrange(&score(&[mapping], vp, voice, params)).into(),
        vp.source.duration_s / params.pace,
    );
    listen(&Audio {
        rate: RENDER_RATE,
        channels: vec![sound.left, sound.right],
    })
}

/// How a quality changed over the whole of a sound, in steps a listener notices.
fn steps(difference: &Difference, quality: Quality) -> f32 {
    difference
        .changes
        .iter()
        .find(|c| c.quality == quality)
        .map_or(0.0, |c| c.steps)
}

#[test]
fn every_knob_is_heard_at_both_its_ends() {
    // A slider that moves and changes nothing is worse than none. Bytes that differ
    // are no evidence: every knob passed that while three of them were inaudible
    // over most of their range.
    let (vp, voice) = speaking();
    let jobs: Vec<(Mapping, KnobName, f32)> = Mapping::ALL
        .into_iter()
        .flat_map(|mapping| {
            KNOBS
                .iter()
                .filter(move |k| k.reaches(mapping))
                .flat_map(move |k| {
                    [k.min, k.max]
                        .into_iter()
                        .filter(|end| (end - k.default).abs() > f32::EPSILON)
                        .map(move |end| (mapping, k.name, end))
                })
        })
        // Two paces are never at one moment of the piece together.
        .filter(|(_, knob, _)| *knob != KnobName::PACE)
        .collect();

    let usual = Mapping::ALL.map(|m| hear(&vp, &voice, m, Params::default()));
    let unheard: Vec<String> = std::thread::scope(|scope| {
        let workers: Vec<_> = jobs
            .chunks(jobs.len().div_ceil(4))
            .map(|chunk| {
                let (vp, voice, usual) = (&vp, &voice, &usual);
                scope.spawn(move || {
                    chunk
                        .iter()
                        .filter(|(mapping, knob, end)| {
                            let there =
                                hear(vp, voice, *mapping, Params::default().with(*knob, *end));
                            let here = Mapping::ALL
                                .iter()
                                .position(|m| m == mapping)
                                .map(|i| &usual[i])
                                .expect("a mapping");
                            compare(here, &there).verdict == Verdict::Same
                        })
                        .map(|(mapping, knob, end)| format!("{knob}={end} in {}", mapping.name()))
                        .collect::<Vec<_>>()
                })
            })
            .collect();
        workers
            .into_iter()
            .flat_map(|w| w.join().expect("a worker"))
            .collect()
    });
    assert!(unheard.is_empty(), "nobody would hear {unheard:?}");
}

#[test]
fn a_knob_does_to_the_sound_what_its_label_says() {
    let (vp, voice) = speaking();
    let turned = |mapping: Mapping, knob: KnobName| {
        let at = |end: fn(&utterance_mapping::params::Knob) -> f32| {
            let knob = KNOBS.iter().find(|k| k.name == knob).expect("a knob");
            hear(
                &vp,
                &voice,
                mapping,
                Params::default().with(knob.name, end(knob)),
            )
        };
        compare(&at(|k| k.min), &at(|k| k.max))
    };
    for mapping in [Mapping::Field, Mapping::Tonnetz] {
        let wide = turned(mapping, KnobName::SPREAD);
        assert!(
            steps(&wide, Quality::Brightness) > 1.0,
            "a wide chord reaches higher"
        );
        let crowd = turned(mapping, KnobName::VOICES);
        assert!(
            steps(&crowd, Quality::Fullness) > 1.0,
            "more voices are fuller"
        );
        let calm = turned(mapping, KnobName::SMOOTH);
        assert!(
            steps(&calm, Quality::Wobble) < -3.0,
            "smoothed, it wavers less"
        );
    }
    for mapping in Mapping::ALL {
        let high = turned(mapping, KnobName::HEIGHT);
        assert!(steps(&high, Quality::Brightness) > 3.0, "higher is higher");
        assert!(steps(&high, Quality::Bass) < -3.0, "and no longer low");
    }
    let hall = turned(Mapping::Notes, KnobName::SPACE);
    assert!(
        steps(&hall, Quality::Wobble) < -1.0,
        "a hall fills the gaps"
    );
}

#[test]
fn a_part_goes_together_with_the_one_it_plays_over() {
    let (vp, voice) = speaking();
    let params = Params::default();
    let first = score(&[Mapping::Tonnetz], &vp, &voice, params);
    // The same take, joining in three seconds later: on other chords all the time.
    let joins_s = 3.0;
    let over = |second: Option<&Score>| -> f32 {
        let once = |score: &Score, start_s: f32| {
            let rounds = vec![Round { start_s, plays: 0 }];
            let arrangements = vec![arrange(score)];
            (
                Loop {
                    arrangements,
                    rounds,
                },
                0.7,
            )
        };
        let parts = std::iter::once(once(&first, 0.0));
        let piece = Piece {
            duration_s: first.duration_s,
            parts: parts.chain(second.map(|s| once(s, joins_s))).collect(),
        };
        let sound = perform(&piece, piece.duration_s);
        let heard = listen(&Audio {
            rate: RENDER_RATE,
            channels: vec![sound.left, sound.right],
        });
        let both = &heard.moments[(joins_s / MOMENT_S) as usize..];
        let points: Vec<f32> = both.iter().filter_map(|m| m.harmony).collect();
        points.iter().sum::<f32>() / points.len() as f32
    };
    let ground = Ground::of(&first).expect("chords");
    let alone = over(None);
    let its_own_way = over(Some(&first));
    let following = over(Some(&utterance_mapping::over::over(
        first.clone(),
        &ground,
        joins_s,
        &params,
    )));
    assert!(
        following > its_own_way + 0.2 && following > alone - 0.2,
        "{alone:.2} alone, {its_own_way:.2} with another, {following:.2} with one that follows"
    );
}

#[test]
fn the_voices_own_tuning_can_be_told_from_a_pianos() {
    // The claim the project rests on, and for a long time an untested one.
    let (vp, voice) = speaking();
    for mapping in [Mapping::Field, Mapping::Tonnetz] {
        let own = hear(&vp, &voice, mapping, Params::default());
        let piano = hear(
            &vp,
            &voice,
            mapping,
            Params {
                bind: 0.0,
                ..Params::default()
            },
        );
        let difference = compare(&own, &piano);
        // Three listeners in four: where listening tests put being able to tell.
        assert!(
            difference.noticed > 0.75,
            "{}: {:.2}, {}",
            mapping.name(),
            difference.noticed,
            difference.sentence()
        );
    }
}
