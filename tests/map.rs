//! The map, by ear: that right is brighter and up is livelier. And what the page's own
//! copy of it is held to.

mod common;

use serde::Serialize;
use serde_json::{Value, json};
use utterance_hearing::audio::Audio;
use utterance_hearing::compare::{Difference, Heard, compare, listen};
use utterance_hearing::quality::Quality;
use utterance_mapping::map::{Landmark, Place, SHEETS, Sheets, place, sound};
use utterance_mapping::mapping::Mapping::{self, Field, Notes, Tonnetz};
use utterance_mapping::mapping::score;
use utterance_mapping::moods::MOODS;
use utterance_mapping::params::{KNOBS, Knob, Params};
use utterance_realisation::arrange::arrange;
use utterance_realisation::perform::{RENDER_RATE, perform};
use utterance_realisation::piece::Piece;

/// Every way of playing that has a map.
const PLAYED: [&[Mapping]; 4] = [&[Field], &[Tonnetz], &[Notes], &[Tonnetz, Notes]];

fn landmarks() -> Vec<Landmark> {
    let moods = MOODS.iter();
    moods
        .map(|mood| Landmark {
            mappings: mood.mappings.to_vec(),
            params: mood.params(),
        })
        .collect()
}

/// To the ear, right is brighter and up is livelier, wherever on the map one starts.
fn goes_along_with_the_ear(mappings: &[Mapping]) {
    let (vp, voice) = common::speaking();
    let marks = landmarks();
    let hear = |at: Place| -> Heard {
        let knobs = sound(at, mappings, &marks).into_iter();
        let params = knobs.fold(Params::default(), |p, (knob, to)| p.with(knob, to as f32));
        let piece: Piece = arrange(&score(mappings, &vp, &voice, params)).into();
        // As much of it as goes by in the same time, however slow it is.
        let seconds = 6.0;
        let sound = perform(&piece.excerpt(1.0, seconds), seconds);
        listen(&Audio {
            rate: RENDER_RATE,
            channels: vec![sound.left, sound.right],
        })
    };
    let steps = |d: &Difference, quality: Quality| {
        let changes = d.changes.iter();
        changes
            .filter(|c| c.quality == quality)
            .map(|c| c.steps)
            .sum::<f32>()
    };
    for across in [0.3, 0.7] {
        let right = compare(&hear([0.1, across]), &hear([0.9, across]));
        assert!(
            steps(&right, Quality::Brightness) > 2.0,
            "to the right at {across}: {}",
            right.sentence()
        );
        let up = compare(&hear([across, 0.1]), &hear([across, 0.9]));
        assert!(
            steps(&up, Quality::Wobble) > 3.0,
            "upward at {across}: {}",
            up.sentence()
        );
    }
}

#[test]
fn the_map_of_flow_goes_along_with_the_ear() {
    goes_along_with_the_ear(&[Field]);
}

#[test]
fn the_map_of_chords_goes_along_with_the_ear() {
    goes_along_with_the_ear(&[Tonnetz]);
}

#[test]
fn the_map_of_bells_goes_along_with_the_ear() {
    goes_along_with_the_ear(&[Notes]);
}

#[test]
fn the_map_of_chords_and_bells_goes_along_with_the_ear() {
    goes_along_with_the_ear(&[Tonnetz, Notes]);
}

const FILE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/map.json");

/// What the page's own map is held to: the table, and what this one makes of some places.
///
/// The table is written as the server writes it, 0.2 for 0.2. A [`Value`] would hold the
/// nearest `f32`, which is another number to a page.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Held {
    written_by: &'static str,
    sheets: Sheets,
    knobs: &'static [Knob],
    moods: Vec<Value>,
    places: Vec<Value>,
    sounds: Vec<Value>,
}

fn written() -> Held {
    let named = |mappings: &[Mapping]| -> String {
        mappings
            .iter()
            .map(|m| m.name())
            .collect::<Vec<_>>()
            .join(",")
    };
    let marks = landmarks();
    let own = Landmark {
        mappings: vec![Field],
        params: Params {
            voices: 9,
            tone: 0.65,
            pace: 0.7,
            ..Params::default()
        },
    };
    let theirs: Vec<Landmark> = marks.iter().cloned().chain([own.clone()]).collect();
    let sounds = |marks: &[Landmark], own: &str| -> Vec<Value> {
        let places = [
            [0.1, 0.1],
            [0.15, 0.9],
            [0.5, 0.45],
            [0.66, 0.31],
            [0.95, 0.05],
            [0.9, 0.95],
        ];
        PLAYED
            .iter()
            .flat_map(|mappings| places.map(|at| (*mappings, at)))
            .map(|(mappings, at)| {
                let knobs = sound(at, mappings, marks);
                let knobs: serde_json::Map<String, Value> = knobs
                    .iter()
                    .map(|(knob, value)| (knob.name().to_string(), json!(value)))
                    .collect();
                json!({ "mapping": named(mappings), "own": own, "at": at, "knobs": knobs })
            })
            .collect()
    };
    let placed = |mark: &Landmark, settings: String| {
        let at = place(&mark.mappings, &mark.params);
        json!({ "settings": settings, "at": at.map(|x| (x * 1e6).round() / 1e6) })
    };
    let settings = "mapping=field&voices=9&tone=0.65&pace=0.7";
    let both = [sounds(&marks, ""), sounds(&theirs, settings)].concat();
    Held {
        written_by: file!(),
        sheets: SHEETS,
        knobs: KNOBS,
        moods: MOODS
            .iter()
            .map(|m| json!({ "name": m.name, "about": m.about, "settings": m.settings() }))
            .collect(),
        places: MOODS
            .iter()
            .zip(&marks)
            .map(|(mood, mark)| placed(mark, mood.settings()))
            .chain([placed(&own, settings.to_string())])
            .collect(),
        sounds: both,
    }
}

#[test]
fn the_page_is_held_to_this_map() {
    let now = serde_json::to_string(&written()).expect("JSON");
    if std::env::var_os("BLESS").is_some() {
        std::fs::write(FILE, format!("{now}\n")).expect("written");
    }
    let file: Value =
        serde_json::from_str(&std::fs::read_to_string(FILE).expect("map.json")).expect("JSON");
    let now: Value = serde_json::from_str(&now).expect("JSON");
    assert!(
        file == now,
        "the map has changed: BLESS=1 cargo test --test map"
    );
}
