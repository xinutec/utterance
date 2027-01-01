//! Rendered samples into a WAV file: 16-bit PCM, which every player and browser
//! takes without argument. The rounding it costs is far below anything audible.

use crate::perform::{RENDER_RATE, Stereo};

/// Bytes of one sample.
const SAMPLE: usize = 2;
const HEADER: usize = 44;

/// Bytes in the file of a sound this many samples long, for so many ears.
pub fn size(samples: usize, ears: u16) -> usize {
    HEADER + SAMPLE * usize::from(ears) * samples
}

/// What such a file begins with. It says how much is to come, so that the rest can be
/// sent as it is made.
pub fn header(samples: usize, ears: u16) -> Vec<u8> {
    let moment = SAMPLE * usize::from(ears);
    // Four gigabytes is what the format can say, and six hours.
    let size = |bytes: usize| u32::try_from(bytes).unwrap_or(u32::MAX).to_le_bytes();
    let mut out = Vec::with_capacity(HEADER);
    out.extend(b"RIFF");
    out.extend(size(HEADER - 8 + moment * samples));
    out.extend(b"WAVEfmt ");
    out.extend(16u32.to_le_bytes());
    // Whole numbers.
    out.extend(1u16.to_le_bytes());
    out.extend(ears.to_le_bytes());
    out.extend(RENDER_RATE.to_le_bytes());
    out.extend((RENDER_RATE * moment as u32).to_le_bytes());
    out.extend((moment as u16).to_le_bytes());
    out.extend(16u16.to_le_bytes());
    out.extend(b"data");
    out.extend(size(moment * samples));
    out
}

/// Samples as they follow the header: those of both ears in turns, or of the only one.
pub fn samples(sound: &Stereo) -> Vec<u8> {
    let pairs = sound.left.iter().zip(&sound.right);
    pairs
        .flat_map(|(l, r)| [*l, *r])
        .flat_map(rounded)
        .collect()
}

pub fn written(samples: &[f32]) -> Vec<u8> {
    samples.iter().copied().flat_map(rounded).collect()
}

fn rounded(x: f32) -> [u8; SAMPLE] {
    // Clamped, not wrapped: a sample past full scale that wrapped would become a loud
    // crack rather than the mild flattening clipping is.
    let x = (x.clamp(-1.0, 1.0) * f32::from(i16::MAX)).round() as i16;
    x.to_le_bytes()
}

/// A whole sound as a file.
pub fn encode(sound: &Stereo) -> Vec<u8> {
    let mut file = header(sound.left.len(), 2);
    file.extend(samples(sound));
    file
}
