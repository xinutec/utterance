//! utterance backend library. The binary (`src/main.rs`) is a thin wrapper;
//! integration tests in `tests/` exercise this public surface.
//!
//! This crate is the shell: HTTP, storage, wiring. The reasoning lives in
//! `utterance-analysis` (objective), `utterance-mapping` (aesthetic) and
//! `utterance-realisation` (mechanical) — see `docs/architecture.md`. It is the
//! composition root, and the only crate that may depend on all three.

pub mod calibration;
pub mod config;
pub mod error;
pub mod http_trace;
pub mod piece;
pub mod routes;
pub mod settings;
pub mod sketch;
pub mod state;
pub mod store;
pub mod stretch;
pub mod voice;
pub mod webauth;
pub mod zip;
