//! WAV decoding.
//!
//! The only IO-shaped thing in this crate, and deliberately the thinnest layer
//! that exists: bytes in, samples out. Everything past this point is arithmetic.

use std::io::Cursor;

use crate::AnalysisError;

/// A decoded recording, before any rate normalisation.
#[derive(Clone, Debug)]
pub struct Decoded {
    /// Interleaved samples, normalised to roughly -1.0..1.0.
    pub samples: Vec<f32>,
    pub sample_rate: u32,
    pub channels: u16,
}

/// Sample rates a recording can have: from a telephone's to the highest any
/// converter runs at.
const RATES: std::ops::RangeInclusive<u32> = 4_000..=384_000;

/// Absolute sample value at or above which a sample counts as pinned.
///
/// Just under 16-bit full scale (32767/32768 = 0.99997), so a genuinely
/// maximal sample is caught whatever the source bit depth.
const FULL_SCALE: f32 = 0.999;

impl Decoded {
    /// Duration in seconds of the source recording.
    pub fn duration_s(&self) -> f32 {
        let frames = self.samples.len() / usize::from(self.channels.max(1));
        frames as f32 / self.sample_rate as f32
    }

    /// Highest absolute sample, 0..1.
    pub fn peak(&self) -> f32 {
        self.samples.iter().fold(0.0f32, |m, s| m.max(s.abs()))
    }

    /// Fraction of samples pinned at full scale.
    ///
    /// Counted on the source samples, which is the only place it can be seen:
    /// clipping is a flat top on the waveform, and resampling rounds it off.
    pub fn clipped_fraction(&self) -> f32 {
        if self.samples.is_empty() {
            return 0.0;
        }
        let pinned = self
            .samples
            .iter()
            .filter(|s| s.abs() >= FULL_SCALE)
            .count();
        pinned as f32 / self.samples.len() as f32
    }
}

/// Decode a WAV file.
///
/// Integer formats are scaled by their full-scale value rather than by the
/// maximum sample present: normalising to the loudest sample would make the
/// energy envelope depend on the recording's peak, so the same voice recorded
/// twice at different gains would produce different-looking voiceprints.
pub fn decode(bytes: &[u8]) -> Result<Decoded, AnalysisError> {
    let undecodable = |e: hound::Error| AnalysisError::Decode(e.to_string());
    let reader = hound::WavReader::new(Cursor::new(bytes)).map_err(undecodable)?;
    let spec = reader.spec();

    // Room for as many as it says there are, but no more than could be in it.
    let mut samples = Vec::with_capacity((reader.len() as usize).min(bytes.len()));
    match spec.sample_format {
        hound::SampleFormat::Float => {
            for sample in reader.into_samples::<f32>() {
                samples.push(sample.map_err(undecodable)?);
            }
        }
        hound::SampleFormat::Int => {
            let full_scale = (1i64 << (spec.bits_per_sample - 1)) as f32;
            for sample in reader.into_samples::<i32>() {
                samples.push(sample.map_err(undecodable)? as f32 / full_scale);
            }
        }
    }

    if spec.channels == 0 {
        return Err(AnalysisError::Decode("file declares zero channels".into()));
    }
    // A header can say anything, and a second of audio said to be a month long is
    // resampled into a month.
    if !RATES.contains(&spec.sample_rate) {
        return Err(AnalysisError::Decode(format!(
            "file declares {} samples a second",
            spec.sample_rate
        )));
    }
    if samples.is_empty() {
        return Err(AnalysisError::Empty);
    }

    Ok(Decoded {
        samples,
        sample_rate: spec.sample_rate,
        channels: spec.channels,
    })
}
