//! Xenora Tool native engine.
//!
//! One binary backs all four Studio tasks on Android:
//! * `unpack`    — extract a Tencent/PUBG-style PAK with a repack manifest
//! * `decompile` — recover Lua source from compiled PUBG Lua 5.3 chunks
//! * `compile`   — compile Lua source with Lua 5.3.6 (standard or PUBG layout)
//! * `repack`    — apply files from `EDITTED` to an unpacked PAK's slots
//!
//! Communication uses newline-delimited JSON on stdout (`progress`, `log`,
//! `result`, `error` events). All paths are passed explicitly by the Android
//! app; nothing is written outside the requested directories.

mod integrity;
mod lua_pubg;
mod lua_sys;

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fs;
use std::io::{self, Write};
use std::panic::AssertUnwindSafe;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Instant;

use rayon::prelude::*;
use serde_json::{json, Value};
use walkdir::WalkDir;

use yargi_core::manifest::{ManifestReader, MANIFEST_FILE_NAME};
use yargi_core::pak::{OpenOptions, PakFile, Progress, ProgressHook, UnpackOptions};
use yargi_core::repack::{repack, RepackOptions};
use yargi_lua::{decompile_original_with_fallback, DecompileMethod};

const ENGINE_VERSION: &str = env!("CARGO_PKG_VERSION");
const PROTOCOL_VERSION: u64 = 1;

// ---------------------------------------------------------------------------
// JSON event output
// ---------------------------------------------------------------------------

struct Emitter {
    out: Mutex<io::Stdout>,
}

impl Emitter {
    fn new() -> Self {
        Self {
            out: Mutex::new(io::stdout()),
        }
    }

    fn emit(&self, value: Value) {
        let mut out = self.out.lock().unwrap_or_else(|poison| poison.into_inner());
        let _ = writeln!(out, "{value}");
        let _ = out.flush();
    }

    fn log(&self, message: impl Into<String>) {
        self.emit(json!({ "type": "log", "message": message.into() }));
    }

    fn progress(&self, phase: &str, current: u64, total: Option<u64>, message: Option<&str>) {
        let mut value = json!({
            "type": "progress",
            "phase": phase,
            "current": current,
        });
        if let Some(total) = total {
            value["total"] = json!(total);
        }
        if let Some(message) = message {
            value["message"] = json!(message);
        }
        self.emit(value);
    }

    fn result(&self, task: &str, ok: bool, message: &str, data: Value) {
        self.emit(json!({
            "type": "result",
            "task": task,
            "ok": ok,
            "message": message,
            "data": data,
        }));
    }

    fn error(&self, task: &str, message: &str) {
        self.emit(json!({
            "type": "error",
            "task": task,
            "ok": false,
            "message": message,
        }));
    }
}

/// Progress reporter for our own parallel loops.
struct ProgressCounter {
    emitter: Arc<Emitter>,
    phase: &'static str,
    total: usize,
    done: AtomicUsize,
    last_emitted: AtomicU64,
    step: u64,
}

impl ProgressCounter {
    fn new(emitter: Arc<Emitter>, phase: &'static str, total: usize) -> Self {
        let step = ((total as u64) / 100).max(1);
        emitter.progress(phase, 0, Some(total as u64), None);
        Self {
            emitter,
            phase,
            total,
            done: AtomicUsize::new(0),
            last_emitted: AtomicU64::new(0),
            step,
        }
    }

    fn tick(&self) {
        let done = self.done.fetch_add(1, Ordering::SeqCst) + 1;
        let done = done as u64;
        let total = self.total as u64;
        let last = self.last_emitted.load(Ordering::Relaxed);
        if done == 1 || done >= total || done.saturating_sub(last) >= self.step {
            let previous = self.last_emitted.swap(done, Ordering::Relaxed);
            if done > previous {
                self.emitter
                    .progress(self.phase, done, Some(total), None);
            }
        }
    }
}

/// Hook yargi's `Progress` into NDJSON events (throttled to roughly 100 steps).
fn pak_hook(emitter: Arc<Emitter>, phase: &'static str, total_hint: Option<u64>) -> ProgressHook {
    let last = Arc::new(AtomicU64::new(0));
    Arc::new(move |position, total, message| {
        let total = total.or(total_hint);
        let should_emit = if position == 0 || message.is_some() {
            true
        } else if let Some(total) = total {
            let step = (total / 100).max(1);
            position >= total
                || position.saturating_sub(last.load(Ordering::Relaxed)) >= step
        } else {
            false
        };
        if should_emit {
            let previous = last.load(Ordering::Relaxed);
            if position > previous {
                last.store(position, Ordering::Relaxed);
            }
            emitter.progress(phase, position, total, message.as_deref());
        }
    })
}

// ---------------------------------------------------------------------------
// Argument parsing
// ---------------------------------------------------------------------------

#[derive(Default)]
struct ParsedArgs {
    values: BTreeMap<String, Vec<String>>,
    flags: BTreeSet<String>,
}

impl ParsedArgs {
    fn parse(args: &[String]) -> Result<Self, String> {
        let bool_flags = ["clean", "fast", "no-verify", "strip"];
        let mut parsed = ParsedArgs::default();
        let mut index = 0;
        while index < args.len() {
            let arg = &args[index];
            let Some(key) = arg.strip_prefix("--") else {
                return Err(format!("unexpected argument '{arg}'"));
            };
            if key.is_empty() {
                return Err("empty option name".to_string());
            }
            if bool_flags.contains(&key) {
                parsed.flags.insert(key.to_string());
                index += 1;
            } else {
                let value = args
                    .get(index + 1)
                    .ok_or_else(|| format!("missing value for --{key}"))?;
                parsed
                    .values
                    .entry(key.to_string())
                    .or_default()
                    .push(value.clone());
                index += 2;
            }
        }
        Ok(parsed)
    }

    fn single(&self, key: &str) -> Result<&str, String> {
        match self.values.get(key) {
            Some(values) if !values.is_empty() => Ok(values[0].as_str()),
            _ => Err(format!("missing required option --{key}")),
        }
    }

    fn all(&self, key: &str) -> &[String] {
        self.values.get(key).map(Vec::as_slice).unwrap_or(&[])
    }

    fn has(&self, key: &str) -> bool {
        self.flags.contains(key)
    }

    fn path(&self, key: &str) -> Result<PathBuf, String> {
        Ok(PathBuf::from(self.single(key)?))
    }
}

fn main() {
    let emitter = Arc::new(Emitter::new());
    let args: Vec<String> = std::env::args().skip(1).collect();
    let Some(command) = args.first().cloned() else {
        emitter.error(
            "engine",
            "usage: xenora-engine <version|verify|unpack|decompile|compile|repack> [options]",
        );
        std::process::exit(2);
    };
    let rest = &args[1..];

    let outcome = match command.as_str() {
        "version" => cmd_version(&emitter),
        "verify" => ParsedArgs::parse(rest).and_then(|parsed| cmd_verify(&emitter, &parsed)),
        "unpack" => ParsedArgs::parse(rest).and_then(|parsed| cmd_unpack(&emitter, &parsed)),
        "decompile" => {
            ParsedArgs::parse(rest).and_then(|parsed| cmd_decompile(&emitter, &parsed))
        }
        "compile" => ParsedArgs::parse(rest).and_then(|parsed| cmd_compile(&emitter, &parsed)),
        "repack" => ParsedArgs::parse(rest).and_then(|parsed| cmd_repack(&emitter, &parsed)),
        other => Err(format!("unknown command '{other}'")),
    };

    if let Err(message) = outcome {
        emitter.error(&command, &message);
        std::process::exit(1);
    }
}

// ---------------------------------------------------------------------------
// Small helpers
// ---------------------------------------------------------------------------

fn path_key(path: &Path) -> String {
    path.to_string_lossy().replace('\\', "/")
}

fn elapsed_ms(started: &Instant) -> u64 {
    u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX)
}

fn write_atomic(path: &Path, data: &[u8]) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .map_err(|error| format!("cannot create '{}': {error}", parent.display()))?;
    }
    let mut temp = path.as_os_str().to_os_string();
    temp.push(".xenora-tmp");
    let temp = PathBuf::from(temp);
    if let Err(error) = fs::write(&temp, data) {
        let _ = fs::remove_file(&temp);
        return Err(format!("cannot write '{}': {error}", path.display()));
    }
    if let Err(error) = fs::rename(&temp, path) {
        let _ = fs::remove_file(&temp);
        return Err(format!("cannot replace '{}': {error}", path.display()));
    }
    Ok(())
}

fn panic_message(payload: Box<dyn std::any::Any + Send>) -> String {
    if let Some(text) = payload.downcast_ref::<&str>() {
        (*text).to_string()
    } else if let Some(text) = payload.downcast_ref::<String>() {
        text.clone()
    } else {
        "unknown panic".to_string()
    }
}

fn worker_pool() -> Result<rayon::ThreadPool, String> {
    let threads = std::thread::available_parallelism()
        .map(|value| value.get())
        .unwrap_or(4)
        .clamp(1, 8);
    rayon::ThreadPoolBuilder::new()
        .num_threads(threads)
        .stack_size(8 * 1024 * 1024)
        .thread_name(|index| format!("xenora-worker-{index}"))
        .build()
        .map_err(|error| format!("cannot create worker pool: {error}"))
}

// ---------------------------------------------------------------------------
// version
// ---------------------------------------------------------------------------

fn cmd_version(emitter: &Arc<Emitter>) -> Result<(), String> {
    emitter.result(
        "version",
        true,
        "Xenora engine is ready.",
        json!({
            "engine": "xenora-engine",
            "version": ENGINE_VERSION,
            "protocol": PROTOCOL_VERSION,
            "lua": lua_sys::lua_version(),
            "yargi_core": "1.0.0",
            "lua_decompiler": "in-process (yargi-lua + unluac)",
        }),
    );
    Ok(())
}

// ---------------------------------------------------------------------------
// verify (runtime tamper protection)
// ---------------------------------------------------------------------------

fn cmd_verify(emitter: &Arc<Emitter>, args: &ParsedArgs) -> Result<(), String> {
    let apk_path = args.path("apk")?;
    if !apk_path.is_file() {
        return Err("APK file not found".to_string());
    }
    integrity::verify_apk_signature(&apk_path)?;
    emitter.result(
        "verify",
        true,
        "APK signature verified.",
        json!({ "verified": true }),
    );
    Ok(())
}

// ---------------------------------------------------------------------------
// unpack
// ---------------------------------------------------------------------------

fn cmd_unpack(emitter: &Arc<Emitter>, args: &ParsedArgs) -> Result<(), String> {
    let started = Instant::now();
    let pak_path = args.path("pak")?;
    let out_dir = args.path("out")?;
    if !pak_path.is_file() {
        return Err(format!("PAK file not found: {}", pak_path.display()));
    }

    let pak = PakFile::open_with(&pak_path, OpenOptions::default())
        .map_err(|error| format!("Cannot open PAK: {error}"))?;
    let summary = pak.summary();

    if args.has("clean") && out_dir.exists() {
        fs::remove_dir_all(&out_dir).map_err(|error| {
            format!(
                "Cannot clear previous output '{}': {error}",
                out_dir.display()
            )
        })?;
    }
    fs::create_dir_all(&out_dir)
        .map_err(|error| format!("Cannot create '{}': {error}", out_dir.display()))?;

    emitter.log(format!(
        "PAK v{} · {} file(s) · mount point '{}'",
        summary.version, summary.file_count, summary.mount_point
    ));
    for warning in pak.warnings() {
        emitter.log(format!("Warning: {warning}"));
    }

    let options = UnpackOptions {
        block_split: false,
        overwrite: true,
        skip_existing: false,
        manifest: true,
        realtime_manifest: false,
        create_edited_dir: false,
        skip_unsupported: true,
        pattern: None,
        jobs: 0,
        max_errors: 0,
        ..UnpackOptions::default()
    };
    let progress = Progress::with_hook(pak_hook(
        emitter.clone(),
        "unpack",
        Some(summary.file_count as u64),
    ));
    let report = pak
        .unpack(&out_dir, &options, &progress)
        .map_err(|error| format!("Unpack failed: {error}"))?;

    let failures: Vec<Value> = report
        .failures
        .iter()
        .take(100)
        .map(|failure| json!({ "path": failure.path, "reason": failure.reason }))
        .collect();
    let warnings: Vec<&str> = report.warnings.iter().take(50).map(String::as_str).collect();
    let ok = report.failed == 0 && report.written > 0;
    let message = if ok {
        format!("Unpacked {} file(s) into PAK_UNPACK.", report.written)
    } else if report.failed > 0 {
        format!(
            "Unpacked {} file(s); {} failed and {} skipped.",
            report.written, report.failed, report.skipped
        )
    } else {
        format!(
            "No files were written ({} skipped, {} failed).",
            report.skipped, report.failed
        )
    };

    emitter.result(
        "unpack",
        ok,
        &message,
        json!({
            "pak": pak_path.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default(),
            "output": out_dir.to_string_lossy(),
            "pak_version": summary.version,
            "file_count": summary.file_count,
            "directory_count": summary.directory_count,
            "files_total": report.total,
            "files_written": report.written,
            "files_skipped": report.skipped,
            "files_failed": report.failed,
            "bytes_written": report.bytes_written,
            "manifest": report.manifest_path.as_ref().map(|path| path.to_string_lossy().into_owned()),
            "mount_point": summary.mount_point,
            "failures": failures,
            "warnings": warnings,
            "elapsed_ms": elapsed_ms(&started),
        }),
    );
    Ok(())
}

// ---------------------------------------------------------------------------
// decompile
// ---------------------------------------------------------------------------

struct LuaFileTask {
    input: PathBuf,
    input_rel: String,
    output: PathBuf,
    output_rel: String,
}

struct LuaFileOutcome {
    input_rel: String,
    output_rel: String,
    ok: bool,
    method: &'static str,
    recovered: bool,
    error: Option<String>,
}

fn method_name(method: DecompileMethod) -> &'static str {
    match method {
        DecompileMethod::PlainText => "plain_text",
        DecompileMethod::Strict => "strict",
        DecompileMethod::IgnoreDebug => "ignore_debug",
        DecompileMethod::Permissive => "permissive",
    }
}

fn is_lua_chunk_name(path: &Path) -> bool {
    matches!(
        path.extension()
            .and_then(|ext| ext.to_str())
            .map(str::to_ascii_lowercase)
            .as_deref(),
        Some("lua") | Some("luac")
    )
}

fn is_lua_source_name(path: &Path) -> bool {
    path.extension()
        .and_then(|ext| ext.to_str())
        .map(|ext| ext.eq_ignore_ascii_case("lua"))
        .unwrap_or(false)
}

fn cmd_decompile(emitter: &Arc<Emitter>, args: &ParsedArgs) -> Result<(), String> {
    let started = Instant::now();
    let out_root = args.path("out")?;
    let raw_sources = args.all("source");
    if raw_sources.is_empty() {
        return Err("missing required option --source <label>=<folder>".to_string());
    }

    let mut tasks: Vec<LuaFileTask> = Vec::new();
    let mut seen_outputs: BTreeSet<String> = BTreeSet::new();
    let mut source_labels: Vec<String> = Vec::new();
    let mut skipped_duplicates: Vec<String> = Vec::new();

    for raw in raw_sources {
        let (label, folder) = raw
            .split_once('=')
            .ok_or_else(|| format!("invalid --source '{raw}' (expected label=folder)"))?;
        if label.is_empty()
            || label == "."
            || label == ".."
            || label.contains('/')
            || label.contains('\\')
        {
            return Err(format!("invalid source label '{label}'"));
        }
        let root = PathBuf::from(folder);
        if !root.is_dir() {
            return Err(format!("input folder not found: {}", root.display()));
        }
        source_labels.push(label.to_string());
        for entry in WalkDir::new(&root).follow_links(false).sort_by_file_name() {
            let entry = entry.map_err(|error| format!("cannot scan '{}': {error}", root.display()))?;
            if !entry.file_type().is_file() || !is_lua_chunk_name(entry.path()) {
                continue;
            }
            let relative = entry
                .path()
                .strip_prefix(&root)
                .map_err(|error| format!("cannot map Lua path: {error}"))?;
            let mut output_rel_path = PathBuf::from(label).join(relative);
            output_rel_path.set_extension("lua");
            let output_rel = path_key(&output_rel_path);
            if !seen_outputs.insert(output_rel.clone()) {
                skipped_duplicates.push(format!("{}/{}", label, path_key(relative)));
                continue;
            }
            tasks.push(LuaFileTask {
                input: entry.path().to_path_buf(),
                input_rel: format!("{}/{}", label, path_key(relative)),
                output: out_root.join(&output_rel_path),
                output_rel,
            });
        }
    }

    if tasks.is_empty() {
        return Err(
            "No .lua or .luac files were found in the selected Lua input folders.".to_string(),
        );
    }
    tasks.sort_by(|left, right| left.output_rel.cmp(&right.output_rel));
    fs::create_dir_all(&out_root)
        .map_err(|error| format!("cannot create '{}': {error}", out_root.display()))?;

    let total = tasks.len();
    emitter.log(format!(
        "Decompiling {total} Lua file(s) from {} source folder(s).",
        source_labels.len()
    ));
    let counter = Arc::new(ProgressCounter::new(emitter.clone(), "decompile", total));
    let outputs_dir = out_root.clone();

    let run_one = |task: &LuaFileTask| -> LuaFileOutcome {
        let result = std::panic::catch_unwind(AssertUnwindSafe(|| -> Result<(String, bool), String> {
            let metadata = fs::metadata(&task.input)
                .map_err(|error| format!("cannot read input: {error}"))?;
            if metadata.len() > 256 * 1024 * 1024 {
                return Err("input is larger than 256 MiB".to_string());
            }
            let bytes = fs::read(&task.input)
                .map_err(|error| format!("cannot read input: {error}"))?;
            let decompiled = decompile_original_with_fallback(&bytes)
                .map_err(|error| error.to_string())?;
            write_atomic(&task.output, decompiled.source.as_bytes())?;
            let name = method_name(decompiled.method);
            let recovered = matches!(
                decompiled.method,
                DecompileMethod::IgnoreDebug | DecompileMethod::Permissive
            );
            Ok((name.to_string(), recovered))
        }));

        counter.tick();
        match result {
            Ok(Ok((method, recovered))) => {
                let method: &'static str = match method.as_str() {
                    "plain_text" => "plain_text",
                    "strict" => "strict",
                    "ignore_debug" => "ignore_debug",
                    _ => "permissive",
                };
                LuaFileOutcome {
                    input_rel: task.input_rel.clone(),
                    output_rel: task.output_rel.clone(),
                    ok: true,
                    method,
                    recovered,
                    error: None,
                }
            }
            Ok(Err(error)) => LuaFileOutcome {
                input_rel: task.input_rel.clone(),
                output_rel: task.output_rel.clone(),
                ok: false,
                method: "failed",
                recovered: false,
                error: Some(error),
            },
            Err(payload) => LuaFileOutcome {
                input_rel: task.input_rel.clone(),
                output_rel: task.output_rel.clone(),
                ok: false,
                method: "failed",
                recovered: false,
                error: Some(format!(
                    "decompiler crashed on this chunk: {}",
                    panic_message(payload)
                )),
            },
        }
    };

    let _ = outputs_dir;
    let pool = worker_pool()?;
    let outcomes: Vec<LuaFileOutcome> = pool.install(|| tasks.par_iter().map(run_one).collect());

    let ok_count = outcomes.iter().filter(|outcome| outcome.ok).count();
    let failed = total - ok_count;
    let plain_text = outcomes
        .iter()
        .filter(|outcome| outcome.ok && outcome.method == "plain_text")
        .count();
    let recovered = outcomes.iter().filter(|outcome| outcome.recovered).count();
    let failures: Vec<Value> = outcomes
        .iter()
        .filter_map(|outcome| {
            outcome.error.as_ref().map(|reason| {
                json!({
                    "input": outcome.input_rel,
                    "output": outcome.output_rel,
                    "reason": reason,
                })
            })
        })
        .take(100)
        .collect();
    let warnings: Vec<String> = skipped_duplicates
        .iter()
        .take(20)
        .map(|item| format!("duplicate output skipped: {item}"))
        .collect();

    let ok = failed == 0 && ok_count > 0;
    let message = if ok {
        format!("Decompiled {ok_count} Lua file(s) into LUA_UNPACK.")
    } else {
        format!(
            "Decompiled {ok_count} of {total} Lua file(s); {failed} failed."
        )
    };

    emitter.result(
        "decompile",
        ok,
        &message,
        json!({
            "total": total,
            "ok": ok_count,
            "failed": failed,
            "plain_text": plain_text,
            "recovered": recovered,
            "failures": failures,
            "warnings": warnings,
            "sources": source_labels,
            "output": out_root.to_string_lossy(),
            "elapsed_ms": elapsed_ms(&started),
        }),
    );
    Ok(())
}

// ---------------------------------------------------------------------------
// compile
// ---------------------------------------------------------------------------

struct CompileOutcome {
    input_rel: String,
    output_rel: String,
    ok: bool,
    error: Option<String>,
}

fn cmd_compile(emitter: &Arc<Emitter>, args: &ParsedArgs) -> Result<(), String> {
    let started = Instant::now();
    let input_root = args.path("input")?;
    let out_root = args.path("out")?;
    let mode = args.single("mode")?;
    if mode != "pubg" && mode != "standard" {
        return Err(format!(
            "invalid --mode '{mode}' (expected 'pubg' or 'standard')"
        ));
    }
    let strip = args.has("strip");
    if !input_root.is_dir() {
        return Err(format!(
            "Lua source folder not found: {}",
            input_root.display()
        ));
    }

    let mut rels: Vec<PathBuf> = Vec::new();
    for entry in WalkDir::new(&input_root)
        .follow_links(false)
        .sort_by_file_name()
    {
        let entry =
            entry.map_err(|error| format!("cannot scan '{}': {error}", input_root.display()))?;
        if entry.file_type().is_file() && is_lua_source_name(entry.path()) {
            let relative = entry
                .path()
                .strip_prefix(&input_root)
                .map_err(|error| format!("cannot map Lua source path: {error}"))?;
            rels.push(relative.to_path_buf());
        }
    }
    if rels.is_empty() {
        return Err("No .lua source files were found in LUA_UNPACK.".to_string());
    }
    rels.sort();
    let total = rels.len();
    fs::create_dir_all(&out_root)
        .map_err(|error| format!("cannot create '{}': {error}", out_root.display()))?;

    emitter.log(format!(
        "Compiling {total} Lua source file(s) to {} format.",
        if mode == "pubg" {
            "PUBG Mobile"
        } else {
            "standard Lua 5.3"
        }
    ));
    let counter = Arc::new(ProgressCounter::new(emitter.clone(), "compile", total));
    let mode_owned = mode.to_string();

    let compile_one = |relative: &PathBuf| -> CompileOutcome {
        let input_rel = path_key(relative);
        let input_path = input_root.join(relative);
        let output_path = out_root.join(relative);
        let output_rel = path_key(relative);
        let result = std::panic::catch_unwind(AssertUnwindSafe(|| -> Result<(), String> {
            let source = fs::read(&input_path)
                .map_err(|error| format!("cannot read source: {error}"))?;
            if source.starts_with(b"\x1bLua") {
                return Err(
                    "file is already compiled bytecode; decompile it or edit the .lua source"
                        .to_string(),
                );
            }
            let chunk_name = format!("@LUA_UNPACK/{input_rel}");
            let standard = lua_sys::compile_lua(&source, &chunk_name, strip)
                .map_err(|error| format!("Lua 5.3 syntax error: {error}"))?;
            let bytes = if mode_owned == "pubg" {
                lua_pubg::obfuscate(&standard)?
            } else {
                standard
            };
            write_atomic(&output_path, &bytes)
        }));
        counter.tick();
        match result {
            Ok(Ok(())) => CompileOutcome {
                input_rel,
                output_rel,
                ok: true,
                error: None,
            },
            Ok(Err(error)) => CompileOutcome {
                input_rel,
                output_rel,
                ok: false,
                error: Some(error),
            },
            Err(payload) => CompileOutcome {
                input_rel,
                output_rel,
                ok: false,
                error: Some(format!(
                    "compiler crashed on this file: {}",
                    panic_message(payload)
                )),
            },
        }
    };

    let pool = worker_pool()?;
    let outcomes: Vec<CompileOutcome> = pool.install(|| rels.par_iter().map(compile_one).collect());
    let ok_count = outcomes.iter().filter(|outcome| outcome.ok).count();
    let failed = total - ok_count;
    let failures: Vec<Value> = outcomes
        .iter()
        .filter_map(|outcome| {
            outcome.error.as_ref().map(|reason| {
                json!({
                    "input": outcome.input_rel,
                    "output": outcome.output_rel,
                    "reason": reason,
                })
            })
        })
        .take(100)
        .collect();

    let ok = failed == 0 && ok_count > 0;
    let message = if ok {
        format!("Compiled {ok_count} Lua file(s) into EDITTED.")
    } else {
        format!("Compiled {ok_count} of {total} Lua file(s); {failed} failed.")
    };

    emitter.result(
        "compile",
        ok,
        &message,
        json!({
            "mode": mode,
            "strip": strip,
            "total": total,
            "ok": ok_count,
            "failed": failed,
            "failures": failures,
            "output": out_root.to_string_lossy(),
            "elapsed_ms": elapsed_ms(&started),
        }),
    );
    Ok(())
}

// ---------------------------------------------------------------------------
// repack
// ---------------------------------------------------------------------------

const DEFAULT_REPACK_EXTENSIONS: [&str; 6] = ["uasset", "uexp", "ubulk", "umap", "ini", "lua"];

enum KeyMatch {
    Matched(String),
    Ambiguous(usize),
    NotFound,
}

fn lower_key(key: &str) -> String {
    key.to_ascii_lowercase()
}

fn match_manifest_key(
    relative: &str,
    keys: &BTreeSet<String>,
    lower_keys: &HashMap<String, String>,
    base_index: &HashMap<String, Vec<String>>,
) -> KeyMatch {
    if keys.contains(relative) {
        return KeyMatch::Matched(relative.to_string());
    }

    let slash_offsets: Vec<usize> = relative
        .char_indices()
        .filter_map(|(index, ch)| if ch == '/' { Some(index + 1) } else { None })
        .collect();

    // Longest suffix at a path boundary first (e.g. `PAK_UNPACK/game/a.lua` -> `game/a.lua`).
    for offset in &slash_offsets {
        let suffix = &relative[*offset..];
        if keys.contains(suffix) {
            return KeyMatch::Matched(suffix.to_string());
        }
    }
    let lower_relative = lower_key(relative);
    for offset in &slash_offsets {
        let suffix = &lower_relative[*offset..];
        if let Some(original) = lower_keys.get(suffix) {
            return KeyMatch::Matched(original.clone());
        }
    }

    let base = lower_relative
        .rsplit('/')
        .next()
        .unwrap_or(lower_relative.as_str());
    match base_index.get(base) {
        Some(candidates) if candidates.len() == 1 => {
            KeyMatch::Matched(candidates[0].clone())
        }
        Some(candidates) if candidates.len() > 1 => KeyMatch::Ambiguous(candidates.len()),
        _ => KeyMatch::NotFound,
    }
}

fn manifest_extensions(keys: &BTreeSet<String>) -> Vec<String> {
    let mut extensions: BTreeSet<String> = DEFAULT_REPACK_EXTENSIONS
        .iter()
        .map(|ext| ext.to_string())
        .collect();
    for key in keys {
        if let Some(ext) = Path::new(key)
            .extension()
            .and_then(|value| value.to_str())
            .map(str::to_ascii_lowercase)
        {
            if !ext.is_empty() && ext.len() <= 32 && ext.chars().all(|ch| ch.is_ascii_alphanumeric())
            {
                extensions.insert(ext);
            }
        }
    }
    extensions.into_iter().collect()
}

fn cmd_repack(emitter: &Arc<Emitter>, args: &ParsedArgs) -> Result<(), String> {
    let started = Instant::now();
    let source_pak = args.path("pak")?;
    let unpacked_dir = args.path("unpacked")?;
    let edited_root = args.path("edited")?;
    let output_pak = args.path("out")?;
    let work_dir = args.path("work")?;
    let fast = args.has("fast");
    let verify = !args.has("no-verify");

    if !source_pak.is_file() {
        return Err(format!(
            "Original PAK not found in PAK_ORIGINAL: {}",
            source_pak.display()
        ));
    }
    if !unpacked_dir.is_dir() {
        return Err(format!(
            "Unpacked PAK folder not found: {}",
            unpacked_dir.display()
        ));
    }
    let manifest_path = unpacked_dir.join(MANIFEST_FILE_NAME);
    let manifest = ManifestReader::load(&manifest_path)
        .map_err(|error| format!("Cannot read manifest.json: {error}"))?;
    if manifest.manifest.files.is_empty() {
        return Err("manifest.json contains no file entries.".to_string());
    }
    if !edited_root.is_dir() {
        return Err(format!(
            "EDITTED folder not found: {}",
            edited_root.display()
        ));
    }
    if let (Ok(source_canon), Ok(output_canon)) = (
        fs::canonicalize(&source_pak),
        fs::canonicalize(output_pak.parent().unwrap_or(Path::new("."))),
    ) {
        if output_canon.join(
            output_pak
                .file_name()
                .unwrap_or_else(|| std::ffi::OsStr::new("")),
        ) == source_canon
        {
            return Err("Output PAK must not overwrite the original PAK in PAK_ORIGINAL.".to_string());
        }
    }

    let keys: BTreeSet<String> = manifest.manifest.files.keys().cloned().collect();
    let mut lower_keys: HashMap<String, String> = HashMap::new();
    let mut base_index: HashMap<String, Vec<String>> = HashMap::new();
    for key in &keys {
        lower_keys.entry(lower_key(key)).or_insert_with(|| key.clone());
        let base = key
            .rsplit('/')
            .next()
            .unwrap_or(key.as_str())
            .to_ascii_lowercase();
        base_index.entry(base).or_default().push(key.clone());
    }
    let allowed_extensions = manifest_extensions(&keys);

    // Walk EDITTED and map each candidate onto a PAK-relative manifest key.
    let mut candidates: Vec<PathBuf> = Vec::new();
    for entry in WalkDir::new(&edited_root)
        .follow_links(false)
        .sort_by_file_name()
    {
        let entry = entry.map_err(|error| format!("cannot scan EDITTED: {error}"))?;
        if entry.file_type().is_file()
            && entry.path().extension().is_some()
            && entry
                .path()
                .extension()
                .and_then(|ext| ext.to_str())
                .map(|ext| {
                    allowed_extensions
                        .iter()
                        .any(|allowed| allowed.eq_ignore_ascii_case(ext))
                })
                .unwrap_or(false)
        {
            candidates.push(entry.path().to_path_buf());
        }
    }
    if candidates.is_empty() {
        return Err(
            "EDITTED is empty or has no files matching the unpacked PAK's formats. Compile Lua or add edited files first."
                .to_string(),
        );
    }
    candidates.sort();

    let mut matched: Vec<(PathBuf, String, String)> = Vec::new();
    let mut used_keys: HashMap<String, String> = HashMap::new();
    let mut unmatched: Vec<String> = Vec::new();
    let mut ambiguous: Vec<String> = Vec::new();
    let mut warnings: Vec<String> = Vec::new();
    for source in &candidates {
        let relative = source
            .strip_prefix(&edited_root)
            .map(path_key)
            .unwrap_or_else(|_| path_key(source));
        match match_manifest_key(&relative, &keys, &lower_keys, &base_index) {
            KeyMatch::Matched(key) => {
                if let Some(previous) = used_keys.get(&key) {
                    warnings.push(format!(
                        "'{relative}' ignored: PAK entry '{key}' is already supplied by '{previous}'"
                    ));
                } else {
                    used_keys.insert(key.clone(), relative.clone());
                    matched.push((source.clone(), key, relative));
                }
            }
            KeyMatch::Ambiguous(count) => {
                ambiguous.push(format!("{relative} ({count} same-name entries)"));
            }
            KeyMatch::NotFound => unmatched.push(relative),
        }
    }
    if matched.is_empty() {
        let mut detail = String::new();
        if !unmatched.is_empty() {
            detail.push_str(" Unmatched: ");
            detail.push_str(&unmatched.iter().take(3).cloned().collect::<Vec<_>>().join(", "));
            if unmatched.len() > 3 {
                detail.push_str(", …");
            }
        }
        if !ambiguous.is_empty() {
            detail.push_str(" Ambiguous: ");
            detail.push_str(&ambiguous.iter().take(3).cloned().collect::<Vec<_>>().join(", "));
        }
        return Err(format!(
            "No files in EDITTED match entries in {}.{detail}",
            manifest_path.display()
        ));
    }

    if let Some(parent) = work_dir.parent() {
        fs::create_dir_all(parent)
            .map_err(|error| format!("cannot create work folder: {error}"))?;
    }
    if work_dir.exists() {
        fs::remove_dir_all(&work_dir)
            .map_err(|error| format!("cannot reset work folder: {error}"))?;
    }
    let stage_result = (|| -> Result<Value, String> {
        let stage_edited = work_dir.join("edited");
        fs::create_dir_all(&stage_edited)
            .map_err(|error| format!("cannot create staging folder: {error}"))?;
        fs::copy(&manifest_path, work_dir.join(MANIFEST_FILE_NAME))
            .map_err(|error| format!("cannot copy manifest.json into staging: {error}"))?;
        for (source, key, _relative) in &matched {
            let destination = stage_edited.join(key);
            if let Some(parent) = destination.parent() {
                fs::create_dir_all(parent)
                    .map_err(|error| format!("cannot create '{}': {error}", parent.display()))?;
            }
            fs::copy(source, &destination).map_err(|error| {
                format!(
                    "cannot stage '{}' as '{key}': {error}",
                    source.display()
                )
            })?;
        }

        emitter.log(format!(
            "Matched {} file(s) to {}. Patching slots in place{}…",
            matched.len(),
            source_pak
                .file_name()
                .map(|name| name.to_string_lossy().into_owned())
                .unwrap_or_else(|| "PAK".to_string()),
            if verify { " and verifying" } else { "" }
        ));
        if let Some(parent) = output_pak.parent() {
            fs::create_dir_all(parent)
                .map_err(|error| format!("cannot create RESULT_PAK: {error}"))?;
        }

        let pak = PakFile::open_with(&source_pak, OpenOptions::default())
            .map_err(|error| format!("Cannot open original PAK: {error}"))?;
        let options = RepackOptions {
            input_folder: stage_edited,
            output_pak: output_pak.clone(),
            extensions: allowed_extensions.clone(),
            reuse_blocks: true,
            fast_levels: fast,
            dry_run: false,
            verify,
            delete_on_verify_failure: true,
            strict: false,
        };
        let progress = Progress::with_hook(pak_hook(
            emitter.clone(),
            "repack",
            Some(matched.len() as u64),
        ));
        let report = repack(&pak, &options, &progress)
            .map_err(|error| format!("Repack failed: {error}"))?;

        let verification = report.verification.as_ref().map(|verification| {
            json!({
                "checked": verification.checked,
                "ok": verification.ok,
                "failed": verification.failed,
                "failures": verification.failures.iter().take(50).map(|failure| json!({
                    "path": failure.path,
                    "reason": failure.reason,
                })).collect::<Vec<_>>(),
            })
        });
        let verify_failed = report
            .verification
            .as_ref()
            .map(|verification| verification.failed)
            .unwrap_or(0);
        let successes: Vec<Value> = report
            .successes
            .iter()
            .map(|success| {
                json!({
                    "file": success.file,
                    "compressed": success.compressed,
                    "slot": success.slot,
                    "level": success.level,
                    "blocks": success.blocks,
                })
            })
            .collect();
        let failures: Vec<Value> = report
            .failures
            .iter()
            .map(|failure| json!({ "file": failure.file, "reason": failure.reason }))
            .collect();
        let mut all_warnings: Vec<String> = warnings.clone();
        all_warnings.extend(report.warnings.iter().cloned());

        let ok = report.failed == 0 && report.succeeded > 0 && verify_failed == 0;
        let output_name = output_pak
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_else(|| "result.pak".to_string());
        let message = if ok {
            format!(
                "Repacked {} file(s) into {}{}.",
                report.succeeded,
                output_name,
                if verify { " and verified the output" } else { "" }
            )
        } else if report.succeeded == 0 {
            let reason = report
                .failures
                .first()
                .map(|failure| format!("{}: {}", failure.file, failure.reason))
                .unwrap_or_else(|| "no files were patched".to_string());
            format!("Repack failed: {reason}")
        } else if verify_failed > 0 {
            format!(
                "Verification failed for {} patched entry(ies); the output PAK was removed.",
                verify_failed
            )
        } else {
            format!(
                "Repacked {} file(s); {} failed.",
                report.succeeded, report.failed
            )
        };

        Ok(json!({
            "ok": ok,
            "message": message,
            "output": output_pak.to_string_lossy(),
            "source": source_pak.to_string_lossy(),
            "unpacked": unpacked_dir.to_string_lossy(),
            "processed": report.processed,
            "matched": matched.len(),
            "unmatched": unmatched.iter().take(100).collect::<Vec<_>>(),
            "ambiguous": ambiguous.iter().take(50).collect::<Vec<_>>(),
            "succeeded": report.succeeded,
            "failed": report.failed,
            "dry_run": report.dry_run,
            "verify": verify,
            "verification": verification,
            "successes": successes,
            "failures": failures,
            "warnings": all_warnings.iter().take(100).collect::<Vec<_>>(),
            "bytes_written": report.bytes_written,
            "elapsed_ms": elapsed_ms(&started),
        }))
    })();

    let _ = fs::remove_dir_all(&work_dir);
    let data = stage_result?;
    let ok = data.get("ok").and_then(Value::as_bool).unwrap_or(false);
    let message = data
        .get("message")
        .and_then(Value::as_str)
        .unwrap_or("Repack finished.")
        .to_string();
    emitter.result("repack", ok, &message, data);
    Ok(())
}
