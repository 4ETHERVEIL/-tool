//! Native Lua 5.3 bytecode tooling for PUBG Mobile Lua chunks.
//! The game ships Lua chunks in a slightly obfuscated variant of the standard
//! Lua 5.3 binary format. This crate:
//! * parses the *restored* chunk format (the form a standard Lua 5.3 reader
//!   expects; use [`yargi_core::lua::restore`] to convert game files first),
//! * decodes instruction words into `A`/`B`/`C`/`Bx`/`sBx`/`Ax` operands,
//! * decompiles the bytecode back to Lua source in-process, with a fallback
//!   chain for chunks that the strict decompiler pass cannot structure.
//!
//! See `docs/lua-bytecode-restore.md` for the container format details.

pub mod chunk;
pub mod decompile;
pub mod opcode;

pub use chunk::{parse, Chunk, Constant, Function, Header, Local, Upvalue};
pub use decompile::{
    decompile_original_with_fallback, decompile_restored_with_fallback, DecompileError,
    DecompileMethod, Decompiled,
};
pub use opcode::{decode, Instruction, Opcode};
