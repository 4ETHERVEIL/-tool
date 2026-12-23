//! Benchmark/validate the native in-process decompiler over a corpus.
//! Usage:
//!   cargo run --release -p yargi-lua --example decompile_corpus -- <dir> [--limit N]
//!       [--jobs N] [--write OUT] [--failures-out PATH]
//! The directory is scanned recursively for `.lua` files; each file is
//! restored and decompiled entirely in-process.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::Instant;

fn main() {
    let mut args = std::env::args().skip(1);
    let directory = PathBuf::from(args.next().expect("usage: <dir> [options]"));
    let mut limit = usize::MAX;
    let mut jobs = 1usize;
    let mut write_dir: Option<PathBuf> = None;
    let mut failures_out: Option<PathBuf> = None;
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--limit" => {
                limit = args
                    .next()
                    .expect("--limit needs a value")
                    .parse()
                    .expect("limit is a number");
            }
            "--jobs" => {
                jobs = args
                    .next()
                    .expect("--jobs needs a value")
                    .parse()
                    .expect("jobs is a number");
            }
            "--write" => write_dir = Some(PathBuf::from(args.next().expect("--write path"))),
            "--failures-out" => {
                failures_out = Some(PathBuf::from(args.next().expect("--failures-out path")))
            }
            other => panic!("unknown argument {other}"),
        }
    }
    let jobs = jobs.max(1);
    if let Some(dir) = &write_dir {
        std::fs::create_dir_all(dir).expect("create output dir");
    }

    let mut files = Vec::new();
    collect(&directory, &mut files);
    files.sort();
    files.truncate(limit);

    let started = Instant::now();
    let next = Mutex::new(0usize);
    let ok = Mutex::new(0usize);
    let failures: Mutex<Vec<(PathBuf, String)>> = Mutex::new(Vec::new());

    std::thread::scope(|scope| {
        for _ in 0..jobs {
            scope.spawn(|| loop {
                let index = {
                    let mut guard = next.lock().expect("next cursor");
                    let index = *guard;
                    *guard += 1;
                    index
                };
                let Some(path) = files.get(index) else {
                    break;
                };
                let bytes = match std::fs::read(path) {
                    Ok(bytes) => bytes,
                    Err(error) => {
                        failures
                            .lock()
                            .expect("failures")
                            .push((path.clone(), format!("read: {error}")));
                        continue;
                    }
                };
                match yargi_lua::decompile::decompile_original(&bytes) {
                    Ok(source) => {
                        *ok.lock().expect("ok") += 1;
                        if let Some(dir) = &write_dir {
                            let name = path
                                .file_stem()
                                .map(|stem| stem.to_string_lossy().into_owned())
                                .unwrap_or_else(|| "output".to_owned());
                            std::fs::write(dir.join(format!("{name}.lua")), source).ok();
                        }
                    }
                    Err(error) => failures
                        .lock()
                        .expect("failures")
                        .push((path.clone(), format!("{error}"))),
                }
            });
        }
    });

    let elapsed = started.elapsed();
    let ok = *ok.lock().expect("ok");
    let failures = failures.into_inner().expect("failures");
    println!(
        "decompiled {ok}/{} files in {:.2}s ({:.1} files/s, {} jobs)",
        files.len(),
        elapsed.as_secs_f64(),
        files.len() as f64 / elapsed.as_secs_f64().max(1e-9),
        jobs
    );
    if let Some(path) = &failures_out {
        let mut file = std::fs::File::create(path).expect("create failures file");
        for (file_path, reason) in &failures {
            writeln!(file, "{}\t{reason}", file_path.display()).expect("write failure line");
        }
    }
    for (path, reason) in failures.iter().take(15) {
        println!("  {}: {reason}", path.display());
    }
}

fn collect(directory: &Path, out: &mut Vec<PathBuf>) {
    let mut stack = vec![directory.to_path_buf()];
    while let Some(current) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&current) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                stack.push(path);
            } else if path.extension().and_then(|ext| ext.to_str()) == Some("lua") {
                out.push(path);
            }
        }
    }
}
