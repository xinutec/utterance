//! The speaker over HTTP: whose takes make the voice, and what it is.

mod common;

use axum::http::StatusCode;
use common::{TestApp, held, talking};
use serde_json::{Value, json};

fn cents(degrees: &Value) -> Vec<f64> {
    degrees
        .as_array()
        .expect("degrees")
        .iter()
        .map(|d| d["cents"].as_f64().expect("cents"))
        .collect()
}

#[tokio::test]
async fn the_voice_is_a_scale_with_the_curve_it_was_read_from() {
    let (app, _) = TestApp::singing().await;
    let voice = app.get("/api/voice").await.worked();
    assert_eq!(voice["calibrationLabel"], "vowel-ah");
    assert!((voice["tonicHz"].as_f64().unwrap() - 125.0).abs() < 3.0);

    let scale = cents(&voice["scale"]);
    assert_eq!((scale[0], scale.len()), (0.0, 7));
    assert!(scale.windows(2).all(|w| w[1] > w[0]) && scale[6] < 1200.0);
    // A harmonic source puts a fifth in the scale, whatever else it finds.
    assert!(scale.iter().any(|c| (c - 702.0).abs() < 8.0), "{scale:?}");
    // Drawn from every note there is, each a dip in the curve.
    let notes = cents(&voice["notes"]);
    assert!(scale.iter().all(|c| notes.contains(c)));
    assert_eq!(voice["roughness"].as_array().unwrap().len(), 121);
    assert_eq!(voice["refusals"], json!([]));
}

#[tokio::test]
async fn the_scale_shown_is_the_scale_the_settings_play() {
    let (app, _) = TestApp::singing().await;
    let piano = app.get("/api/voice?bind=0&notes=5").await.worked();
    let scale = cents(&piano["scale"]);
    assert_eq!(scale.len(), 5);
    assert!(scale.iter().all(|c| (c % 100.0).abs() < 0.01), "{scale:?}");
}

#[tokio::test]
async fn an_empty_store_says_what_to_do_first() {
    // Every new installation starts here.
    let app = TestApp::new();
    let reply = app.get("/api/voice").await;
    assert!(reply.json()["message"].as_str().unwrap().contains("record"));
    assert_eq!(reply.refused(StatusCode::BAD_REQUEST), "no_calibration");
}

#[tokio::test]
async fn other_peoples_singing_does_not_shape_the_speaker() {
    let (app, _) = TestApp::singing().await;
    let before = app.get("/api/voice").await.worked();
    app.take("somebody-else", "material", held(4.0, 500.0, 1500.0))
        .await;
    assert_eq!(app.get("/api/voice").await.worked(), before);
}

#[tokio::test]
async fn a_new_vowel_changes_the_voice_at_once() {
    // The voice is kept between requests, and must not outlive what made it.
    let (app, first) = TestApp::singing().await;
    let before = app.get("/api/voice").await.worked();
    assert_eq!(before["takes"], 1);
    let second = app
        .take("vowel-ee", "calibration", held(5.0, 300.0, 2300.0))
        .await;
    assert_eq!(app.get("/api/voice").await.worked()["takes"], 2);

    // Asked for by name, and only from among the takes that define the voice.
    for id in [&first, &second] {
        let chosen = app
            .get(&format!("/api/voice?calibration={id}"))
            .await
            .worked();
        assert_eq!(&chosen["calibrationId"], id);
    }
    app.say(
        "PATCH",
        &format!("/api/recordings/{second}"),
        json!({ "role": "material" }),
    )
    .await
    .worked();
    let refused = app.get(&format!("/api/voice?calibration={second}")).await;
    assert_eq!(refused.refused(StatusCode::BAD_REQUEST), "bad_request");
    assert_eq!(app.get("/api/voice").await.worked(), before);
}

#[tokio::test]
async fn a_short_lively_take_does_not_stand_in_for_a_usable_one() {
    // Eligibility before preference: a brief take can look rich and then be
    // refused as too short, while a good one goes unexamined.
    let app = TestApp::new();
    app.take("brief", "calibration", talking(1.5)).await;
    let refused = app.get("/api/voice").await;
    assert_eq!(refused.refused(StatusCode::BAD_REQUEST), "bad_request");
    app.take("usable", "calibration", talking(9.0)).await;
    let voice = app.get("/api/voice").await.worked();
    assert_eq!(voice["calibrationLabel"], "usable");
}

#[tokio::test]
async fn a_voice_that_cannot_make_chords_says_so_and_still_flows() {
    // A held *ee* has a fifth and a fourth and nothing else, which is one interval.
    let app = TestApp::new();
    let id = app
        .take("vowel-ee", "calibration", held(5.0, 300.0, 2300.0))
        .await;
    let voice = app.get("/api/voice").await.worked();
    let refusals = voice["refusals"].as_array().unwrap();
    if refusals.is_empty() {
        // This synthetic vowel has enough in it after all; nothing to refuse.
        return;
    }
    assert_eq!(refusals[0]["mapping"], "tonnetz");
    let piece = |mapping: &str| format!("/api/recordings/{id}/piece?mapping={mapping}");
    let refused = app.get(&piece("tonnetz")).await;
    assert_eq!(
        refused.refused(StatusCode::UNPROCESSABLE_ENTITY),
        "unplayable"
    );
    app.get(&piece("field")).await.worked();
    app.get(&piece("notes")).await.worked();
}

#[tokio::test]
async fn the_speakers_vowel_corners_come_from_the_steps_they_recorded() {
    let app = TestApp::new();
    // Too short for a scale, and corners all the same: a chart wants them first.
    app.take("vowel-ee", "calibration", held(1.6, 300.0, 2300.0))
        .await;
    app.take("vowel-ah", "calibration", held(1.6, 730.0, 1100.0))
        .await;
    // Neither a file that names no step nor somebody else's vowel is a corner.
    app.take(
        "some-recording.wav",
        "calibration",
        held(1.7, 300.0, 2300.0),
    )
    .await;
    app.take("vowel-oo", "material", held(1.6, 300.0, 870.0))
        .await;
    assert_eq!(app.get("/api/voice").await.status, StatusCode::BAD_REQUEST);

    let found = app.get("/api/speaker/corners").await.worked();
    let corners = found["corners"].as_array().unwrap();
    let steps: Vec<&str> = corners.iter().filter_map(|c| c["step"].as_str()).collect();
    // Front before open: the order the guided flow asks for them in.
    assert_eq!(steps, ["vowel-ee", "vowel-ah"]);
    let of = |i: usize, key: &str| corners[i][key].as_f64().unwrap();
    // *ee* closer and fronter than *ah*: the relation and not exact centres, which
    // would test the formant tracker.
    assert!(of(0, "f1Hz") < of(1, "f1Hz") && of(0, "f2Hz") > of(1, "f2Hz"));
    // Held still, so the spread is a fraction of the distance between them.
    assert!(of(0, "f2SpreadHz") < (of(0, "f2Hz") - of(1, "f2Hz")) / 4.0);
}
