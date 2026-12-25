//! The music over HTTP: the piece, the file, and what changed between two.

mod common;

use axum::http::StatusCode;
use common::TestApp;
use serde_json::Value;

fn array<'a>(value: &'a Value, key: &str) -> &'a Vec<Value> {
    value[key]
        .as_array()
        .unwrap_or_else(|| panic!("no {key} in {value}"))
}

/// Whether a piece has tones in it. Consonants do not count: every piece carries
/// them, so tones that fell silent would hide behind them.
fn sings(piece: &Value) -> bool {
    let piece = &piece["arrangement"];
    let sung = |line: &Value| array(line, "gain").iter().any(|g| g.as_f64() > Some(0.0));
    let chorus = &piece["chorus"];
    !chorus.is_null() && array(chorus, "lines").iter().any(sung)
        || !array(piece, "strikes").is_empty()
}

#[tokio::test]
async fn every_position_of_every_slider_makes_a_sound() {
    // A published range promises that every position means something, and the ends
    // are where nobody drags by hand.
    let (app, id) = TestApp::singing().await;
    let controls = app.get("/api/controls").await.worked();
    let mut asked = 0;
    for knob in array(&controls, "knobs") {
        let name = knob["name"].as_str().unwrap();
        for value in ["min", "default", "max"].map(|end| &knob[end]) {
            for mapping in array(knob, "mappings") {
                let mapping = mapping.as_str().unwrap();
                let query = format!("mapping={mapping}&{name}={value}");
                let piece = app
                    .get(&format!("/api/recordings/{id}/piece?{query}"))
                    .await
                    .worked();
                assert!(sings(&piece), "{query} is silent");
                asked += 1;
            }
        }
    }
    assert!(asked > 100);
}

#[tokio::test]
async fn what_is_published_can_be_asked_for() {
    let (app, id) = TestApp::singing().await;
    let controls = app.get("/api/controls").await.worked();
    let mappings = array(&controls, "mappings");
    assert_eq!(mappings.len(), 3);
    for mapping in mappings {
        assert!(!mapping["about"].as_str().unwrap().is_empty());
        let name = mapping["name"].as_str().unwrap();
        app.get(&format!("/api/recordings/{id}/piece?mapping={name}"))
            .await
            .worked();
    }
    for knob in array(&controls, "knobs") {
        assert!(["harmony", "movement", "tone"].contains(&knob["group"].as_str().unwrap()));
        assert_eq!(array(knob, "ends").len(), 2);
    }
}

#[tokio::test]
async fn every_mood_can_be_played_and_none_is_another() {
    let (app, id) = TestApp::singing().await;
    let controls = app.get("/api/controls").await.worked();
    let moods = array(&controls, "moods");
    assert!(moods.len() > 5);
    let mut seen = Vec::new();
    for mood in moods {
        let settings = mood["settings"].as_str().unwrap();
        let path = format!("/api/recordings/{id}/piece?{settings}");
        let piece = app.get(&path).await.worked();
        assert!(sings(&piece), "{mood} is silent");
        assert!(!seen.contains(&piece), "{mood} is another by a new name");
        seen.push(piece);
    }
}

#[tokio::test]
async fn a_piece_needs_nothing_more_to_be_played() {
    let (app, id) = TestApp::singing().await;
    let reply = app
        .get(&format!("/api/recordings/{id}/piece?mapping=field,notes"))
        .await;
    let sent = reply.worked();
    assert_eq!(array(&sent, "scale").len(), 7);
    assert!(
        array(&sent, "melody")
            .iter()
            .any(|hz| hz.as_f64() > Some(100.0))
    );
    let piece = &sent["arrangement"];
    let chorus = &piece["chorus"];
    let points = array(chorus, "colour").len();
    let covered = (points - 1) as f64 * chorus["stepS"].as_f64().unwrap();
    assert!((covered - piece["durationS"].as_f64().unwrap()).abs() < 0.05);
    assert_eq!(array(chorus, "lines").len(), 5);
    for line in array(chorus, "lines") {
        assert_eq!(array(line, "hz").len(), points);
        assert_eq!(array(line, "gain").len(), points);
    }
    assert!(!array(piece, "strikes").is_empty());
    assert!(!array(piece, "bursts").is_empty());
    assert!(!array(piece, "waves").is_empty());
}

#[tokio::test]
async fn a_piece_travels_zipped() {
    // A quarter of a megabyte of digits, asked for at every move of a slider.
    let (app, id) = TestApp::singing().await;
    let path = format!("/api/recordings/{id}/piece");
    let plain = app.get(&path).await;
    let zipped = app.get_with(&path, &[("accept-encoding", "gzip")]).await;
    assert_eq!(zipped.header("content-encoding"), "gzip");
    assert!(zipped.body.len() < plain.body.len() / 2);
}

#[tokio::test]
async fn a_request_that_makes_no_sense_is_refused_and_not_guessed_at() {
    // Playing the default instead is how someone ends up describing a sound they
    // never asked for.
    let (app, id) = TestApp::singing().await;
    for query in [
        "mapping=orchestral",
        "mapping=field,tonnetz",
        "mapping=,",
        "calibration=0123456789abcdef",
    ] {
        for path in ["piece", "render"] {
            let reply = app
                .get(&format!("/api/recordings/{id}/{path}?{query}"))
                .await;
            assert_eq!(
                reply.refused(StatusCode::BAD_REQUEST),
                "bad_request",
                "{query}"
            );
        }
    }
}

#[tokio::test]
async fn the_file_to_keep_is_the_piece_with_a_name() {
    let (app, id) = TestApp::singing().await;
    app.say(
        "PATCH",
        &format!("/api/recordings/{id}"),
        serde_json::json!({ "label": "Élan \"live\".wav" }),
    )
    .await
    .worked();
    let path = format!("/api/recordings/{id}/render?mapping=tonnetz&pace=0.5");
    let file = app.get(&path).await;
    assert_eq!(file.status, StatusCode::OK);
    assert_eq!(file.header("content-type"), "audio/wav");
    assert_eq!(
        file.header("content-disposition"),
        "attachment; filename=\"_lan _live_ (utterance).wav\"; \
         filename*=UTF-8''%C3%89lan%20%22live%22%20%28utterance%29.wav"
    );
    // Said before it is made, or a download that broke off would pass for a whole one.
    assert_eq!(file.header("content-length"), file.body.len().to_string());
    let reader = hound::WavReader::new(file.body.as_slice()).unwrap();
    let seconds = f64::from(reader.duration()) / f64::from(reader.spec().sample_rate);
    // Nine seconds, at half the pace.
    assert!((seconds - 18.0).abs() < 0.01, "{seconds} s");
    assert_eq!(app.get(&path).await.body, file.body);
}

#[tokio::test]
async fn the_room_is_sent_once() {
    let app = TestApp::new();
    let room = app.get("/api/room").await;
    let reader = hound::WavReader::new(room.body.as_slice()).unwrap();
    assert_eq!(reader.spec().channels, 2);
    let tag = room.header("etag").to_string();
    let again = app.get_with("/api/room", &[("if-none-match", &tag)]).await;
    assert_eq!(again.status, StatusCode::NOT_MODIFIED);
    assert!(again.body.is_empty());
    let other = app
        .get_with("/api/room", &[("if-none-match", "\"old\"")])
        .await;
    assert_eq!(other.body, room.body);
}

#[tokio::test]
async fn what_changed_is_said_as_a_listener_would() {
    let (app, id) = TestApp::singing().await;
    let between = |a: &str, b: &str| {
        let escape = |q: &str| q.replace('&', "%26").replace('=', "%3D");
        format!(
            "/api/recordings/{id}/difference?at=0.5&a={}&b={}",
            escape(a),
            escape(b)
        )
    };
    let usual = "mapping=field";
    let same = app.get(&between(usual, usual)).await.worked();
    assert_eq!(same["verdict"], "same");
    assert!(array(&same, "words").is_empty());

    let brighter = app
        .get(&between(usual, "mapping=field&tone=1"))
        .await
        .worked();
    assert_eq!(brighter["verdict"], "clear");
    assert!(array(&brighter, "words").contains(&"brighter".into()));

    let nonsense = app.get(&between(usual, "mapping=opera")).await;
    assert_eq!(nonsense.refused(StatusCode::BAD_REQUEST), "bad_request");
}
