//! `yargi-core` — Tencent/Yargi PAK container library.
//! The crate is a faithful but hardened Rust port of the original Python tool
//! (`1-PAK_Extractor/main.py`). It is split into small, testable modules:
//! * [`constants`] — format tables and key material (auto-generated)
//! * [`crypto`] — ZUC, SM4 variant, stream ciphers, RSA unwrap, AES index crypto
//! * [`compress`] — zlib / zstd (+ dictionary) block codecs
//! * [`format`] — byte-level reader/writer, footer and index structures
//! * [`manifest`] — `manifest.json` generation and reading
//! * [`pak`] — high level PAK reader: index parsing and file extraction
//! * [`repack`] — in-place slot patching, block reuse and verification
//!
//! The original Python semantics are preserved byte for byte; robustness
//! improvements (bounds checks, structured errors, configurable strictness and
//! parallelism) are additive.

// `unsafe` is denied by default; the single read-only mmap in `pak` opts in
// locally with a documented safety comment.
#![deny(unsafe_code)]

pub mod compress;
pub mod constants;
pub mod crypto;
pub mod error;
pub mod format;
pub mod lua;
pub mod manifest;
pub mod pak;
pub mod repack;
pub mod util;

pub use error::{Error, Result};

/// Crate version as reported by Cargo.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
