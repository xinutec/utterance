//! What the browser's performer is held to. It plays the same pieces, so the two have
//! to sound alike: `performed.json` holds a few small ones, with how loud and how
//! bright each stretch came out here, and `frontend/e2e/performance.spec.ts` plays the
//! same ones there.

mod common;

use common::*;
use serde_json::{Value, json};
use utterance_realisation::arrange::{Arrangement, Breath, Burst, Chorus, Line, Strike};
use utterance_realisation::perform::perform;
use utterance_realisation::piece::{Loop, Piece, Round};

const FILE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/performed.json");

/// Seconds between the points of every curve here.
const STEP_S: f32 = 0.02;
const DURATION_S: f32 = 2.0;

/// Levels are only told apart down to here.
const SILENCE_DB: f32 = -70.0;

/// A curve through these values, evenly spread.
fn curve(through: &[f32]) -> Vec<f32> {
    let points = (DURATION_S / STEP_S).round() as usize + 1;
    (0..points)
        .map(|i| {
            let place = i as f32 * (through.len() - 1) as f32 / (points - 1) as f32;
            let k = (place as usize).min(through.len() - 2);
            through[k] + (through[k + 1] - through[k]) * (place - k as f32)
        })
        .collect()
}

/// A dark wave, a middling one and a bright one, and nothing sounding.
fn blank_piece() -> Arrangement {
    // Roots and quotients, which every machine rounds alike.
    let wave = |of: fn(f32) -> f32| (1..=24).map(|k| 1.0 / of(k as f32)).collect();
    Arrangement {
        duration_s: DURATION_S,
        waves: vec![wave(|k| k * k * k), wave(|k| k * k.sqrt()), wave(f32::sqrt)],
        phases: (0..24).map(|k| (k * k % 7) as f32 / 7.0).collect(),
        chorus: None,
        strikes: Vec::new(),
        bursts: Vec::new(),
        dry: vec![1.0],
        wet: vec![0.0],
    }
}

/// Three voices: one gliding on the left, one swelling, one high on the right.
fn voices(dry: &[f32]) -> Arrangement {
    let line = |pan, hz: &[f32], gain: &[f32]| Line {
        pan,
        hz: curve(hz),
        gain: curve(gain),
    };
    Arrangement {
        dry: dry.to_vec(),
        chorus: Some(Chorus {
            step_s: STEP_S,
            colour: curve(&[0.0, 0.3, 1.0, 0.6]),
            lines: vec![
                line(-0.7, &[110.0, 110.0, 165.0, 165.0], &[0.0, 0.2, 0.2, 0.0]),
                line(0.2, &[277.0, 277.0], &[0.0, 0.05, 0.2, 0.0]),
                line(0.9, &[1760.0, 1500.0], &[0.0, 0.05, 0.05, 0.05, 0.0]),
            ],
            breath: None,
        }),
        ..blank_piece()
    }
}

fn bells() -> Arrangement {
    let strike = |start_s, ring_s, hz, pan, colour| Strike {
        start_s,
        ring_s,
        hz,
        gain: 0.2,
        pan,
        colour,
    };
    Arrangement {
        strikes: vec![
            strike(0.1, 2.5, 220.0, -0.6, [0.9, 0.2]),
            strike(0.5, 0.4, 930.0, 0.8, [0.5, 0.0]),
            strike(1.0, 0.8, 1410.0, 0.0, [1.0, 1.0]),
        ],
        ..blank_piece()
    }
}

fn consonants() -> Arrangement {
    let burst = |start_s, duration_s, hz, q, pan| Burst {
        start_s,
        duration_s,
        hz,
        q,
        gain: 0.5,
        pan,
    };
    Arrangement {
        bursts: vec![
            burst(0.0, 0.4, 6000.0, 1.5, -0.4),
            burst(0.6, 0.4, 2500.0, 0.7, 0.4),
            // Over before a slow fade would have let it speak.
            burst(1.2, 0.05, 5000.0, 1.0, 0.0),
            burst(1.6, 0.4, 900.0, 3.0, 0.0),
        ],
        ..blank_piece()
    }
}

fn breath() -> Arrangement {
    Arrangement {
        chorus: Some(Chorus {
            step_s: STEP_S,
            colour: curve(&[0.0, 0.0]),
            lines: Vec::new(),
            breath: Some(Breath {
                hz: curve(&[700.0, 700.0, 2800.0, 2800.0]),
                q: 0.8,
                gain: curve(&[0.0, 0.6, 0.6, 0.0]),
            }),
        }),
        ..blank_piece()
    }
}

/// Voices that come round without a pause, and over them bells that come back a little
/// later each time, to play something else.
fn parts() -> Piece {
    let part = |arrangements, rounds: &[(f32, usize)], gain| {
        let rounds = rounds.iter();
        let rounds = rounds.map(|&(start_s, plays)| Round { start_s, plays });
        let rounds = rounds.collect();
        (
            Loop {
                arrangements,
                rounds,
            },
            gain,
        )
    };
    let other = Arrangement {
        strikes: vec![Strike {
            start_s: 0.2,
            ring_s: 1.6,
            hz: 660.0,
            gain: 0.2,
            pan: 0.5,
            colour: [0.4, 0.1],
        }],
        ..blank_piece()
    };
    Piece {
        duration_s: 6.0,
        parts: vec![
            part(vec![voices(&[1.0])], &[(0.0, 0), (2.0, 0), (4.0, 0)], 0.8),
            // The last of them is still sounding when the piece is over.
            part(vec![bells(), other], &[(0.5, 0), (2.9, 1), (5.3, 0)], 0.6),
        ],
    }
}

/// How loud each ear was in every stretch of `window_s`, and how loud its changes
/// from sample to sample: the second follows the first and rises with brightness.
fn heard(piece: &Piece, window_s: f32) -> Vec<[f32; 4]> {
    let sound = perform(piece, piece.duration_s);
    let measured = |x: &[f32]| {
        let steps: Vec<f32> = x.windows(2).map(|w| w[1] - w[0]).collect();
        [x, &steps].map(|x| {
            let power = x.iter().map(|s| s * s).sum::<f32>() / x.len() as f32;
            // To a tenth: finer than anything is compared, and a file fit to read.
            (db(power.sqrt()).max(SILENCE_DB) * 10.0).round() / 10.0
        })
    };
    let window = sample(window_s);
    sound
        .left
        .chunks_exact(window)
        .zip(sound.right.chunks_exact(window))
        .map(|(left, right)| {
            let ([a, b], [c, d]) = (measured(left), measured(right));
            [a, b, c, d]
        })
        .collect()
}

/// Every scene, with how closely two performances of it have to agree. For tones, the
/// least an ear would notice: the two leave out the harmonics too high to play a
/// little differently. For noise twice that, as it is never the same twice.
fn scenes() -> Vec<Value> {
    let scene = |name: &str, window_s: f32, within_db: f32, piece: &Piece| {
        let parts = piece.parts.iter();
        let parts = parts.map(|(plays, gain)| json!({ "plays": plays, "gain": gain }));
        json!({
            "name": name,
            "windowS": window_s,
            "withinDb": within_db,
            "durationS": piece.duration_s,
            "parts": parts.collect::<Vec<_>>(),
            "heard": heard(piece, window_s),
        })
    };
    vec![
        scene("voices", 0.05, 1.0, &voices(&[1.0]).into()),
        scene("voices too loud to fit", 0.05, 1.0, &voices(&[6.0]).into()),
        scene(
            "voices levelled on the way",
            0.05,
            1.0,
            &voices(&[1.0, 0.1, 0.8]).into(),
        ),
        scene("bells", 0.05, 1.0, &bells().into()),
        scene("consonants", 0.2, 2.0, &consonants().into()),
        scene("breath", 0.2, 2.0, &breath().into()),
        scene("parts", 0.05, 1.0, &parts()),
    ]
}

/// Whether two scenes were heard alike, but for a last digit that depends on whose
/// sine it was made with.
fn alike(was: &Value, now: &Value) -> bool {
    let levels = |scene: &Value| -> Vec<f64> {
        let windows = scene["heard"].as_array().into_iter().flatten();
        windows
            .flat_map(|w| w.as_array().into_iter().flatten())
            .filter_map(Value::as_f64)
            .collect()
    };
    let (a, b) = (levels(was), levels(now));
    was["parts"] == now["parts"]
        && a.len() == b.len()
        && a.iter().zip(&b).all(|(a, b)| (a - b).abs() < 0.15)
}

#[test]
fn the_browser_is_held_to_what_is_played_here() {
    let now = scenes();
    if std::env::var_os("BLESS").is_some() {
        let written = json!({ "writtenBy": file!(), "scenes": now });
        std::fs::write(FILE, format!("{written}\n")).expect("written");
    }
    let file = std::fs::read_to_string(FILE).expect("performed.json");
    let file: Value = serde_json::from_str(&file).expect("JSON");
    let was = file["scenes"].as_array().expect("scenes");
    // Through text and back, as the file has been.
    let now: Vec<Value> = now
        .iter()
        .map(|scene| serde_json::from_str(&scene.to_string()).expect("JSON"))
        .collect();
    let changed: Vec<&Value> = now
        .iter()
        .enumerate()
        .filter(|(i, scene)| !was.get(*i).is_some_and(|was| alike(was, scene)))
        .map(|(_, scene)| &scene["name"])
        .collect();
    assert!(
        changed.is_empty() && was.len() == now.len(),
        "{changed:?} changed: BLESS=1 cargo test -p utterance-realisation --test performed \
         writes it down, and then the browser's performance has to follow"
    );
}
