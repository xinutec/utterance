//! WAV decoding — the one door audio comes in through.

mod common;

use common::wav_bytes;
use utterance_analysis::AnalysisError;
use utterance_analysis::wav::{cut, decode};

/// Encode with an explicit channel count, interleaving the same signal.
fn stereo_wav(samples: &[f32], rate: u32) -> Vec<u8> {
    let spec = hound::WavSpec {
        channels: 2,
        sample_rate: rate,
        bits_per_sample: 16,
        sample_format: hound::SampleFormat::Int,
    };
    let mut buf = std::io::Cursor::new(Vec::new());
    {
        let mut w = hound::WavWriter::new(&mut buf, spec).expect("wav writer");
        for &s in samples {
            let v = (s.clamp(-1.0, 1.0) * 32_767.0) as i16;
            w.write_sample(v).expect("write left");
            w.write_sample(v).expect("write right");
        }
        w.finalize().expect("finalize wav");
    }
    buf.into_inner()
}

#[test]
fn round_trips_16_bit_pcm() {
    let want = [0.0f32, 0.5, -0.5, 0.25];
    let got = decode(&wav_bytes(&want, 44_100)).unwrap();
    assert_eq!(got.sample_rate, 44_100);
    assert_eq!(got.channels, 1);
    for (g, w) in got.samples.iter().zip(want) {
        assert!((g - w).abs() < 1e-3, "{g} != {w}");
    }
}

#[test]
fn reports_duration_from_frames_not_samples() {
    // Two channels of 8000 frames at 8 kHz is one second, not two.
    let d = decode(&stereo_wav(&vec![0.1f32; 8_000], 8_000)).unwrap();
    assert_eq!(d.channels, 2);
    assert!(
        (d.duration_s() - 1.0).abs() < 1e-6,
        "got {}",
        d.duration_s()
    );
}

#[test]
fn normalises_by_full_scale_not_by_the_loudest_sample() {
    // Peak normalisation would make the energy envelope depend on the take's
    // loudest moment, so the same voice recorded twice at different gains would
    // produce different-looking voiceprints.
    let quiet = decode(&wav_bytes(&[0.25f32, -0.25], 16_000)).unwrap();
    assert!(
        quiet.samples.iter().all(|s| s.abs() < 0.3),
        "got {:?}",
        quiet.samples
    );
}

#[test]
fn reports_the_peak_of_the_source() {
    let quiet = decode(&wav_bytes(&[0.3f32, -0.5, 0.2], 16_000)).unwrap();
    assert!((quiet.peak() - 0.5).abs() < 1e-3, "got {}", quiet.peak());
}

#[test]
fn a_clean_recording_reports_no_clipping() {
    // A single sample touching full scale is a peak that happened to land
    // there, not distortion — it must not raise the flag on its own.
    let mut samples = vec![0.4f32; 1_000];
    samples[500] = 1.0;
    let d = decode(&wav_bytes(&samples, 16_000)).unwrap();
    assert!(
        d.clipped_fraction() <= 0.001,
        "got {}",
        d.clipped_fraction()
    );
}

#[test]
fn a_flat_topped_recording_reports_clipping() {
    // What a too-hot input produces: runs of samples pinned at the rail.
    let mut samples = vec![0.4f32; 1_000];
    for s in samples.iter_mut().take(60) {
        *s = 1.0;
    }
    let d = decode(&wav_bytes(&samples, 16_000)).unwrap();
    assert!(
        (d.clipped_fraction() - 0.06).abs() < 0.01,
        "got {}",
        d.clipped_fraction()
    );
}

#[test]
fn clipping_is_measured_before_resampling() {
    // The measurement has to survive the trip through analyse_wav: a
    // band-limited resampler rounds the flat tops off, so a conversion first
    // would quietly hide it.
    let mut samples = vec![0.4f32; 48_000];
    for (i, s) in samples.iter_mut().enumerate() {
        if i % 100 < 40 {
            *s = 1.0;
        }
    }
    let vp = utterance_analysis::analyse_wav(&wav_bytes(&samples, 48_000)).unwrap();
    assert!(
        vp.source.is_clipped(),
        "clipping was lost: {}",
        vp.source.clipped_fraction
    );
    assert!((vp.source.peak - 1.0).abs() < 1e-3);
}

#[test]
fn rejects_non_wav_bytes() {
    assert!(matches!(
        decode(b"this is not a wav file"),
        Err(AnalysisError::Decode(_))
    ));
}

#[test]
fn rejects_an_empty_recording() {
    assert!(matches!(
        decode(&wav_bytes(&[], 16_000)),
        Err(AnalysisError::Empty)
    ));
}

#[test]
fn a_header_with_an_impossible_rate_is_refused() {
    // Believed, a second of audio said to run at one sample a second is half a day
    // long, and analysis would first fill the memory with it.
    for rate in [1, 3_999, 400_000, 100_000_000] {
        let refused = decode(&wav_bytes(&[0.1; 800], rate));
        assert!(
            matches!(refused, Err(AnalysisError::Decode(_))),
            "{rate} Hz"
        );
    }
    for rate in [8_000, 44_100, 192_000] {
        assert!(decode(&wav_bytes(&[0.1; 800], rate)).is_ok(), "{rate} Hz");
    }
}

/// A file of every kind a recording comes in, a second long, and its samples told apart.
fn of_every_kind() -> Vec<Vec<u8>> {
    use hound::SampleFormat::{Float, Int};
    let kinds = [(8, Int), (16, Int), (24, Int), (32, Int), (32, Float)];
    kinds
        .into_iter()
        .flat_map(|kind| [(1, kind), (2, kind)])
        .map(|(channels, (bits_per_sample, sample_format))| {
            let spec = hound::WavSpec {
                channels,
                sample_rate: 8_000,
                bits_per_sample,
                sample_format,
            };
            let mut file = std::io::Cursor::new(Vec::new());
            let mut writer = hound::WavWriter::new(&mut file, spec).expect("wav writer");
            for i in 0..8_000 * i32::from(channels) {
                let sample = (i * 7_919) % 201 - 100;
                match sample_format {
                    Float => writer.write_sample(sample as f32 / 128.0),
                    Int => writer.write_sample(sample << (bits_per_sample - 8)),
                }
                .expect("a sample");
            }
            writer.finalize().expect("finalize wav");
            file.into_inner()
        })
        .collect()
}

#[test]
fn a_cut_has_the_samples_that_were_there_in_a_file_of_the_same_kind() {
    for file in of_every_kind() {
        let whole = decode(&file).unwrap();
        let channels = usize::from(whole.channels);
        let piece = decode(&cut(&file, 0.25, 0.75).unwrap()).unwrap();
        assert_eq!(
            (piece.sample_rate, piece.channels, piece.samples.len()),
            (8_000, whole.channels, 4_000 * channels)
        );
        // All but the few it comes and goes in.
        let inside = 40 * channels..piece.samples.len() - 40 * channels;
        assert_eq!(
            piece.samples[inside.clone()],
            whole.samples[2_000 * channels..][inside]
        );
        for edge in [
            &piece.samples[..channels],
            &piece.samples[piece.samples.len() - channels..],
        ] {
            assert!(edge.iter().all(|x| x.abs() < 0.01), "it clicks: {edge:?}");
        }
    }
}

#[test]
fn where_nothing_is_cut_off_nothing_changes() {
    for file in of_every_kind() {
        let whole = decode(&file).unwrap();
        assert_eq!(
            decode(&cut(&file, 0.0, 60.0).unwrap()).unwrap().samples,
            whole.samples
        );
        let beginning = decode(&cut(&file, -1.0, 0.5).unwrap()).unwrap();
        assert_eq!(beginning.samples[..1_000], whole.samples[..1_000]);
        let end = decode(&cut(&file, 0.5, 1.0).unwrap()).unwrap();
        assert_eq!(
            end.samples[end.samples.len() - 1_000..],
            whole.samples[whole.samples.len() - 1_000..]
        );
    }
}

#[test]
fn a_cut_with_nothing_in_it_is_refused() {
    let file = wav_bytes(&vec![0.1; 8_000], 8_000);
    for (from, to) in [(0.5, 0.5), (0.7, 0.2), (2.0, 3.0)] {
        assert!(matches!(cut(&file, from, to), Err(AnalysisError::Empty)));
    }
    assert!(matches!(
        cut(b"not a file", 0.0, 1.0),
        Err(AnalysisError::Decode(_))
    ));
}
