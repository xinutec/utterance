//! What a listener would make of a sound, and of the difference between two.
//!
//! Two renders can differ in every sample and sound the same, or in one band for
//! half a second and sound broken. So "did that change anything?" is put to
//! models of hearing instead of to the samples — published ones, with published
//! figures to check them against, because nobody is at hand to listen.
//!
//! - [`detect`] — could a listener tell two sounds apart at all, and when?
//! - [`loudness`], [`beating`], [`tone`], [`harmony`] — what a sound is like: how
//!   loud, bright and full, how rough or wavering, how breathy, which notes, and
//!   whether they belong together.
//! - [`compare`] — both together: *slightly different: breathier, brighter*, with
//!   every change in steps of what a listener just notices.
//!
//! It is given audio and nothing else, so it can also find the synthesiser wrong.
//! `docs/hearing.md` says what each model was checked against.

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

pub mod audio;
pub mod beating;
pub mod compare;
pub mod detect;
pub mod ear;
pub mod harmony;
pub mod loudness;
pub mod quality;
pub mod spectrum;
pub mod tone;
