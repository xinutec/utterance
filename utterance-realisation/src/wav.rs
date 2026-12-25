//! Rendered samples into a WAV file: 16-bit PCM, which every player and browser
//! takes without argument. The rounding it costs is far below anything audible.

use crate::perform::{RENDER_RATE, Stereo};

/// Bytes of one moment: two ears, sixteen bits each.
const FRAME: usize = 4;
const HEADER: usize = 44;

/// Bytes in the file of a sound this many samples long.
pub fn size(samples: usize) -> usize {
    HEADER + FRAME * samples
}

/// What such a file begins with. It says how much is to come, so that the rest can be
/// sent as it is made.
pub fn header(samples: usize) -> Vec<u8> {
    // Four gigabytes is what the format can say, and six hours.
    let size = |bytes: usize| u32::try_from(bytes).unwrap_or(u32::MAX).to_le_bytes();
    let mut out = Vec::with_capacity(HEADER);
    out.extend(b"RIFF");
    out.extend(size(HEADER - 8 + FRAME * samples));
    out.extend(b"WAVEfmt ");
    out.extend(16u32.to_le_bytes());
    // Whole numbers, in two channels.
    out.extend(1u16.to_le_bytes());
    out.extend(2u16.to_le_bytes());
    out.extend(RENDER_RATE.to_le_bytes());
    out.extend((RENDER_RATE * FRAME as u32).to_le_bytes());
    out.extend((FRAME as u16).to_le_bytes());
    out.extend(16u16.to_le_bytes());
    out.extend(b"data");
    out.extend(size(FRAME * samples));
    out
}

/// Samples as they follow the header.
pub fn samples(sound: &Stereo) -> Vec<u8> {
    let pairs = sound.left.iter().zip(&sound.right);
    pairs
        .flat_map(|(l, r)| [*l, *r])
        // Clamped, not wrapped: a sample past full scale that wrapped would become a
        // loud crack rather than the mild flattening clipping is.
        .map(|x| (x.clamp(-1.0, 1.0) * f32::from(i16::MAX)).round() as i16)
        .flat_map(i16::to_le_bytes)
        .collect()
}

/// A whole sound as a file.
pub fn encode(sound: &Stereo) -> Vec<u8> {
    let mut file = header(sound.left.len());
    file.extend(samples(sound));
    file
}
