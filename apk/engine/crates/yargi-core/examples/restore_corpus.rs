//! Validate the Rust Lua restore implementation against a captured corpus.
//! Usage:
//!   cargo run -p yargi-core --example restore_corpus -- <orig_dir> <restored_dir>
//! `orig_dir` contains original `.lua` files; `restored_dir` contains the
//! reference restore output named `<stem>_<12 hex>.restored.luac` (the naming
//! the reference front-end uses for its temporary files).

use std::collections::HashMap;
use std::path::{Path, PathBuf};

fn strip_marker(name: &str) -> &str {
    let name = name.strip_suffix(".restored.luac").unwrap_or(name);
    if let Some((head, tail)) = name.rsplit_once('_') {
        if tail.len() == 12 && tail.chars().all(|c| c.is_ascii_hexdigit()) {
            return head;
        }
    }
    name
}

fn main() {
    let mut args = std::env::args().skip(1);
    let original_dir = PathBuf::from(args.next().expect("usage: <orig_dir> <restored_dir>"));
    let restored_dir = PathBuf::from(args.next().expect("usage: <orig_dir> <restored_dir>"));

    let mut originals: HashMap<String, PathBuf> = HashMap::new();
    collect(&original_dir, "lua", &mut originals);

    let mut checked = 0usize;
    let mut ok = 0usize;
    let mut failures: Vec<(PathBuf, String)> = Vec::new();
    let mut input_bytes = 0usize;

    let mut restored_map: HashMap<String, PathBuf> = HashMap::new();
    collect(&restored_dir, "luac", &mut restored_map);
    let mut restored_files: Vec<PathBuf> = restored_map.into_values().collect();
    restored_files.sort();

    let started = std::time::Instant::now();
    for path in &restored_files {
        let Some(stem) = path.file_name().and_then(|name| name.to_str()) else {
            continue;
        };
        let core = strip_marker(stem);
        let Some(original) = originals.get(core) else {
            continue;
        };
        checked += 1;
        let original_bytes = match std::fs::read(original) {
            Ok(bytes) => bytes,
            Err(error) => {
                failures.push((original.clone(), format!("read: {error}")));
                continue;
            }
        };
        let expected = match std::fs::read(path) {
            Ok(bytes) => bytes,
            Err(error) => {
                failures.push((path.clone(), format!("read: {error}")));
                continue;
            }
        };
        input_bytes += original_bytes.len();
        match yargi_core::lua::restore(&original_bytes) {
            Ok(actual) if actual == expected => ok += 1,
            Ok(actual) => failures.push((
                original.clone(),
                format!("bytes differ (len {} vs {})", actual.len(), expected.len()),
            )),
            Err(error) => failures.push((original.clone(), format!("{error:#}"))),
        }
    }
    let elapsed = started.elapsed();
    println!(
        "checked {checked}, identical {ok}, failed {} in {:.3}s ({:.1} MiB/s)",
        failures.len(),
        elapsed.as_secs_f64(),
        input_bytes as f64 / (1 << 20) as f64 / elapsed.as_secs_f64().max(1e-9)
    );
    for (path, reason) in failures.iter().take(20) {
        println!("  {}: {reason}", path.display());
    }
    if !failures.is_empty() {
        std::process::exit(1);
    }
}

fn collect(directory: &Path, extension: &str, out: &mut HashMap<String, PathBuf>) {
    let mut stack = vec![directory.to_path_buf()];
    while let Some(current) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&current) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                stack.push(path);
            } else if path.extension().and_then(|ext| ext.to_str()) == Some(extension) {
                if let Some(stem) = path.file_stem().and_then(|stem| stem.to_str()) {
                    out.insert(stem.to_owned(), path);
                }
            }
        }
    }
}
