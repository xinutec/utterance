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

/// What a part plays the first time round.
fn arrangement(part: &Value) -> &Value {
    let plays = &part["plays"];
    let first = array(plays, "rounds")[0]["plays"].as_u64().unwrap();
    &array(plays, "arrangements")[first as usize]
}

/// Whether a part has tones in it. Consonants do not count: every part carries
/// them, so tones that fell silent would hide behind them.
fn sings(part: &Value) -> bool {
    let piece = arrangement(part);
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
                    .get(&format!("/api/recordings/{id}/part?{query}"))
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
        app.get(&format!("/api/recordings/{id}/part?mapping={name}"))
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
        let path = format!("/api/recordings/{id}/part?{settings}");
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
        .get(&format!("/api/recordings/{id}/part?mapping=field,notes"))
        .await;
    let sent = reply.worked();
    assert_eq!(array(&sent, "scale").len(), 7);
    assert!(
        array(&sent, "melody")
            .iter()
            .any(|hz| hz.as_f64() > Some(100.0))
    );
    let piece = arrangement(&sent);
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
    let path = format!("/api/recordings/{id}/part");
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
        // A part needs a take, and one it can play; and there can be too many.
        "part=mapping%3Dnotes",
        "part=take%3D0123456789abcdef%26mapping%3Dopera",
        "part=take%3D0123456789abcdef%26returns%3Dnever",
        &["part=take%3D0123456789abcdef"; 9].join("&"),
    ] {
        for path in ["part", "render"] {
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
    // Nine seconds at half the pace, and until the room is quiet.
    assert!((seconds - 20.6).abs() < 0.1, "{seconds} s");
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

/// A take three seconds long to play over the others.
async fn another(app: &TestApp) -> String {
    app.take("another", "material", common::talking(3.0)).await
}

#[tokio::test]
async fn every_role_can_be_played_over_a_take() {
    let (app, id) = TestApp::singing().await;
    let controls = app.get("/api/controls").await.worked();
    let roles = array(&controls, "roles");
    assert!(roles.len() > 1);
    for role in roles {
        let settings = role["settings"].as_str().unwrap();
        let nested = settings.replace('&', "%26").replace('=', "%3D");
        let part = app
            .get(&format!(
                "/api/recordings/{id}/part?part=take%3D{id}%26{nested}"
            ))
            .await
            .worked();
        assert!(sings(&part), "{role} is silent");
    }
}

fn starts(part: &Value) -> Vec<f64> {
    let rounds = array(&part["plays"], "rounds").iter();
    rounds
        .map(|round| (round["startS"].as_f64().unwrap() * 100.0).round() / 100.0)
        .collect()
}

#[tokio::test]
async fn a_part_plays_over_the_take_as_often_as_it_fits() {
    let (app, id) = TestApp::singing().await;
    let other = another(&app).await;
    let part = |over: &str| {
        let over = over.replace('&', "%26").replace('=', "%3D");
        format!("/api/recordings/{id}/part?rounds=2&part=take%3D{other}{over}")
    };
    // Nine seconds, twice: with each round of them, or one after another.
    let together = app.get(&part("")).await.worked();
    assert_eq!(together["durationS"], 18.0);
    assert_eq!(starts(&together), [0.0, 9.0]);
    assert_eq!(array(&together["plays"], "arrangements").len(), 1);
    let later = app.get(&part("&at=0.5")).await.worked();
    assert_eq!(starts(&later), [4.5, 13.5]);
    let freely = app.get(&part("&returns=freely&pace=0.75")).await.worked();
    assert_eq!(starts(&freely), [0.0, 4.0, 8.0, 12.0, 16.0]);
    // It meets other chords each time, and the last time the end of the piece.
    assert_eq!(array(&freely["plays"], "arrangements").len(), 5);
    let last = &array(&freely["plays"], "arrangements")[4];
    assert!((last["durationS"].as_f64().unwrap() - 2.0).abs() < 0.05);
}

#[tokio::test]
async fn a_part_takes_its_notes_from_the_take_it_plays_over() {
    let (app, id) = TestApp::singing().await;
    let other = another(&app).await;
    let first = app
        .get(&format!("/api/recordings/{id}/part?mapping=tonnetz"))
        .await
        .worked();
    let bells = |path: String| {
        let app = &app;
        async move {
            let sent = app.get(&path).await.worked();
            let strikes = array(arrangement(&sent), "strikes").iter();
            strikes
                .map(|s| [&s["startS"], &s["hz"]].map(|v| v.as_f64().unwrap()))
                .collect::<Vec<_>>()
        }
    };
    let chorus = &arrangement(&first)["chorus"];
    let step_s = chorus["stepS"].as_f64().unwrap();
    // How far each bell is from the nearest note sounding, in cents, whatever the octave.
    let off = |bells: &[[f64; 2]]| -> f64 {
        let each = bells.iter().map(|[start, hz]| {
            let lines = array(chorus, "lines").iter();
            lines
                .map(|line| {
                    let there = &array(line, "hz")[(start / step_s) as usize];
                    let octaves = (hz / there.as_f64().unwrap()).log2();
                    1200.0 * (octaves - octaves.round()).abs()
                })
                .fold(f64::INFINITY, f64::min)
        });
        each.fold(0.0, f64::max)
    };
    let over = bells(format!(
        "/api/recordings/{id}/part?mapping=tonnetz&part=take%3D{other}%26mapping%3Dnotes"
    ))
    .await;
    let alone = bells(format!("/api/recordings/{other}/part?mapping=notes")).await;
    assert_eq!(over.len(), alone.len());
    // As near as the voice's own unsteadiness lets them.
    assert!(off(&over) < 40.0, "{} cents off", off(&over));
    assert!(
        off(&alone) > 60.0,
        "only {} cents off by itself",
        off(&alone)
    );
}

#[tokio::test]
async fn parts_are_sent_one_at_a_time() {
    let (app, id) = TestApp::singing().await;
    let part = format!("part=take%3D{id}");
    let two = app
        .get(&format!("/api/recordings/{id}/part?{part}&{part}"))
        .await;
    assert_eq!(two.refused(StatusCode::BAD_REQUEST), "bad_request");
    let gone = app
        .get(&format!(
            "/api/recordings/{id}/part?part=take%3D0123456789abcdef"
        ))
        .await;
    assert_eq!(gone.refused(StatusCode::NOT_FOUND), "not_found");
}

/// Loudest sample and mean power of a file.
fn measured(file: &[u8]) -> (f64, f64, f64) {
    let mut reader = hound::WavReader::new(file).unwrap();
    let rate = f64::from(reader.spec().sample_rate);
    let samples: Vec<f64> = reader
        .samples::<i16>()
        .map(|s| f64::from(s.unwrap()) / 32768.0)
        .collect();
    let peak = samples.iter().fold(0.0f64, |most, x| most.max(x.abs()));
    let power = samples.iter().map(|x| x * x).sum::<f64>() / samples.len() as f64;
    (samples.len() as f64 / 2.0 / rate, peak, power)
}

#[tokio::test]
async fn the_file_has_every_part_in_it_and_is_no_louder() {
    let (app, id) = TestApp::singing().await;
    let other = another(&app).await;
    let file = |settings: &str| format!("/api/recordings/{id}/render?mapping=tonnetz{settings}");
    let part = |more: &str| format!("&part=take%3D{other}%26mapping%3Dnotes{more}");
    let one = app.get(&file("")).await.body;
    let two = app.get(&file(&part(""))).await.body;
    assert_ne!(one, two);
    let ((_, _, alone), (_, peak, together)) = (measured(&one), measured(&two));
    let louder = 10.0 * (together / alone).log10();
    assert!(louder.abs() < 2.0, "{louder:.1} dB louder with a part more");
    assert!(peak <= 1.0);
    // Muted, it is gone, and what is left is no louder for it.
    let (_, _, muted) = measured(&app.get(&file(&part("%26muted%3Dtrue"))).await.body);
    let softer = 10.0 * (muted / alone).log10();
    assert!(
        (softer + 3.0).abs() < 0.2,
        "{softer:.1} dB with half of it muted"
    );
    // Three times round is three times as long.
    let (seconds, ..) = measured(&app.get(&file("&rounds=3")).await.body);
    assert!((seconds - 29.6).abs() < 0.2, "{seconds} s");
}

#[tokio::test]
async fn a_part_more_is_something_to_hear() {
    let (app, id) = TestApp::singing().await;
    let other = another(&app).await;
    let b = format!("mapping%3Dfield%26part%3Dtake%253D{other}%2526height%253D1");
    let path = format!("/api/recordings/{id}/difference?at=0.3&a=mapping%3Dfield&b={b}");
    let noticed = app.get(&path).await.worked();
    assert_eq!(noticed["verdict"], "clear", "{noticed}");
}

/// The numbers under `key` in every one of some values.
fn numbers(values: &[Value], key: &str) -> Vec<f64> {
    values.iter().map(|v| v[key].as_f64().unwrap()).collect()
}

#[tokio::test]
async fn a_part_with_a_path_plays_every_round_another_way_and_without_a_gap() {
    let (app, id) = TestApp::singing().await;
    let asked = "mapping=field&rounds=3&path=0.100.100_1000.900.950";
    let part = app
        .get(&format!("/api/recordings/{id}/part?{asked}"))
        .await
        .worked();
    let (plays, through) = (&part["plays"], array(&part, "through"));
    let (rounds, arrangements) = (array(plays, "rounds"), array(plays, "arrangements"));
    assert_eq!((rounds.len(), arrangements.len(), through.len()), (3, 3, 3));
    let (starts, lasts) = (
        numbers(rounds, "startS"),
        numbers(arrangements, "durationS"),
    );
    // Livelier is quicker, so each is over sooner than the last.
    assert!(lasts.is_sorted_by(|a, b| a > b), "{lasts:?}");
    let whole = part["durationS"].as_f64().unwrap();
    let ends = starts[1..].iter().chain([&whole]);
    for ((start, lasts), end) in starts.iter().zip(&lasts).zip(ends) {
        assert!((start + lasts - end).abs() < 0.02, "{starts:?} {lasts:?}");
    }
    assert!((part["roundS"].as_f64().unwrap() - whole / 3.0).abs() < 0.01);
    for (looks, lasts) in through.iter().zip(&lasts) {
        let looks = looks.as_array().unwrap().iter();
        let looks: Vec<f64> = looks.map(|v| v.as_f64().unwrap()).collect();
        assert!(looks.is_sorted() && looks[0] == 0.0 && looks[looks.len() - 1] > 0.99);
        assert!((looks.len() as f64 * 0.25 - lasts).abs() < 0.6);
    }
}

#[tokio::test]
async fn a_part_with_a_path_goes_over_one_without_and_the_other_way_about() {
    let (app, id) = TestApp::singing().await;
    let path = "&path=0.100.100_1000.900.900";
    let asked = |first: &str, over: &str| {
        let over = format!("take={id}&returns=freely&mapping=notes{over}");
        let over: String = url::form_urlencoded::byte_serialize(over.as_bytes()).collect();
        format!("/api/recordings/{id}/part?mapping=tonnetz&rounds=3{first}&part={over}")
    };
    for asked in [asked("", path), asked(path, "")] {
        let part = app.get(&asked).await.worked();
        let plays = &part["plays"];
        let starts = numbers(array(plays, "rounds"), "startS");
        assert!(
            starts.len() > 1 && starts.is_sorted_by(|a, b| a < b),
            "{starts:?}"
        );
        assert!(starts[starts.len() - 1] < part["durationS"].as_f64().unwrap());
        // Each meets the first somewhere else, or is itself another.
        assert!(array(plays, "arrangements").len() > 1);
        assert!(sings(&part));
    }
}

#[tokio::test]
async fn a_path_is_kept_and_nonsense_for_one_is_refused() {
    let (app, id) = TestApp::singing().await;
    let path = "path=0.100.100_1000.900.900";
    let body = serde_json::json!({ "name": "A way", "settings": format!("mapping=field&{path}") });
    let kept = app
        .say("POST", &format!("/api/recordings/{id}/kept"), body)
        .await
        .worked();
    assert!(kept[0]["settings"].as_str().unwrap().contains(path));
    let reply = app
        .get(&format!("/api/recordings/{id}/part?path=sideways"))
        .await;
    assert_eq!(reply.status, StatusCode::BAD_REQUEST);
}

/// How far the strikes of a part are at most from a beat of so many seconds, as a share of a
/// sixteenth, each counted from the beginning of the piece.
fn off_the_beat(part: &Value, place_s: f64) -> f64 {
    let plays = &part["plays"];
    let arrangements = array(plays, "arrangements");
    let mut most = 0.0f64;
    let mut heard = 0;
    for round in array(plays, "rounds") {
        let strikes = array(
            &arrangements[round["plays"].as_u64().unwrap() as usize],
            "strikes",
        );
        for start_s in numbers(strikes, "startS") {
            let place = (round["startS"].as_f64().unwrap() + start_s) / place_s;
            most = most.max((place - place.round()).abs());
            heard += 1;
        }
    }
    assert!(heard > 10, "{heard} strikes");
    most
}

/// The sixteenth that the strikes of a part are all on, in seconds.
fn sixteenth(part: &Value) -> f64 {
    // From 70 beats a minute to 120, and the longest that fits: half of it would as well.
    let tried = (0..4000).map(|i| 0.125 + 0.000_022_5 * f64::from(i));
    let best = tried.map(|place_s| (off_the_beat(part, place_s), place_s));
    let (off, place_s) = best.min_by(|a, b| a.0.total_cmp(&b.0)).unwrap();
    assert!(off < 0.05, "{off} at {place_s}");
    place_s
}

#[tokio::test]
async fn every_part_that_keeps_a_beat_keeps_the_same() {
    let (app, id) = TestApp::singing().await;
    let over = |own: &str| -> String {
        let part = format!("take={id}&mapping=notes&beat=1{own}");
        url::form_urlencoded::byte_serialize(part.as_bytes()).collect()
    };
    let first = format!("/api/recordings/{id}/part?mapping=notes&beat=1&rounds=3");
    let first_part = app.get(&first).await.worked();
    let place_s = sixteenth(&first_part);
    let bars = first_part["roundS"].as_f64().unwrap() / (16.0 * place_s);
    assert!((bars - bars.round()).abs() < 0.02, "{bars} bars");
    // At another pace, from somewhere in a bar, in its own time, and on a path.
    for own in [
        "&pace=0.7",
        "&at=0.37",
        "&returns=freely&pace=1.3",
        "&returns=freely&path=0.200.200_1000.800.900",
    ] {
        let part = app.get(&format!("{first}&part={}", over(own))).await;
        let off = off_the_beat(&part.worked(), place_s);
        assert!(off < 0.1, "{own}: {off}");
    }
}

#[tokio::test]
async fn a_beat_stays_as_it_is_on_a_path_however_the_pace_changes() {
    let (app, id) = TestApp::singing().await;
    let asked = "mapping=notes&beat=1&rounds=3&path=0.100.100_1000.900.950";
    let part = app
        .get(&format!("/api/recordings/{id}/part?{asked}"))
        .await
        .worked();
    let place_s = sixteenth(&part);
    for round in array(&part["plays"], "rounds") {
        let bars = round["startS"].as_f64().unwrap() / (16.0 * place_s);
        assert!((bars - bars.round()).abs() < 0.05, "{bars} bars");
    }
}
