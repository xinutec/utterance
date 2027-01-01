//! The takes over HTTP: storing, listing, naming, keeping settings for and playing
//! back.

mod common;

use axum::http::StatusCode;
use common::{TestApp, samples, talking, wav, wav_as};
use serde_json::json;
use utterance_analysis::voiceprint::SCHEMA_VERSION;

#[tokio::test]
async fn health_check_responds() {
    assert_eq!(TestApp::new().get("/healthz").await.status, StatusCode::OK);
}

#[tokio::test]
async fn a_recording_is_stored_analysed_listed_and_deleted() {
    let app = TestApp::new();
    let meta = app
        .upload("take-1", "material", talking(2.0))
        .await
        .worked();
    assert_eq!(meta["label"], "take-1");
    assert!(meta["voicedFraction"].as_f64().unwrap() > 0.3, "{meta}");
    assert_eq!(meta["clipped"], false);
    // A shape to draw in the list.
    assert!(meta["sketch"]["level"].as_array().unwrap().len() > 50);
    let id = meta["id"].as_str().unwrap();

    let detail = app.get(&format!("/api/recordings/{id}")).await.worked();
    let voiceprint = &detail["voiceprint"];
    assert_eq!(voiceprint["schemaVersion"], SCHEMA_VERSION);
    let frames = voiceprint["frame"]["count"].as_u64().unwrap() as usize;
    assert!(frames > 100);
    assert_eq!(voiceprint["pitch"]["hz"].as_array().unwrap().len(), frames);

    let list = app.get("/api/recordings").await.worked();
    assert_eq!(list.as_array().unwrap().len(), 1);
    assert_eq!(list[0], meta);

    app.say("DELETE", &format!("/api/recordings/{id}"), json!(null))
        .await
        .worked();
    assert_eq!(app.get("/api/recordings").await.worked(), json!([]));
}

#[tokio::test]
async fn audio_that_cannot_be_used_is_refused_and_says_why() {
    let app = TestApp::new();
    for (sent, code) in [
        (b"not a wav file at all".to_vec(), "audio_undecodable"),
        (talking(0.1), "audio_too_short"),
        (Vec::new(), "bad_request"),
    ] {
        let reply = app.upload("junk", "material", sent).await;
        assert_eq!(reply.refused(StatusCode::BAD_REQUEST), code);
    }
}

#[tokio::test]
async fn a_long_take_at_a_high_rate_is_accepted() {
    // Past axum's 2 MB default, which a real half-minute take also exceeds.
    let app = TestApp::new();
    let tone = samples(12.0, |t| 0.3 * (std::f32::consts::TAU * 125.0 * t).sin());
    let sent = wav_as(&tone, 48_000, 8);
    assert!(sent.len() > 2 * 1024 * 1024, "{} bytes", sent.len());
    let meta = app.upload("long", "material", sent).await.worked();
    // Reported as recorded; analysis normalises separately.
    assert_eq!(meta["sampleRateHz"], 48_000);
}

#[tokio::test]
async fn an_unknown_recording_is_not_found_whatever_its_name() {
    let app = TestApp::new();
    for id in ["0123456789abcdef", "..%2f..%2fetc%2fpasswd"] {
        for path in ["", "/sound", "/part", "/render"] {
            let reply = app.get(&format!("/api/recordings/{id}{path}")).await;
            assert!(
                [StatusCode::NOT_FOUND, StatusCode::BAD_REQUEST].contains(&reply.status),
                "{id}{path}: {}",
                reply.status
            );
        }
    }
}

#[tokio::test]
async fn a_take_can_be_renamed_and_told_what_it_is_for() {
    let app = TestApp::new();
    let id = app.take("take-1", "material", talking(8.0)).await;
    let path = format!("/api/recordings/{id}");
    let amended = app
        .say("PATCH", &path, json!({ "label": "  Autumn, first try " }))
        .await
        .worked();
    assert_eq!(
        (&amended["label"], &amended["role"]),
        (&json!("Autumn, first try"), &json!("material"))
    );

    // Material alone gives no voice; the same take, told it is one, does.
    let refused = app.get("/api/voice").await;
    assert_eq!(refused.refused(StatusCode::BAD_REQUEST), "no_calibration");
    let amended = app
        .say("PATCH", &path, json!({ "role": "calibration" }))
        .await
        .worked();
    assert_eq!(amended["label"], "Autumn, first try");
    app.get("/api/voice").await.worked();

    for label in ["   ".to_string(), "x".repeat(500)] {
        let reply = app.say("PATCH", &path, json!({ "label": label })).await;
        assert_eq!(reply.refused(StatusCode::BAD_REQUEST), "bad_request");
    }
    let missing = app
        .say("PATCH", "/api/recordings/0123456789abcdef", json!({}))
        .await;
    assert_eq!(missing.refused(StatusCode::NOT_FOUND), "not_found");
}

#[tokio::test]
async fn settings_can_be_kept_for_a_take_and_let_go_of() {
    let app = TestApp::new();
    let id = app.take("take-1", "material", talking(2.0)).await;
    let path = format!("/api/recordings/{id}/kept");
    let keep = |name: &str, settings: &str| json!({ "name": name, "settings": settings });

    app.say("POST", &path, keep("cathedral", "mapping=tonnetz&space=1"))
        .await
        .worked();
    let kept = app
        .say("POST", &path, keep("close", "mapping=field&space=0"))
        .await
        .worked();
    let names = |kept: &serde_json::Value| -> Vec<String> {
        kept.as_array()
            .unwrap()
            .iter()
            .map(|k| k["name"].as_str().unwrap().to_string())
            .collect()
    };
    assert_eq!(names(&kept), ["close", "cathedral"]);

    // The same name again replaces what it was.
    let kept = app
        .say(
            "POST",
            &path,
            keep("cathedral", "mapping=tonnetz&space=0.8"),
        )
        .await
        .worked();
    assert_eq!(names(&kept), ["cathedral", "close"]);
    // With every knob in it and not only the one that was moved, or a default set
    // elsewhere would change what somebody kept.
    let settings = kept[0]["settings"].as_str().unwrap();
    assert!(settings.starts_with("mapping=tonnetz&"), "{settings}");
    let controls = app.get("/api/controls").await.worked();
    for knob in controls["knobs"].as_array().unwrap() {
        let name = knob["name"].as_str().unwrap();
        let value = if name == "space" {
            json!(0.8)
        } else {
            knob["default"].clone()
        };
        let written = format!("&{name}={}", value.as_f64().unwrap());
        assert!(
            settings.contains(&written),
            "{written} is not in {settings}"
        );
    }

    assert_eq!(app.get(&path).await.worked(), kept);

    let at = kept[1]["keptAtMs"].as_u64().unwrap();
    let left = app
        .say("DELETE", &format!("{path}/{at}"), json!(null))
        .await
        .worked();
    assert_eq!(names(&left), ["cathedral"]);

    // With everything that plays over it, and what is written out can be kept again.
    let part = format!("take%3D{id}%26at%3D0.5%26returns%3Dfreely%26mapping%3Dnotes%26level%3D0.7");
    let layered = format!("mapping=field&rounds=4&part={part}&part=take%3D{id}%26muted%3Dtrue");
    let kept = app
        .say("POST", &path, keep("three", &layered))
        .await
        .worked();
    let settings = kept[0]["settings"].as_str().unwrap();
    assert!(settings.contains("&rounds=4&"), "{settings}");
    assert_eq!(settings.matches("&part=take%3D").count(), 2);
    for said in [
        "at%3D0.5",
        "returns%3Dfreely",
        "level%3D0.7",
        "muted%3Dtrue",
        "ring%3D2.5",
    ] {
        assert!(settings.contains(said), "{said} is not in {settings}");
    }
    let again = app
        .say("POST", &path, keep("again", settings))
        .await
        .worked();
    assert_eq!(again[0]["settings"], settings);

    // Nothing that could not be played again.
    let reply = app.say("POST", &path, keep("odd", "mapping=opera")).await;
    assert_eq!(reply.refused(StatusCode::BAD_REQUEST), "bad_request");
}

#[tokio::test]
async fn a_recording_is_played_in_one_channel_at_the_rate_of_everything_else() {
    // A second of a tone in two channels at another rate, as somebody else's recorder has it.
    let tone = |rate: u32| -> Vec<f32> {
        let turn = |i: u32| std::f32::consts::TAU * (440.0 * i as f32 / rate as f32).fract();
        (0..rate).map(|i| 0.5 * turn(i).sin()).collect()
    };
    let app = TestApp::new();
    let id = app
        .take("tone", "material", wav_as(&tone(48_000), 48_000, 2))
        .await;
    let reply = app.get(&format!("/api/recordings/{id}/sound")).await;
    assert_eq!(reply.status, StatusCode::OK);
    assert_eq!(reply.header("content-type"), "audio/wav");
    // It never changes under its id.
    assert_eq!(
        reply.header("cache-control"),
        "private, max-age=31536000, immutable"
    );
    let heard = utterance_analysis::wav::decode(&reply.body).expect("a file");
    assert_eq!((heard.channels, heard.sample_rate), (1, 44_100));
    assert_eq!(heard.samples.len(), 44_100);
    // The same tone, but for where it begins and ends.
    let apart = heard
        .samples
        .iter()
        .zip(tone(44_100))
        .skip(100)
        .take(43_900);
    let most = apart.map(|(a, b)| (a - b).abs()).fold(0.0f32, f32::max);
    assert!(most < 0.01, "{most}");
}

#[tokio::test]
async fn a_silent_recording_is_stored_and_plays_without_a_crash() {
    let app = TestApp::new();
    app.take("vowel-ah", "calibration", talking(9.0)).await;
    let id = app
        .take("nothing", "material", wav(&samples(2.0, |_| 0.0)))
        .await;
    let part = app
        .get(&format!("/api/recordings/{id}/part"))
        .await
        .worked();
    assert_eq!(part["durationS"], 2.0);
    // Nor does anything break that is played over it.
    let over = format!("/api/recordings/{id}/part?part=take%3D{id}");
    app.get(&over).await.worked();
}

#[tokio::test]
async fn a_piece_of_a_take_is_another_take_and_the_first_stays() {
    let app = TestApp::new();
    let id = app.take("vowel", "calibration", talking(9.0)).await;
    let before = app.get(&format!("/api/recordings/{id}")).await.worked();
    let cut = async |id: &str, from: f32, to: f32| {
        let path = format!("/api/recordings/{id}/cut");
        app.say("POST", &path, json!({ "fromS": from, "toS": to }))
            .await
    };

    let piece = cut(&id, 1.0, 4.0).await.worked();
    let of = piece["id"].as_str().unwrap();
    assert_ne!(of, id);
    assert!(
        (piece["durationS"].as_f64().unwrap() - 3.0).abs() < 0.001,
        "{piece}"
    );
    // Two of the same vowel would count twice.
    assert_eq!(
        (&piece["label"], &piece["role"]),
        (&json!("vowel, cut"), &json!("material"))
    );
    assert_eq!(
        app.get(&format!("/api/recordings/{id}")).await.worked(),
        before
    );
    assert_eq!(
        app.get("/api/recordings")
            .await
            .worked()
            .as_array()
            .unwrap()
            .len(),
        2
    );
    let part = app
        .get(&format!("/api/recordings/{of}/part?mapping=field"))
        .await
        .worked();
    assert!(part["durationS"].as_f64().unwrap() > 1.0);

    // And a piece of that.
    assert_eq!(cut(of, 0.5, 2.5).await.worked()["label"], "vowel, cut");

    for (from, to, code) in [
        (3.0, 1.0, "bad_request"),
        (1.0, 1.1, "audio_too_short"),
        (9.0, 12.0, "audio_empty"),
    ] {
        assert_eq!(
            cut(&id, from, to).await.refused(StatusCode::BAD_REQUEST),
            code
        );
    }
    let missing = cut("0123456789abcdef", 0.0, 1.0).await;
    assert_eq!(missing.refused(StatusCode::NOT_FOUND), "not_found");
}
