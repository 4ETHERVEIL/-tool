//! PUBG Mobile Lua bytecode support.
//!
//! The game ships Lua chunks in a lightly obfuscated variant of the Lua 5.3
//! binary format; a bytecode "restore" step has to run before a standard Lua
//! decompiler can read them. See `docs/lua-bytecode-restore.md` for the full
//! reverse-engineered specification.
//!
//! * [`restore`] converts an original chunk into the form `unluac` expects,
//!   byte-compatible with the reference front-end. The native decompiler lives
//!   in the `yargi-lua` crate and runs fully in-process.

pub mod restore;

pub use restore::{opcode_to_restored, restore, STRING_KEY};
