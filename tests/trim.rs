//! A part that plays only a stretch of its take.

mod common;

use axum::http::StatusCode;
use common::{TestApp, samples, talking, wav};
use serde_json::json;
use utterance::piece::Making;
use utterance::settings::Settings;
use utterance::voice::calibrate;
use utterance_analysis::wav::decode;
use utterance_hearing::audio::Audio;
use utterance_hearing::compare::{Heard, Verdict, compare, listen};
use utterance_realisation::perform::{RENDER_RATE, perform};

/// Samples a second of every recording here.
const RATE: f32 = 16_000.0;

/// Somebody who talks for so long in a room that hums to itself, between two silences.
fn in_a_room(before_s: f32, talks_s: f32, after_s: f32) -> Vec<u8> {
    let said = decode(&talking(talks_s)).expect("a wav").samples;
    let mut state = 1u32;
    wav(&samples(before_s + talks_s + after_s, |t| {
        state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        let room = (state as f32 / u32::MAX as f32 - 0.5) * 0.01;
        let at = ((t - before_s) * RATE).round();
        let said = (at >= 0.0).then(|| said.get(at as usize)).flatten();
        room + said.copied().unwrap_or_default()
    }))
}

/// What somebody hears of a take played like this.
fn heard(app: &TestApp, id: &str, query: &str) -> Heard {
    let store = app.store();
    let voice = calibrate(&store, None).expect("a voice").voice;
    let settings = Settings::read(query).expect("settings");
    let making = Making::of(id, &settings, &voice, &store).expect("a piece");
    let sound = perform(&making.whole().expect("a piece"), 5.5);
    listen(&Audio {
        rate: RENDER_RATE,
        channels: vec![sound.left, sound.right],
    })
}

#[tokio::test]
async fn a_stretch_sounds_as_if_no_more_had_been_recorded() {
    let (app, _) = TestApp::singing().await;
    let said = decode(&talking(12.0)).expect("a wav").samples;
    let long = app.take("long", "material", wav(&said)).await;
    let cut = &said[3 * RATE as usize..9 * RATE as usize];
    let cut = app.take("cut", "material", wav(cut)).await;
    for how in [
        "mapping=tonnetz",
        "mapping=field",
        "mapping=notes",
        "mapping=tonnetz&beat=1",
    ] {
        let really = heard(&app, &cut, how);
        let played = compare(&really, &heard(&app, &long, &format!("{how}&trim=3_9")));
        assert!(
            played.verdict != Verdict::Clear && played.plainest < 1.0,
            "{how}: {}",
            played.sentence()
        );
        // And this can tell: half a second later in it is another piece.
        let other = compare(&really, &heard(&app, &long, &format!("{how}&trim=3.5_9")));
        assert_eq!(other.verdict, Verdict::Clear, "{how}: {}", other.sentence());
    }
}

#[tokio::test]
async fn a_page_is_told_what_is_played_of_a_recording() {
    let (app, _) = TestApp::singing().await;
    let id = app.take("long", "material", talking(12.0)).await;
    let part = async |query: &str| {
        let path = format!("/api/recordings/{id}/part?mapping=field{query}");
        app.get(&path).await.worked()
    };
    let points = |part: &serde_json::Value| part["melody"].as_array().unwrap().len();
    let (whole, some) = (part("").await, part("&trim=3_9").await);
    assert_eq!(whole["stretch"], json!({ "fromS": 0.0, "toS": 12.0 }));
    assert_eq!(some["stretch"], json!({ "fromS": 3.0, "toS": 9.0 }));
    assert_eq!(
        (&whole["roundS"], &some["roundS"]),
        (&json!(12.0), &json!(6.0))
    );
    assert_eq!(points(&whole), 2 * points(&some));

    // As much of it as there is, whatever a link says.
    let beyond = part("&trim=11_40").await;
    assert_eq!(beyond["stretch"], json!({ "fromS": 11.0, "toS": 12.0 }));
    let outside = part("&trim=40_50").await;
    assert_eq!(outside["stretch"], json!({ "fromS": 11.5, "toS": 12.0 }));
    for nonsense in [
        "", "3", "9_3", "3_3", "-1_4", "NaN_4", "1_inf", "a_b", "1_2_3",
    ] {
        let path = format!("/api/recordings/{id}/part?trim={nonsense}");
        let code = app.get(&path).await.refused(StatusCode::BAD_REQUEST);
        assert_eq!(code, "bad_request", "{nonsense}");
    }
    let keep = json!({ "name": "short", "settings": "mapping=field&trim=3_9.5" });
    let path = format!("/api/recordings/{id}/kept");
    let kept = app.say("POST", &path, keep).await.worked();
    let settings = kept[0]["settings"].as_str().unwrap();
    assert!(settings.contains("&trim=3_9.5"), "{settings}");
}

#[tokio::test]
async fn the_voice_under_the_music_is_of_that_stretch() {
    let (app, _) = TestApp::singing().await;
    // Somebody who hums low, and then an octave higher.
    let hz = |t: f32| if t < 4.0 { 150.0 } else { 300.0 };
    let hum = samples(8.0, |t| 0.3 * (std::f32::consts::TAU * hz(t) * t).sin());
    let id = app.take("hum", "material", wav(&hum)).await;
    for (trim, pitch) in [("0_3", 150.0), ("5_8", 300.0), ("3_5", 225.0)] {
        // At its own pace, and where its time is bent to a beat.
        for pace in ["", "&pace=0.8", "&beat=1"] {
            let query = format!("mapping=field&blend=1&trim={trim}{pace}");
            let file = app
                .get(&format!("/api/recordings/{id}/render?{query}"))
                .await;
            let left = decode(&file.body).expect("a wav").samples;
            let left: Vec<f32> = left.into_iter().step_by(2).collect();
            // While there is a voice, and not in the quiet after it.
            let last = left.iter().rposition(|x| x.abs() > 0.02).expect("a voice");
            let turns = left[..last]
                .windows(2)
                .filter(|w| w[0] < 0.0 && w[1] >= 0.0);
            let found = turns.count() as f32 * 44_100.0 / last as f32;
            assert!((found - pitch).abs() < 12.0, "{trim}{pace}: {found} Hz");
        }
    }
}

#[tokio::test]
async fn a_phrase_as_long_as_a_round_is_heard_in_every_one() {
    let (app, first) = TestApp::singing().await;
    // Sung for the nine seconds the first part takes, by somebody who waited for it to come
    // round and then took a while to stop the microphone.
    let id = app
        .take("phrase", "material", in_a_room(4.0, 9.0, 3.0))
        .await;
    let meta = app.get(&format!("/api/recordings/{id}")).await.worked()["meta"].clone();
    let voice = |end: &str| meta["voice"][end].as_f64().unwrap();
    let (from, to) = (voice("fromS"), voice("toS"));
    assert!(
        (3.6..4.0).contains(&from) && (12.8..13.4).contains(&to),
        "{from}..{to}"
    );

    let starts = async |more: &str| -> Vec<f64> {
        let part = format!("take%3D{id}%26mapping%3Dfield{more}");
        let path = format!("/api/recordings/{first}/part?rounds=4&part={part}");
        let part = app.get(&path).await.worked();
        let rounds = part["plays"]["rounds"].as_array().unwrap();
        rounds
            .iter()
            .map(|r| r["startS"].as_f64().unwrap())
            .collect()
    };
    let trim = format!("%26trim%3D{from:.2}_{to:.2}");
    assert_eq!(starts(&trim).await, [0.0, 9.0, 18.0, 27.0]);
    // Or else all that waiting is a part of it.
    assert_eq!(starts("").await, [0.0, 18.0]);
}
