//! The voice as streams: what is carried across a gap, what is smoothed, and what
//! each is measured against.

mod common;

use common::*;
use utterance_analysis::voiceprint::Voiceprint;
use utterance_mapping::course::Course;
use utterance_mapping::params::Params;
use utterance_mapping::streams::{Streams, smooth};

fn read(vp: &Voiceprint, params: Params) -> Streams {
    Streams::read(vp, &voice(), &Course::steady(params))
}

/// A take whose high band is noisy in the middle and clear elsewhere, while the
/// whole voice stays periodic: a breathy stretch the pitch tracker cannot see.
fn breathy_middle() -> Voiceprint {
    let mut vp = take(4 * SECOND);
    vp.pitch.high_band_aperiodicity = (0..400)
        .map(|i| Some(if (200..300).contains(&i) { 0.9 } else { 0.1 }))
        .collect();
    vp
}

#[test]
fn a_moving_average_is_the_mean_around_each_frame() {
    let values: Vec<f32> = (0..500).map(|i| ((i * 37) % 101) as f32).collect();
    for window in [1usize, 2, 9, 200, 900] {
        for (i, got) in smooth(&values, window).iter().enumerate() {
            let half = if window > 1 { window / 2 } else { 0 };
            let around = &values[i.saturating_sub(half)..(i + half + 1).min(500)];
            let mean = around.iter().sum::<f32>() / around.len() as f32;
            assert!((got - mean).abs() < 1e-3, "window {window} at {i}");
        }
    }
    assert!(smooth(&[], 5).is_empty());
}

#[test]
fn smoothing_takes_the_syllables_and_leaves_the_phrases() {
    // Four swells a second, inside one long one.
    let mut vp = take(16 * SECOND);
    for i in 0..16 * SECOND {
        let turn = |hz: f32| (std::f32::consts::TAU * hz * i as f32 / 100.0).sin();
        vp.rms_db[i] = -20.0 + 8.0 * turn(4.0) + 8.0 * turn(0.0625);
    }
    let swing = |params: Params, from: usize, to: usize| {
        let level = &read(&vp, params).level[from..to];
        level.iter().copied().fold(0.0, f32::max)
            - level.iter().copied().fold(f32::INFINITY, f32::min)
    };
    let smooth = Params {
        smooth: 1.0,
        ..direct()
    };
    assert!(swing(smooth, 400, 450) < 0.2 * swing(direct(), 400, 450));
    assert!(swing(smooth, 200, 1400) > 0.4 * swing(direct(), 200, 1400));
}

#[test]
fn air_brings_out_breath_that_only_the_high_band_shows() {
    let vp = breathy_middle();
    let with = |air: f32| read(&vp, Params { air, ..direct() }).breath;
    let (off, on) = (with(0.0), with(1.0));
    assert_eq!(off[250], off[50]);
    assert!(on[250] > off[250] && on[250] > on[50]);
}

#[test]
fn air_never_takes_breath_away() {
    // A consonant: aperiodic everywhere, so there is no period to measure the
    // band at.
    let mut vp = take(4 * SECOND);
    hiss(&mut vp, 200..300, 5000.0, 0.8);
    vp.pitch.aperiodicity[200..300].fill(0.9);
    vp.pitch.high_band_aperiodicity = vp.pitch.hz.iter().map(|h| h.map(|_| 0.0)).collect();
    let with = |air: f32| read(&vp, Params { air, ..direct() }).breath;
    for (more, less) in with(1.0).iter().zip(with(0.0)) {
        assert!(*more >= less);
    }
}

#[test]
fn brightness_leans_the_colour_without_leaving_the_speakers_range() {
    let mut vp = take(4 * SECOND);
    vp.texture.centroid_hz[200..].fill(2000.0);
    let with = |tone: f32| read(&vp, Params { tone, ..direct() }).colour;
    let (dark, own, bright) = (with(-0.5), with(0.0), with(0.5));
    for i in [100, 300] {
        assert!(dark[i] < own[i] && own[i] < bright[i]);
        assert!(dark[i] >= 0.0 && bright[i] <= 1.0);
    }
    // Leaned halfway, the voice still moves it.
    assert!(bright[300] > bright[100]);
    assert!(with(1.0).iter().all(|c| (c - 1.0).abs() < 1e-6));
    assert!(with(-1.0).iter().all(|c| c.abs() < 1e-6));
}
