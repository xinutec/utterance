//! A piece on a path, by ear: at every moment it sounds as its place on the map does.

mod common;

use common::TestApp;
use utterance::piece::{LOOK_S, Making, Played};
use utterance::settings::Settings;
use utterance::store::Store;
use utterance::voice::calibrate;
use utterance_hearing::audio::Audio;
use utterance_hearing::compare::{Heard, compare, listen};
use utterance_hearing::quality::Quality;
use utterance_mapping::voice::Voice;
use utterance_realisation::arrange::{Arrangement, at_share};
use utterance_realisation::perform::{RENDER_RATE, perform};

/// As much as is heard at a time.
const SECONDS: f32 = 3.0;

/// How loud a part is at a moment of an arrangement, and how much of that is room.
fn level(plays: &Arrangement, at_s: f32) -> [f32; 2] {
    let [dry, wet] = [&plays.dry, &plays.wet].map(|c| at_share(c, at_s / plays.duration_s));
    [20.0 * dry.log10(), wet / dry]
}

/// When so many rounds of a piece have gone by.
fn moment(played: &Played, rounds: f32) -> f32 {
    let round = &played.plays.rounds[rounds as usize];
    let looks = &played.through[round.plays];
    let after = looks.iter().position(|share| *share > rounds.fract());
    let after = after.expect("a moment of the take").max(1);
    let (from, to) = (looks[after - 1], looks[after]);
    let between = (rounds.fract() - from) / (to - from);
    round.start_s + (after as f32 - 1.0 + between) * LOOK_S
}

/// A piece at a moment of it.
struct There {
    heard: Heard,
    level: [f32; 2],
}

/// What there is to hear of some settings when so many rounds have gone by.
fn there(store: &Store, voice: &Voice, id: &str, query: &str, rounds: f32) -> There {
    let settings = Settings::read(query).expect("settings");
    let making = Making::of(id, &settings, voice, store).expect("a piece");
    let played = making.first();
    let at_s = moment(&played, rounds);
    let round = &played.plays.rounds[rounds as usize];
    let plays = &played.plays.arrangements[round.plays];
    let piece = making.whole().expect("a piece");
    let some = piece.excerpt(at_s - SECONDS / 2.0, SECONDS);
    let sound = perform(&some, SECONDS);
    There {
        level: level(plays, at_s - round.start_s),
        heard: listen(&Audio {
            rate: RENDER_RATE,
            channels: vec![sound.left, sound.right],
        }),
    }
}

/// At every moment of a path across the whole map, it is as loud as somebody has it who
/// stays at that place, and in the same room.
async fn sounds_as_its_places_do(mapping: &str) {
    let (app, id) = TestApp::singing().await;
    let store = app.store();
    let voice = calibrate(&store, None).expect("a voice").voice;
    // From a cathedral to embers: the one is ten decibels louder by nature, and the other
    // hardly in a room at all.
    let (from, to) = ([700.0, 100.0], [130.0, 800.0]);
    let way = format!("0.{}.{}_1000.{}.{}", from[0], from[1], to[0], to[1]);
    for (rounds, when) in [(1.0, 0.15), (1.0, 0.85), (3.0, 0.25), (3.0, 0.6)] {
        let gone: f32 = when * rounds;
        let asked = |path: &str| format!("mapping={mapping}&rounds={rounds}&path={path}");
        let [right, up] = [0, 1].map(|i| (from[i] + (to[i] - from[i]) * when).round());
        let moving = there(&store, &voice, &id, &asked(&way), gone);
        // The same moment of the take, by somebody who stays there.
        let here = asked(&format!("0.{right}.{up}"));
        let still = there(&store, &voice, &id, &here, gone.fract());

        let about = format!("{mapping}, {when} of the way through {rounds} rounds");
        let [[loud, room], [other, others]] = [moving.level, still.level];
        assert!((loud - other).abs() < 2.0, "{about}: {loud} and {other} dB");
        assert!(
            (room - others).abs() < 0.05,
            "{about}: room {room} and {others}"
        );
        let difference = compare(&still.heard, &moving.heard);
        let changes = difference.changes.iter();
        let louder = changes.filter(|c| c.quality == Quality::Loudness);
        let steps: f32 = louder.map(|c| c.steps).sum();
        assert!(steps.abs() < 1.0, "{about}: {}", difference.sentence());
    }
}

#[tokio::test]
async fn chords_on_a_path_sound_as_its_places_do() {
    sounds_as_its_places_do("tonnetz").await;
}

#[tokio::test]
async fn flow_on_a_path_sounds_as_its_places_do() {
    sounds_as_its_places_do("field").await;
}

#[tokio::test]
async fn bells_on_a_path_sound_as_its_places_do() {
    sounds_as_its_places_do("notes").await;
}
