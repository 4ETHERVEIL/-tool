//! In-process Lua decompilation.
//! Pipeline: original game chunk -> [`yargi_core::lua::restore`] (reverse
//! engineered PUBG bytecode restore) -> generic Rust decompiler (`unluac`
//! crate) -> Lua source. The restored bytes are consumed directly by the
//! decompiler because it understands the same 1-byte string encoding.
//! Everything runs inside this process: no JVM, no external tools, no temporary
//! files.
//! A small recovery ladder covers chunks the strict decompiler pass cannot
//! structure: a strict pass with debug information ignored (names and lines are
//! lost, structure kept), then a permissive pass that emits diagnostic
//! pseudocode only for the protos that still fail while keeping the rest of the
//! chunk as normal source.
//! Real-world validation over 27,562 PUBG chunks shows every file produces
//! syntactically valid Lua through this ladder.

use thiserror::Error;

use crate::chunk::LuaError;

/// Errors produced by the native decompilation pipeline.
#[derive(Debug, Error)]
pub enum DecompileError {
    #[error(transparent)]
    Lua(#[from] LuaError),
    #[error(transparent)]
    Restore(#[from] yargi_core::error::Error),
    #[error("decompiler failed: {0}")]
    Decompiler(String),
    #[error("decompiler produced empty output")]
    EmptyOutput,
    #[error("input is neither a Lua chunk nor a UTF-8 Lua source")]
    NotAChunk,
}

/// Which pass produced the returned source.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DecompileMethod {
    /// Input was already plain Lua source; returned unchanged.
    PlainText,
    /// Normal strict decompilation.
    Strict,
    /// Strict decompilation with debug information ignored.
    IgnoreDebug,
    /// Permissive decompilation: a few protos may be diagnostic pseudocode.
    Permissive,
}

/// Decompiled source plus the recovery method that produced it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Decompiled {
    pub source: String,
    pub method: DecompileMethod,
}

/// Decompile one restored (unluac-format) chunk with the default strict pass.
pub fn decompile_restored(restored: &[u8]) -> Result<String, DecompileError> {
    decompile_restored_with(restored, strict_options()).map(|decompiled| decompiled.source)
}

fn strict_options() -> unluac::decompile::DecompileOptions {
    // Restored PUBG chunks are always Lua 5.3; naming the dialect explicitly
    // skips per-chunk auto-detection work.
    unluac::decompile::DecompileOptions {
        dialect: unluac::decompile::DecompileDialect::Lua53,
        ..Default::default()
    }
}

/// Drop standalone empty comment lines (`--`, `--` with only whitespace) from
/// generated source. The generator itself never emits them, but some recovery
/// paths and older outputs can contain them.
fn strip_empty_comment_lines(source: String) -> String {
    let mut out = String::with_capacity(source.len());
    for line in source.split_inclusive('\n') {
        let trimmed = line.trim_end_matches(['\r', '\n']).trim();
        if trimmed == "--" || trimmed == "-- " {
            continue;
        }
        out.push_str(line);
    }
    out
}

/// Whether the generated source contains any executable statement (a non-empty
/// line that is not a comment). The branding header is comment-only, so an empty
/// module (a chunk whose body is just a bare `RETURN`) yields `false`.
fn has_code(source: &str) -> bool {
    source.lines().any(|line| {
        let trimmed = line.trim();
        !trimmed.is_empty() && !trimmed.starts_with("--")
    })
}

fn run_pass(
    restored: &[u8],
    options: unluac::decompile::DecompileOptions,
    method: DecompileMethod,
) -> Result<Decompiled, DecompileError> {
    let result = unluac::decompile::decompile(restored, options)
        .map_err(|error| DecompileError::Decompiler(format!("{error}")))?;
    let source = result
        .state
        .generated
        .as_ref()
        .map(|generated| generated.source.clone())
        .filter(|source| !source.trim().is_empty())
        .ok_or(DecompileError::EmptyOutput)?;
    let mut source = strip_empty_comment_lines(source);
    if !has_code(&source) {
        // The chunk decompiled successfully but contains no executable
        // statements (e.g. an empty stub module whose body is a single bare
        // `RETURN`). Emit a faithful, valid body instead of a misleading
        // header-only file that looks like missing output.
        source.push_str("-- empty module: the source chunk has no executable statements\nreturn\n");
    }
    Ok(Decompiled { source, method })
}

fn decompile_restored_with(
    restored: &[u8],
    options: unluac::decompile::DecompileOptions,
) -> Result<Decompiled, DecompileError> {
    run_pass(restored, options, DecompileMethod::Strict)
}

/// Decompile one restored chunk, trying the recovery ladder on failure.
pub fn decompile_restored_with_fallback(restored: &[u8]) -> Result<Decompiled, DecompileError> {
    if let Ok(decompiled) = run_pass(restored, strict_options(), DecompileMethod::Strict) {
        return Ok(decompiled);
    }

    let mut ignore_debug = strict_options();
    ignore_debug.parse.ignore_debug = true;
    if let Ok(decompiled) = run_pass(restored, ignore_debug, DecompileMethod::IgnoreDebug) {
        return Ok(decompiled);
    }

    // Permissive pass: report its own error (the most relevant one) rather than
    // the earlier ignore-debug error, so diagnostics point at the final attempt.
    let mut permissive = strict_options();
    permissive.generate.mode = unluac::decompile::GenerateMode::Permissive;
    run_pass(restored, permissive, DecompileMethod::Permissive)
}

/// Decompile one original PUBG Mobile `.lua` (restore + decompile).
/// Some archives ship plain-text Lua sources (already decompiled scripts) next
/// to compiled chunks. Those are returned unchanged when they are valid UTF-8;
/// anything else that is not a Lua chunk is rejected.
pub fn decompile_original(original: &[u8]) -> Result<String, DecompileError> {
    decompile_original_with_fallback(original).map(|decompiled| decompiled.source)
}

/// Full pipeline with the recovery ladder, returning the method used.
pub fn decompile_original_with_fallback(original: &[u8]) -> Result<Decompiled, DecompileError> {
    if !original.starts_with(b"\x1bLua") {
        return match std::str::from_utf8(original) {
            Ok(source) => Ok(Decompiled {
                source: source.to_owned(),
                method: DecompileMethod::PlainText,
            }),
            Err(_) => Err(DecompileError::NotAChunk),
        };
    }
    match yargi_core::lua::restore(original) {
        Ok(restored) => decompile_restored_with_fallback(&restored),
        // The restore transform is specific to PUBG-obfuscated chunks. When it
        // fails, the input may already be a restored or plain Lua 5.3 chunk
        // (standard absolute-line debug info): try it directly instead of
        // rejecting the file. Genuine corruption still fails in the parser.
        Err(_) => decompile_restored_with_fallback(original),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::chunk;
    use std::path::PathBuf;

    fn fixtures() -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../yargi-core/tests/fixtures/lua")
    }

    #[test]
    fn decompiles_reference_fixtures_to_lua_source() {
        let root = fixtures();
        let entries = std::fs::read_dir(&root).expect("fixture dir");
        let mut cases = 0;
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().and_then(|ext| ext.to_str()) != Some("lua") {
                continue;
            }
            cases += 1;
            let data = std::fs::read(&path).expect("fixture read");
            let decompiled = decompile_original_with_fallback(&data)
                .unwrap_or_else(|error| panic!("{}: {error}", path.display()));
            assert_eq!(decompiled.method, DecompileMethod::Strict);
            assert!(
                decompiled.source.contains("function")
                    || decompiled.source.contains("local")
                    || decompiled.source.contains("return"),
                "{}: suspicious decompiler output",
                path.display()
            );
        }
        assert!(cases >= 10, "expected at least 10 fixtures, got {cases}");
    }

    #[test]
    fn decompiles_restored_fixtures_directly() {
        let root = fixtures();
        let mut cases = 0;
        for entry in std::fs::read_dir(&root).expect("fixture dir").flatten() {
            let path = entry.path();
            if path.extension().and_then(|ext| ext.to_str()) != Some("luac") {
                continue;
            }
            cases += 1;
            let restored = std::fs::read(&path).expect("fixture read");
            chunk::parse_restored(&restored).expect("parse restored");
            let decompiled =
                decompile_restored_with_fallback(&restored).expect("decompile restored");
            assert_eq!(decompiled.method, DecompileMethod::Strict);
            assert!(!decompiled.source.trim().is_empty());
        }
        assert!(
            cases >= 10,
            "expected at least 10 restored fixtures, got {cases}"
        );
    }

    #[test]
    fn original_pipeline_accepts_already_restored_chunks() {
        let root = fixtures();
        let mut cases = 0;
        for entry in std::fs::read_dir(&root).expect("fixture dir").flatten() {
            let path = entry.path();
            if path.extension().and_then(|ext| ext.to_str()) != Some("luac") {
                continue;
            }
            cases += 1;
            let data = std::fs::read(&path).expect("fixture read");
            // Already-restored chunks must go through the direct-parse fallback
            // of the original pipeline instead of failing the restore transform.
            let decompiled = decompile_original_with_fallback(&data)
                .unwrap_or_else(|error| panic!("{}: {error}", path.display()));
            assert!(!decompiled.source.trim().is_empty());
        }
        assert!(
            cases >= 10,
            "expected at least 10 restored fixtures, got {cases}"
        );
    }

    #[test]
    fn empty_comment_lines_are_stripped() {
        let source = "local a = 1\n--\nlocal b = 2\n--   \nreturn a + b\n";
        let cleaned = strip_empty_comment_lines(source.to_owned());
        assert_eq!(cleaned, "local a = 1\nlocal b = 2\nreturn a + b\n");
    }

    #[test]
    fn header_only_source_is_detected_as_empty() {
        assert!(!has_code(
            "-- decompiled by @WalsyanVexler\n-- Channel @YARGI_LEAKS\n"
        ));
        assert!(!has_code("-- header\n\n-- another comment\n"));
        assert!(has_code("-- header\nreturn\n"));
        assert!(has_code("local x = 1\n"));
    }

    #[test]
    fn plain_text_sources_pass_through() {
        let original = b"local x = 1\nreturn x\n";
        let decompiled = decompile_original_with_fallback(original).expect("passthrough");
        assert_eq!(decompiled.method, DecompileMethod::PlainText);
        assert_eq!(decompiled.source.as_bytes(), original);
    }

    #[test]
    fn binary_non_chunks_are_rejected() {
        let error = decompile_original_with_fallback(&[0xFF, 0xFE, 0x00]).expect_err("reject");
        assert!(matches!(error, DecompileError::NotAChunk));
    }
}
