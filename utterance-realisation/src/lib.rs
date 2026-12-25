//! Score in, audio out — the mechanical layer (`docs/architecture.md`). Every
//! frequency arrives absolute, so nothing here knows what a scale is.
//!
//! Additive synthesis because it is forced: a derived tuning puts notes where no
//! sampled instrument can play, and only summed sinusoids carry the score's own
//! timbre, which the scale's consonance depends on.
//!
//! Two steps. [`arrange`] works a score out into what every oscillator does;
//! [`perform`] does it. The browser performs the same arrangement live, so nothing
//! that shapes the sound may be decided in the second step.

// See `utterance-analysis/src/lib.rs` for what this bar is and what is
// deliberately left out of it.
#![deny(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::todo,
    clippy::unimplemented,
    clippy::unreachable,
    clippy::infinite_loop,
    clippy::while_float
)]

pub mod arrange;
pub mod loudness;
pub mod perform;
pub mod room;
pub mod wav;

use utterance_mapping::score::Score;

/// Play a score.
pub fn render(score: &Score) -> perform::Stereo {
    perform::perform(&arrange::arrange(score))
}
