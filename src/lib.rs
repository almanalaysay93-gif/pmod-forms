//! PMOD Forms: on-device DDRF photo transcription and PDF export.
//!
//! `bundle`, `pdf`, `ocr` and `helvetica_widths` are pure Rust and build natively for tests.
//! `web` is the browser layer and builds only for WebAssembly.

pub mod bundle;
pub mod helvetica_widths;
pub mod ocr;
pub mod pdf;

#[cfg(target_arch = "wasm32")]
pub mod web;
