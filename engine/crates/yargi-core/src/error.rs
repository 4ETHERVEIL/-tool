//! Error types for `yargi-core`.
//! Everything that can go wrong while reading, extracting or repacking a PAK is
//! represented here instead of panicking, so a single corrupt entry never takes
//! the whole batch down.

use std::path::PathBuf;

/// Result alias used across the crate.
pub type Result<T> = std::result::Result<T, Error>;

/// All errors produced by `yargi-core`.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("I/O error on {path}: {source}")]
    Io {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },

    #[error("I/O error: {0}")]
    IoBare(#[from] std::io::Error),

    #[error(
        "unexpected end of data: needed {needed} byte(s) at offset {offset}, {available} available"
    )]
    UnexpectedEof {
        offset: usize,
        needed: usize,
        available: usize,
    },

    #[error("invalid PAK header: {0}")]
    InvalidHeader(String),

    #[error("unsupported PAK version {version} (supported: {min}..={max})")]
    UnsupportedVersion { version: u32, min: u32, max: u32 },

    #[error("index hash mismatch: declared {declared}, computed {computed}")]
    IndexHashMismatch { declared: String, computed: String },

    #[error("index hash does not match the RSA-wrapped copy in the footer")]
    IndexHashWrappedMismatch,

    #[error(
        "stem hash mismatch for '{stem}': declared {declared:#010x}, computed {computed:#010x}"
    )]
    StemHashMismatch {
        stem: String,
        declared: u32,
        computed: u32,
    },

    #[error("string length {length} at offset {offset} is not valid")]
    InvalidString { offset: usize, length: i32 },

    #[error("unsupported compression method {method}")]
    UnsupportedCompression { method: u32 },

    #[error("unsupported encryption method {method}")]
    UnsupportedEncryption { method: u32 },

    #[error("decompression failed (method {method}): {message}")]
    Decompression { method: u32, message: String },

    #[error("compression failed (method {method}): {message}")]
    Compression { method: u32, message: String },

    #[error("crypto error: {0}")]
    Crypto(String),

    #[error("manifest error: {0}")]
    Manifest(String),

    #[error("block index {index} out of range (entry has {count} block(s))")]
    BlockIndexOutOfRange { index: usize, count: usize },

    #[error("data does not fit the allocated slot: needs {needed} byte(s), slot is {slot}")]
    SlotOverflow { needed: u64, slot: u64 },

    #[error("entry uses unsupported encryption method {method}")]
    UnsupportedEntryEncryption { method: u32 },

    #[error("dynamic encryption key {index} is not available (needs the TCP key table)")]
    MissingDynamicKey { index: u32 },

    #[error("static encryption key with index {index} (method {method}) is not available")]
    MissingStaticKey { index: u32, method: u32 },

    #[error("zstd dictionary is missing for a CM_ZSTD_DICT entry")]
    MissingZstdDictionary,

    #[error("path '{0}' escapes the output directory")]
    UnsafePath(String),

    #[error("Lua bytecode error: {0}")]
    Lua(String),

    #[error("{0}")]
    Message(String),
}

impl Error {
    /// Attach a path to an I/O error.
    pub fn io(path: impl Into<PathBuf>, source: std::io::Error) -> Self {
        Error::Io {
            path: path.into(),
            source,
        }
    }

    /// Convenience constructor for free-form messages.
    pub fn msg(message: impl Into<String>) -> Self {
        Error::Message(message.into())
    }
}
