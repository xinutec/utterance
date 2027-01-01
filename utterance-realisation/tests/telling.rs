//! A recording told along with the music: in time, and still one voice. What is asked of the
//! page's own (`frontend/src/app/audio/telling.spec.ts`).

use std::f32::consts::TAU;

use utterance_realisation::perform::RENDER_RATE;
use utterance_realisation::telling::{Retold, Told};

const RATE: f32 = RENDER_RATE as f32;

/// Ways to go through four seconds: evenly, slower and quicker, and never the same for long.
type Way = (&'static str, f32, fn(f32) -> f32);
const WAYS: [Way; 6] = [
    ("as it is", 4.0, |at| at),
    ("a little quicker", 4.0 / 1.15, |at| 1.15 * at),
    ("a little slower", 4.0 / 0.85, |at| 0.85 * at),
    ("half as fast", 8.0, |at| at / 2.0),
    ("five times as slowly", 20.0, |at| at / 5.0),
    ("now this and now that", 4.0, |at| {
        at + 0.1 * (3.0 * at).sin()
    }),
];

/// Once through four seconds of a recording.
fn told(samples: Vec<f32>, lasts_s: f32, place: fn(f32) -> f32) -> Told {
    let looks = (lasts_s * 100.0) as usize;
    let at = |i: usize| lasts_s * i as f32 / looks as f32;
    Told {
        samples,
        gain: 1.0,
        rounds: vec![Retold {
            start_s: 0.0,
            lasts_s,
            through: (0..=looks)
                .map(|i| (place(at(i)) / 4.0).clamp(0.0, 1.0))
                .collect(),
        }],
    }
}

/// All of it, in pieces as uneven as anybody may ask for them.
fn heard(told: &Told, seconds: f32) -> Vec<f32> {
    let mut telling = told.telling();
    let mut out = Vec::new();
    let all = (seconds * RATE) as usize;
    for count in [1000, 7, 65_536].into_iter().cycle() {
        if out.len() >= all {
            break;
        }
        out.extend(telling.next(count.min(all - out.len())));
    }
    out
}

fn rms(samples: &[f32]) -> f32 {
    (samples.iter().map(|x| x * x).sum::<f32>() / samples.len() as f32).sqrt()
}

#[test]
fn it_is_where_it_should_be_at_every_moment() {
    // A tone that rises all the time, so that how high it is says where it is.
    let hz = |at: f32| 200.0 + 100.0 * at;
    let turns = |at: f32| 200.0 * at + 50.0 * at * at;
    let samples: Vec<f32> = (0..(4.0 * RATE) as usize)
        .map(|i| 0.5 * (TAU * turns(i as f32 / RATE).fract()).sin())
        .collect();
    for (name, lasts_s, place) in WAYS {
        let out = heard(&told(samples.clone(), lasts_s, place), lasts_s);
        let window = (0.1 * RATE) as usize;
        // But for the very end, where there may be nothing more to play.
        let all = out.len() / window - 1;
        for (k, some) in out.chunks_exact(window).enumerate().take(all).skip(1) {
            let ups = some
                .windows(2)
                .filter(|w| w[0] < 0.0 && w[1] >= 0.0)
                .count();
            let middle = (k as f32 + 0.5) * 0.1;
            let wanted = hz(place(middle));
            // One turn more or less is what can be counted in a tenth of a second.
            assert!(
                (ups as f32 * 10.0 - wanted).abs() < 16.0,
                "{name}: {} Hz and not {wanted} at {middle}",
                ups * 10
            );
        }
    }
}

#[test]
fn it_stays_one_voice_where_it_goes_on_from_elsewhere() {
    let hum: Vec<f32> = (0..(4.0 * RATE) as usize)
        .map(|i| {
            let turn = 110.0 * i as f32 / RATE;
            let part = |k: f32, more: f32| (TAU * (k * turn).fract() + more).sin();
            0.2 * (part(1.0, 0.0) + 0.6 * part(2.0, 1.0) + 0.4 * part(5.0, 2.0))
        })
        .collect();
    let (whole, turn) = (rms(&hum), (RATE / 110.0) as usize);
    for (name, lasts_s, place) in WAYS {
        let out = heard(&told(hum.clone(), lasts_s, place), lasts_s);
        let end = out.len() - 12 * turn;
        for i in (turn..end).step_by(turn) {
            let loud = rms(&out[i..i + 2 * turn]) / whole;
            assert!((0.85..1.15).contains(&loud), "{name}: {loud} at {i}");
        }
    }
}

#[test]
fn it_comes_round_with_its_part_and_rests_in_between() {
    let round = |start_s: f32| Retold {
        start_s,
        lasts_s: 1.0,
        through: vec![0.0, 1.0],
    };
    let told = Told {
        samples: vec![0.5; RATE as usize],
        gain: 0.5,
        rounds: vec![round(0.5), round(2.0)],
    };
    let out = heard(&told, 3.5);
    let at = |seconds: f32| out[(seconds * RATE) as usize];
    for (seconds, wanted) in [(0.2, 0.0), (1.0, 0.25), (1.8, 0.0), (2.5, 0.25), (3.3, 0.0)] {
        assert!(
            (at(seconds) - wanted).abs() < 1e-3,
            "{} at {seconds}",
            at(seconds)
        );
    }
}
