//! The continuous field, checked against the rules it says it follows.
//!
//! What these can establish is that every stream reaches the output and moves
//! the right thing. That the result is musical, they cannot say.

use utterance_analysis::partials::{Partial, Partials};
use utterance_analysis::speaker::{Brightness, Span, VowelSpace};
use utterance_analysis::texture::Texture;
use utterance_analysis::voiceprint::{Events, Formants, FrameGrid, Pitch, Source, Voiceprint};
use utterance_mapping::field::{self, VOICES};
use utterance_mapping::params::Params;
use utterance_mapping::score::Field;
use utterance_mapping::voice::Voice;

/// The field with every knob where it starts.
fn compose(vp: &Voiceprint, voice: &Voice) -> Option<Field> {
    field::compose(vp, voice, Params::default())
}

fn space() -> VowelSpace {
    VowelSpace::new(300.0, 800.0, 900.0, 2400.0).unwrap()
}

/// The speaker's tone brightness range, wide enough for a fixture to move in.
fn brightness() -> Option<Brightness> {
    Brightness::new(300.0, 3000.0)
}

fn calibration() -> Partials {
    Partials {
        frames_used: 500,
        f0_hz: Some(120.0),
        partials: (1..=16)
            .map(|k| Partial {
                number: k,
                ratio: k as f32,
                amplitude: 0.9f32.powi(k as i32),
                presence: 1.0,
            })
            .collect(),
    }
}

fn voice() -> Voice {
    let p = calibration();
    Voice::from_calibration(
        &p,
        &[&p],
        2.0,
        space(),
        brightness(),
        120.0,
        Params::default().density,
    )
    .expect("a voice")
}

/// A take whose every per-frame series can be set independently.
fn take(frames: usize) -> Voiceprint {
    Voiceprint {
        schema_version: 7,
        source: Source {
            sample_rate_hz: 16_000,
            channels: 1,
            duration_s: frames as f32 / 100.0,
            peak: 0.5,
            clipped_fraction: 0.0,
        },
        frame: FrameGrid {
            analysis_rate_hz: 16_000,
            hop_s: 0.01,
            count: frames,
        },
        pitch: Pitch {
            hz: vec![Some(120.0); frames],
            aperiodicity: vec![0.05; frames],
            high_band_aperiodicity: vec![None; frames],
        },
        formants: Formants {
            f1: vec![Some(550.0); frames],
            f2: vec![Some(1650.0); frames],
            f3: vec![None; frames],
        },
        rms_db: vec![-6.0; frames],
        events: Events {
            flux: vec![0.0; frames],
            onset_frames: Vec::new(),
            onset_times_s: Vec::new(),
        },
        partials: Partials {
            frames_used: 0,
            f0_hz: None,
            partials: Vec::new(),
        },
        texture: Texture {
            centroid_hz: vec![500.0; frames],
            flatness: vec![0.01; frames],
            tilt_db_per_octave: vec![-9.0; frames],
        },
    }
}

#[test]
fn every_frame_of_the_take_reaches_the_field() {
    // The whole point: nothing is quantised into events, so the field is exactly
    // as long as the measurement is.
    let vp = take(500);
    let f = compose(&vp, &voice()).expect("a field");
    assert_eq!(f.frames(), 500);
    assert_eq!(f.voice_count(), VOICES);
    for v in &f.voices {
        assert_eq!(v.len(), 500);
    }
}

#[test]
fn several_voices_sound_at_once() {
    // Where the note mapping had one pitch at a time, this must have a chord.
    let vp = take(300);
    let f = compose(&vp, &voice()).unwrap();
    let audible = (0..VOICES).filter(|&v| f.gains[v][150] > 0.0).count();
    assert!(
        audible >= 3,
        "only {audible} voices audible in a loud passage"
    );

    let pitches: Vec<f32> = (0..audible).map(|v| f.voices[v][150]).collect();
    for pair in pitches.windows(2) {
        assert!(
            pair[1] > pair[0],
            "voices are not stacked upward: {pitches:?}"
        );
    }
}

#[test]
fn the_field_never_stops() {
    // A field that falls silent is a sequence of events again, and the silences
    // in speech are part of its shape rather than gaps in it.
    let mut vp = take(300);
    for slot in vp.rms_db.iter_mut().take(200).skip(100) {
        *slot = -90.0;
    }
    let f = compose(&vp, &voice()).unwrap();
    assert!(
        f.gains[0][150] > 0.0,
        "the field went silent during a pause"
    );
}

#[test]
fn a_quiet_passage_is_thinner_than_a_loud_one() {
    // Loudness has to change the texture, not only the level — otherwise the
    // dynamics are a volume knob rather than something musical.
    let mut vp = take(400);
    for slot in vp.rms_db.iter_mut().take(300).skip(200) {
        *slot = -30.0;
    }
    let f = compose(&vp, &voice()).unwrap();
    let audible_at = |i: usize| (0..VOICES).filter(|&v| f.gains[v][i] > 0.01).count();
    assert!(
        audible_at(250) < audible_at(100),
        "quiet passage had {} voices against {} in the loud one",
        audible_at(250),
        audible_at(100)
    );
}

#[test]
fn his_prosody_transposes_the_whole_field() {
    // The speaker's pitch reaches the field as a slow transposition.
    let mut low = take(600);
    let mut high = take(600);
    high.pitch.hz.fill(Some(200.0));
    low.pitch.hz.fill(Some(100.0));

    let v = voice();
    let a = compose(&low, &v).unwrap().voices[0][300];
    let b = compose(&high, &v).unwrap().voices[0][300];
    assert!(
        b > a * 1.05,
        "a higher voice did not lift the field: {a} then {b}"
    );
}

#[test]
fn the_vowel_walks_the_root_through_the_scale() {
    let mut back = take(600);
    let mut fronted = take(600);
    fronted.formants.f2.fill(Some(2350.0));
    back.formants.f2.fill(Some(950.0));

    let v = voice();
    let a = compose(&back, &v).unwrap().voices[0][300];
    let b = compose(&fronted, &v).unwrap().voices[0][300];
    assert!(b > a * 1.2, "frontness did not move the root: {a} then {b}");
}

#[test]
fn a_vowel_that_drops_out_holds_its_position() {
    // A held vowel is still that vowel while a consonant interrupts it. Falling
    // back to the middle of the space would make every consonant a lurch.
    let mut vp = take(400);
    vp.formants.f2.fill(Some(2350.0));
    for i in 200..240 {
        vp.formants.f1[i] = None;
        vp.formants.f2[i] = None;
    }
    let f = compose(&vp, &voice()).unwrap();
    let ratio = f.voices[0][220] / f.voices[0][150];
    assert!(
        (ratio - 1.0).abs() < 0.05,
        "the field moved by {ratio:.2}x across a gap in the formant track"
    );
}

#[test]
fn refuses_a_take_it_cannot_place_voices_in() {
    let vp = take(0);
    assert!(compose(&vp, &voice()).is_none());
}

#[test]
fn is_a_pure_function_of_its_input() {
    let vp = take(300);
    let v = voice();
    assert_eq!(compose(&vp, &v), compose(&vp, &v));
}

#[test]
fn colour_follows_measured_brightness_rather_than_the_vowel() {
    // Colour must not be the same normalised F2 that walks the root, or the
    // timbre could only change when the harmony did. A voice can hold one vowel
    // and change tone completely — murmured against pressed — and the field has
    // to hear that.
    let mut vp = take(400);
    for slot in vp.texture.centroid_hz.iter_mut().skip(200) {
        *slot = 2400.0;
    }

    let f = compose(&vp, &voice()).unwrap();
    assert!(
        f.colour[350] > f.colour[50] + 0.2,
        "a tone that got much brighter moved the colour from {} to {}",
        f.colour[50],
        f.colour[350]
    );
}

#[test]
fn the_vowel_alone_does_not_move_the_colour() {
    // The other half of the same claim: articulation must not stand in for
    // tone. Same brightness throughout, the vowel swept right across the
    // speaker's space.
    let mut vp = take(400);
    for slot in vp.formants.f1.iter_mut().skip(200) {
        *slot = Some(780.0);
    }
    for slot in vp.formants.f2.iter_mut().skip(200) {
        *slot = Some(2350.0);
    }

    let f = compose(&vp, &voice()).unwrap();
    assert!(
        (f.colour[350] - f.colour[50]).abs() < 0.01,
        "the vowel moved the colour from {} to {}",
        f.colour[50],
        f.colour[350]
    );
    // ...while genuinely moving the harmony, or the fixture proves nothing.
    assert!(
        f.voices[0][350] != f.voices[0][50],
        "the fixture did not actually change the vowel"
    );
}

#[test]
fn a_consonant_does_not_flash_the_colour_white() {
    // Unvoiced frames are several times brighter than any sustained tone. Read
    // straight through, every `s` would whiten the whole field for a frame or
    // two — and the consonants are already sounded as themselves by the noise
    // layer, so this would be hearing them twice.
    let mut vp = take(400);
    for i in 200..210 {
        vp.pitch.hz[i] = None;
        vp.texture.centroid_hz[i] = 6000.0;
    }

    let f = compose(&vp, &voice()).unwrap();
    assert!(
        (f.colour[205] - f.colour[50]).abs() < 0.05,
        "a fricative moved the tone colour from {} to {}",
        f.colour[50],
        f.colour[205]
    );
}

#[test]
fn without_a_measured_range_the_colour_holds_still() {
    // No brightness measurement is an absence of information. Substituting
    // another stream for it would weld two streams together, so the honest
    // answer is a colour that does not move.
    let p = calibration();
    let voice = Voice::from_calibration(
        &p,
        &[&p],
        2.0,
        space(),
        None,
        120.0,
        Params::default().density,
    )
    .unwrap();

    let mut vp = take(400);
    for slot in vp.texture.centroid_hz.iter_mut().skip(200) {
        *slot = 2400.0;
    }

    let f = compose(&vp, &voice).unwrap();
    assert_eq!(f.colour[350], f.colour[50]);
}

/// A voice whose speaker has a measured third-formant range.
fn voice_with_depth() -> Voice {
    let p = calibration();
    let space = space().with_f3(Span::new(2000.0, 3200.0));
    Voice::from_calibration(
        &p,
        &[&p],
        2.0,
        space,
        brightness(),
        120.0,
        Params::default().density,
    )
    .expect("a voice")
}

#[test]
fn the_third_formant_opens_and_clusters_the_chord() {
    // The dimension the vowel chart cannot see. Two takes with identical F1 and
    // F2 — the same vowel throughout, by every measure the chart has — differing
    // only in the mouth shape behind it.
    let mut rounded = take(300);
    rounded.formants.f3.fill(Some(2100.0));
    let mut spread = take(300);
    spread.formants.f3.fill(Some(3100.0));

    let voice = voice_with_depth();
    let a = compose(&rounded, &voice).unwrap();
    let b = compose(&spread, &voice).unwrap();

    let top = VOICES - 1;
    assert!(
        b.voices[top][150] > a.voices[top][150],
        "a spread mouth did not open the chord: top voice {} against {}",
        b.voices[top][150],
        a.voices[top][150]
    );
    // The root is the anchor and must not move, or this is a transposition
    // wearing a voicing's clothes.
    assert_eq!(a.voices[0][150], b.voices[0][150]);
}

#[test]
fn voicing_at_zero_ignores_the_third_formant() {
    let mut rounded = take(300);
    rounded.formants.f3.fill(Some(2100.0));
    let mut spread = take(300);
    spread.formants.f3.fill(Some(3100.0));

    let voice = voice_with_depth();
    let off = Params {
        voicing: 0.0,
        ..Params::default()
    };
    let a = field::compose(&rounded, &voice, off).unwrap();
    let b = field::compose(&spread, &voice, off).unwrap();
    assert_eq!(a.voices, b.voices);
}

#[test]
fn an_unmeasured_third_formant_leaves_the_chord_alone() {
    // No F3 range is a dimension nobody measured. The field must build exactly
    // the chord the other streams asked for rather than guess at this one.
    let mut vp = take(300);
    vp.formants.f3.fill(Some(3100.0));

    let without = compose(&vp, &voice()).unwrap();
    let flat = field::compose(
        &vp,
        &voice(),
        Params {
            voicing: 0.0,
            ..Params::default()
        },
    )
    .unwrap();
    assert_eq!(without.voices, flat.voices);
}

#[test]
fn a_moving_mouth_stirs_the_upper_voices() {
    // Rhythm without cutting anything into notes: where the spectrum is changing
    // fastest, the texture opens. Nothing about the level changes.
    let mut vp = take(400);
    for slot in vp.events.flux.iter_mut().take(300).skip(200) {
        *slot = 0.9;
    }

    let f = compose(&vp, &voice()).unwrap();
    let top = VOICES - 1;
    assert!(
        f.gains[top][250] > f.gains[top][50] * 1.1,
        "flux did not stir the top voice: {} against {}",
        f.gains[top][250],
        f.gains[top][50]
    );
    // The root carries the level and must not follow the flux, or this is a
    // volume envelope rather than a change of texture.
    assert!(
        (f.gains[0][250] - f.gains[0][50]).abs() < 1e-6,
        "the root moved with the flux: {} against {}",
        f.gains[0][250],
        f.gains[0][50]
    );
}

#[test]
fn articulation_at_zero_ignores_the_flux() {
    let mut vp = take(400);
    for slot in vp.events.flux.iter_mut().take(300).skip(200) {
        *slot = 0.9;
    }

    let f = field::compose(
        &vp,
        &voice(),
        Params {
            articulation: 0.0,
            ..Params::default()
        },
    )
    .unwrap();
    assert_eq!(f.gains[VOICES - 1][250], f.gains[VOICES - 1][50]);
}

/// A take whose high band is noisy over frames 200..300 and periodic elsewhere,
/// with the whole voice periodic throughout — a breathy stretch YIN cannot see.
fn breathy_middle() -> Voiceprint {
    let mut vp = take(400);
    vp.pitch.high_band_aperiodicity = (0..400)
        .map(|i| Some(if (200..300).contains(&i) { 0.9 } else { 0.1 }))
        .collect();
    vp
}

#[test]
fn air_at_zero_leaves_the_breath_to_the_whole_voice() {
    let vp = breathy_middle();
    let f = compose(&vp, &voice()).unwrap();
    assert_eq!(f.breath[250], f.breath[50]);
}

#[test]
fn air_lets_a_noisy_high_band_breathe_through_a_vowel() {
    let vp = breathy_middle();
    let still = compose(&vp, &voice()).unwrap();
    let f = field::compose(
        &vp,
        &voice(),
        Params {
            air: 1.0,
            ..Params::default()
        },
    )
    .unwrap();
    assert!(
        f.breath[250] > f.breath[50],
        "breathy {} vs clear {}",
        f.breath[250],
        f.breath[50]
    );
    assert!(f.breath[250] > still.breath[250]);
}

#[test]
fn air_never_takes_breath_away() {
    // A consonant: aperiodic everywhere, so no period to measure the band at.
    let mut vp = take(400);
    for i in 200..300 {
        vp.pitch.hz[i] = None;
        vp.pitch.aperiodicity[i] = 0.9;
    }
    vp.pitch.high_band_aperiodicity = vp.pitch.hz.iter().map(|h| h.map(|_| 0.0)).collect();
    let still = compose(&vp, &voice()).unwrap();
    let f = field::compose(
        &vp,
        &voice(),
        Params {
            air: 1.0,
            ..Params::default()
        },
    )
    .unwrap();
    assert!(f.breath[250] >= still.breath[250]);
}
