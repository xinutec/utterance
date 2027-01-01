//! The consonants: where the speaker made noise, and only there.

mod common;

use common::*;
use utterance_analysis::voiceprint::Voiceprint;
use utterance_mapping::consonants::compose;
use utterance_mapping::score::NoiseEvent;

fn noise(vp: &Voiceprint, loudness: f32) -> Vec<NoiseEvent> {
    compose(vp, |_| loudness)
}

/// Two seconds of vowel with one stretch of noise in it.
fn with_hiss(frames: std::ops::Range<usize>, centroid_hz: f32, flatness: f32) -> Voiceprint {
    let mut vp = take(2 * SECOND);
    hiss(&mut vp, frames, centroid_hz, flatness);
    vp
}

#[test]
fn a_consonant_sounds_when_and_where_it_was_made() {
    let noise = noise(&with_hiss(40..60, 7000.0, 0.8), 1.0);
    assert_eq!(noise.len(), 1);
    assert!((noise[0].start_s - 0.4).abs() < 1e-5);
    assert!((noise[0].duration_s - 0.2).abs() < 1e-5);
    assert!((noise[0].centre_hz - 7000.0).abs() < 1.0);
}

#[test]
fn a_flatter_consonant_gets_a_wider_band() {
    // Flatness decides whistle or air.
    let width = |flatness| noise(&with_hiss(40..60, 5000.0, flatness), 1.0)[0].bandwidth_hz;
    assert!(width(0.95) > 2.0 * width(0.25));
}

#[test]
fn vowels_silence_and_stray_frames_are_not_consonants() {
    assert!(noise(&take(SECOND), 1.0).is_empty(), "a vowel");
    // Stray frames at the edges of voicing would sound as clicks.
    assert!(
        noise(&with_hiss(50..51, 6000.0, 0.9), 1.0).is_empty(),
        "a frame"
    );
    // Silence is as flat as a fricative.
    let mut quiet = with_hiss(60..160, 4000.0, 0.9);
    quiet.rms_db[60..160].fill(-70.0);
    assert!(noise(&quiet, 1.0).is_empty(), "silence");
}

#[test]
fn consonants_keep_the_timing_they_were_spoken_with() {
    let mut vp = take(3 * SECOND);
    for k in 0..5 {
        hiss(&mut vp, 40 + k * 40..50 + k * 40, 6000.0, 0.8);
    }
    let starts: Vec<f32> = noise(&vp, 1.0)
        .iter()
        .map(|n| (n.start_s * 100.0).round())
        .collect();
    assert_eq!(starts, [40.0, 80.0, 120.0, 160.0, 200.0]);
}

#[test]
fn how_loud_they_are_is_the_knobs_to_say() {
    let vp = with_hiss(40..60, 7000.0, 0.8);
    assert!((noise(&vp, 2.0)[0].amplitude - 2.0 * noise(&vp, 1.0)[0].amplitude).abs() < 1e-6);
    assert!(noise(&vp, 0.0).is_empty());
}
