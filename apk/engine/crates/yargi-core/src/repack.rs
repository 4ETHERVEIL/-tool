//! Repacking: patch modified files into the existing slots of a PAK.
//! The original archive is copied to a temporary file and only the affected
//! byte ranges are overwritten, exactly like the Python tool. This keeps the
//! index, the footer and every untouched file bit-identical.
//! Improvements over the reference implementation:
//! * always writes a full slot (no stale tail bytes from a larger previous file),
//! * refuses unaligned encrypted slots instead of silently corrupting neighbours,
//! * reuses the original compressed/encrypted block whenever the plaintext did
//!   not change (also when the original extracted file is no longer on disk),
//! * verifies the result by re-reading the written archive and comparing hashes.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use crate::compress::{best_effort_size, candidate_levels, find_fitting};
use crate::constants::*;
use crate::crypto;
use crate::error::{Error, Result};
use crate::format::PakEntry;
use crate::manifest::{manifest_key, ManifestReader};
use crate::pak::{FileFailure, OpenOptions, PakFile, Progress};
use crate::util::{create_dir_all, long_path, stem_of};

/// Options for [`repack`].
#[derive(Debug, Clone)]
pub struct RepackOptions {
    /// Folder holding the modified files (usually `unpacked/<pak>/edited`).
    pub input_folder: PathBuf,
    /// Where the patched PAK is written.
    pub output_pak: PathBuf,
    /// File extensions considered for repacking (case insensitive, no dot).
    pub extensions: Vec<String>,
    /// Reuse original compressed blocks when their plaintext did not change.
    pub reuse_blocks: bool,
    /// Try fewer compression levels (much faster, slightly worse fit).
    pub fast_levels: bool,
    /// Plan the repack without writing anything.
    pub dry_run: bool,
    /// Re-open the output and validate the modified entries.
    pub verify: bool,
    /// Remove the output when verification fails.
    pub delete_on_verify_failure: bool,
    /// Turn warnings into errors.
    pub strict: bool,
}

impl Default for RepackOptions {
    fn default() -> Self {
        RepackOptions {
            input_folder: PathBuf::new(),
            output_pak: PathBuf::new(),
            extensions: ["uasset", "uexp", "ubulk", "umap", "ini", "lua"]
                .iter()
                .map(|extension| extension.to_string())
                .collect(),
            reuse_blocks: true,
            fast_levels: false,
            dry_run: false,
            verify: true,
            delete_on_verify_failure: false,
            strict: false,
        }
    }
}

/// One successfully planned/written file.
#[derive(Debug, Clone)]
pub struct RepackSuccess {
    /// PAK-relative path.
    pub file: String,
    /// Compressed payload bytes written.
    pub compressed: u64,
    /// Allocated slot bytes.
    pub slot: u64,
    /// Compression level used (`-1` when reused or uncompressed).
    pub level: i32,
    /// Number of blocks patched.
    pub blocks: usize,
}

/// One failed file.
#[derive(Debug, Clone)]
pub struct RepackFailure {
    /// File name or PAK path.
    pub file: String,
    /// Short reason.
    pub reason: String,
    /// Extra details (sizes, levels, ...).
    pub details: BTreeMap<String, String>,
}

/// Verification summary for the modified entries.
#[derive(Debug, Clone, Default)]
pub struct RepackVerification {
    /// Entries checked.
    pub checked: usize,
    /// Entries that matched expectations.
    pub ok: usize,
    /// Entries that did not.
    pub failed: usize,
    /// Details for failures.
    pub failures: Vec<FileFailure>,
}

/// Result of a repack run.
#[derive(Debug, Clone)]
pub struct RepackReport {
    /// Number of candidate files found in the input folder.
    pub processed: usize,
    /// Files successfully patched.
    pub succeeded: usize,
    /// Files that could not be patched.
    pub failed: usize,
    /// Success details.
    pub successes: Vec<RepackSuccess>,
    /// Failure details.
    pub failures: Vec<RepackFailure>,
    /// Non fatal warnings.
    pub warnings: Vec<String>,
    /// Post-write verification, when enabled.
    pub verification: Option<RepackVerification>,
    /// Total bytes written to the archive.
    pub bytes_written: u64,
    /// Whether nothing was written (dry run).
    pub dry_run: bool,
    /// Output path.
    pub output: PathBuf,
    /// Wall clock duration.
    pub elapsed: Duration,
}

/// Plan for one entry: byte ranges to overwrite.
#[derive(Debug, Clone)]
struct EntryPlan {
    rel_path: String,
    patches: Vec<(u64, Vec<u8>)>,
    compressed_bytes: u64,
    slot_bytes: u64,
    level: i32,
    blocks: usize,
    expected_len: usize,
    expected_sha1: [u8; 20],
}

/// One logical block of an entry with its (optional) new content.
struct LogicalBlock<'a> {
    /// New plaintext for this block, if the user supplied it.
    new_data: Option<&'a [u8]>,
    /// Original plaintext of this block (used to detect unchanged blocks).
    original: Option<Vec<u8>>,
}

/// Repack `pak` using the files found in `options.input_folder`.
pub fn repack(pak: &PakFile, options: &RepackOptions, progress: &Progress) -> Result<RepackReport> {
    let started = Instant::now();
    let mut report = RepackReport {
        processed: 0,
        succeeded: 0,
        failed: 0,
        successes: Vec::new(),
        failures: Vec::new(),
        warnings: pak.warnings().to_vec(),
        verification: None,
        bytes_written: 0,
        dry_run: options.dry_run,
        output: options.output_pak.clone(),
        elapsed: Duration::ZERO,
    };

    if !options.input_folder.is_dir() {
        return Err(Error::Message(format!(
            "input folder not found: {}",
            options.input_folder.display()
        )));
    }

    // Optional manifest next to the extraction root.
    let manifest_path = options
        .input_folder
        .parent()
        .map(|parent| parent.join(crate::manifest::MANIFEST_FILE_NAME));
    let manifest = match manifest_path {
        Some(path) if path.exists() => match ManifestReader::load(&path) {
            Ok(reader) => Some(reader),
            Err(error) => {
                report.warnings.push(format!(
                    "manifest could not be read ({error}); continuing without it"
                ));
                None
            }
        },
        _ => None,
    };

    // Collect candidate files.
    let mut regular_files: Vec<PathBuf> = Vec::new();
    let mut block_files: BTreeMap<String, Vec<(u64, PathBuf)>> = BTreeMap::new();
    let block_lookup = manifest
        .as_ref()
        .map(ManifestReader::block_lookup)
        .unwrap_or_default();

    for entry in walkdir::WalkDir::new(&options.input_folder)
        .follow_links(false)
        .into_iter()
        .filter_map(|entry| entry.ok())
        .filter(|entry| entry.file_type().is_file())
    {
        let path = entry.path().to_path_buf();
        let extension = path
            .extension()
            .map(|ext| ext.to_string_lossy().to_lowercase())
            .unwrap_or_default();
        if !options
            .extensions
            .iter()
            .any(|allowed| allowed.eq_ignore_ascii_case(&extension))
        {
            continue;
        }
        let relative = path
            .strip_prefix(&options.input_folder)
            .map(manifest_key)
            .unwrap_or_else(|_| manifest_key(&path));

        if let Some(block) = block_lookup.get(&relative) {
            block_files
                .entry(manifest_key(Path::new(&block.parent_file)))
                .or_default()
                .push((block.block_index, path));
            continue;
        }
        if let Some(name) = path.file_name().map(|n| n.to_string_lossy().into_owned()) {
            if name.contains("_block_") {
                if let (Some(manifest), Some(parent)) = (&manifest, path.parent()) {
                    let parent_relative = parent
                        .strip_prefix(&options.input_folder)
                        .map(manifest_key)
                        .unwrap_or_default();
                    let matched = manifest.manifest.files.iter().find(|(key, info)| {
                        info.extracted_as_blocks
                            && key.starts_with(&parent_relative)
                            && Path::new(key).parent().map(manifest_key).as_deref()
                                == Some(parent_relative.as_str())
                    });
                    if let Some((parent_key, _)) = matched {
                        let index = parse_block_index(&name).unwrap_or(0);
                        block_files
                            .entry(manifest_key(Path::new(parent_key)))
                            .or_default()
                            .push((index, path));
                        continue;
                    }
                }
            }
        }
        regular_files.push(path);
    }

    for blocks in block_files.values_mut() {
        blocks.sort_by_key(|(index, _)| *index);
    }

    report.processed = regular_files.len() + block_files.len();
    progress.set_length(report.processed as u64);
    progress.message(format!("{} target(s)", report.processed));

    let mut plans: Vec<EntryPlan> = Vec::new();

    // --- regular files -----------------------------------------------------
    for file in &regular_files {
        let relative = file
            .strip_prefix(&options.input_folder)
            .map(manifest_key)
            .unwrap_or_else(|_| manifest_key(file));
        let display = relative.clone();
        let data = match std::fs::read(long_path(file)) {
            Ok(data) => data,
            Err(error) => {
                report.failures.push(RepackFailure {
                    file: display,
                    reason: "cannot read input file".into(),
                    details: BTreeMap::from([("error".to_string(), error.to_string())]),
                });
                report.failed += 1;
                progress.inc();
                continue;
            }
        };

        let candidates = match resolve_entry(pak, &relative, file, manifest.as_ref()) {
            ResolveResult::Found(path, entry) => vec![(path, entry)],
            ResolveResult::Fallback(matches) => {
                if matches.len() > 1 {
                    report.warnings.push(format!(
                        "'{}' matched {} entries by file name; trying each",
                        display,
                        matches.len()
                    ));
                }
                matches
            }
            ResolveResult::NotFound => {
                report.failures.push(RepackFailure {
                    file: display,
                    reason: "no matching PAK entry".into(),
                    details: BTreeMap::new(),
                });
                report.failed += 1;
                progress.inc();
                continue;
            }
        };

        let mut planned = None;
        let mut last_error = None;
        for (pak_path, entry) in candidates {
            let original = load_original_plaintext(pak, &pak_path, entry, options);
            match plan_entry(pak, &pak_path, entry, &data, original.as_deref(), options) {
                Ok(plan) => {
                    report.successes.push(RepackSuccess {
                        file: plan.rel_path.clone(),
                        compressed: plan.compressed_bytes,
                        slot: plan.slot_bytes,
                        level: plan.level,
                        blocks: plan.blocks,
                    });
                    report.succeeded += 1;
                    planned = Some(plan);
                    break;
                }
                Err(error) => last_error = Some((entry.clone(), error)),
            }
        }
        match planned {
            Some(plan) => plans.push(plan),
            None => {
                let reason = last_error
                    .map(|(_, error)| error.to_string())
                    .unwrap_or_else(|| "repack failed".to_string());
                report.failures.push(RepackFailure {
                    file: display,
                    reason,
                    details: BTreeMap::new(),
                });
                report.failed += 1;
            }
        }
        progress.inc();
    }

    // --- files extracted as block files -----------------------------------
    for (parent_path, blocks) in &block_files {
        let Some((pak_path, entry)) = pak.find_entry_path(parent_path) else {
            report.failures.push(RepackFailure {
                file: parent_path.clone(),
                reason: "no matching PAK entry".into(),
                details: BTreeMap::new(),
            });
            report.failed += 1;
            progress.inc();
            continue;
        };
        // Load the original logical blocks (plaintext) for reuse decisions.
        let originals = load_original_blocks(pak, &pak_path, entry, options);
        let mut provided: Vec<Option<Vec<u8>>> = vec![None; entry.compressed_blocks.len()];
        for (block_index, path) in blocks {
            if *block_index as usize >= entry.compressed_blocks.len() {
                report.warnings.push(format!(
                    "'{parent_path}' block {block_index} is out of range"
                ));
                continue;
            }
            match std::fs::read(long_path(path)) {
                Ok(content) => provided[*block_index as usize] = Some(content),
                Err(error) => report.warnings.push(format!(
                    "'{}' block {block_index} could not be read: {error}",
                    path.display()
                )),
            }
        }
        let logical: Vec<LogicalBlock<'_>> = (0..entry.compressed_blocks.len())
            .map(|index| LogicalBlock {
                new_data: provided[index].as_deref(),
                original: originals.get(index).cloned().flatten(),
            })
            .collect();
        let data: Vec<u8> = provided.iter().flatten().flatten().copied().collect();

        let plan = plan_blocks(pak, &pak_path, entry, &logical, &data, options);
        match plan {
            Ok(plan) => {
                report.successes.push(RepackSuccess {
                    file: plan.rel_path.clone(),
                    compressed: plan.compressed_bytes,
                    slot: plan.slot_bytes,
                    level: plan.level,
                    blocks: plan.blocks,
                });
                report.succeeded += 1;
                plans.push(plan);
            }
            Err(error) => {
                report.failures.push(RepackFailure {
                    file: parent_path.clone(),
                    reason: error.to_string(),
                    details: BTreeMap::new(),
                });
                report.failed += 1;
            }
        }
        progress.inc();
    }

    progress.finish();

    if plans.is_empty() {
        report.elapsed = started.elapsed();
        return Ok(report);
    }

    if options.dry_run {
        report.elapsed = started.elapsed();
        return Ok(report);
    }

    // --- apply the patches -------------------------------------------------
    if let Some(parent) = options.output_pak.parent() {
        create_dir_all(parent).map_err(|error| Error::io(parent, error))?;
    }
    let temporary = temp_path(&options.output_pak);
    pak.copy_to(&temporary)?;

    let apply_result = (|| -> Result<u64> {
        use std::io::{Seek, SeekFrom, Write};
        let mut file = std::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .open(long_path(&temporary))
            .map_err(|error| Error::io(&temporary, error))?;
        let mut written = 0u64;
        for plan in &plans {
            for (offset, data) in &plan.patches {
                file.seek(SeekFrom::Start(*offset))
                    .map_err(|error| Error::io(&temporary, error))?;
                file.write_all(data)
                    .map_err(|error| Error::io(&temporary, error))?;
                written += data.len() as u64;
            }
        }
        file.flush().map_err(|error| Error::io(&temporary, error))?;
        file.sync_all()
            .map_err(|error| Error::io(&temporary, error))?;
        Ok(written)
    })();

    let written = match apply_result {
        Ok(written) => written,
        Err(error) => {
            let _ = std::fs::remove_file(long_path(&temporary));
            return Err(error);
        }
    };
    report.bytes_written = written;

    if options.output_pak.exists() {
        let _ = std::fs::remove_file(long_path(&options.output_pak));
    }
    std::fs::rename(long_path(&temporary), long_path(&options.output_pak))
        .map_err(|error| Error::io(&options.output_pak, error))?;

    // --- verification ------------------------------------------------------
    if options.verify {
        match verify_output(&options.output_pak, &plans) {
            Ok(verification) => {
                if verification.failed > 0 {
                    report.warnings.push(format!(
                        "verification failed for {} of {} modified entries",
                        verification.failed, verification.checked
                    ));
                    if options.delete_on_verify_failure {
                        let _ = std::fs::remove_file(long_path(&options.output_pak));
                        report
                            .warnings
                            .push("output deleted because verification failed".into());
                    }
                }
                report.verification = Some(verification);
            }
            Err(error) => {
                report
                    .warnings
                    .push(format!("verification could not run: {error}"));
            }
        }
    }

    report.elapsed = started.elapsed();
    Ok(report)
}

/// Resolved PAK entry for an input file.
enum ResolveResult<'a> {
    Found(String, &'a PakEntry),
    Fallback(Vec<(String, &'a PakEntry)>),
    NotFound,
}

fn resolve_entry<'a>(
    pak: &'a PakFile,
    relative: &str,
    file: &Path,
    manifest: Option<&ManifestReader>,
) -> ResolveResult<'a> {
    // Exact PAK-relative path match wins.
    if let Some((path, entry)) = pak.find_entry_path(relative) {
        // Manifest can flag duplicate file names; keep going if it does not match.
        return ResolveResult::Found(path, entry);
    }
    if let Some(manifest) = manifest {
        if manifest.find(relative).is_some() {
            // The manifest knows this file, but the archive does not: fall back
            // to the file name below.
        }
    }
    let name = file
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let matches = pak.find_by_file_name(&name);
    if matches.is_empty() {
        ResolveResult::NotFound
    } else {
        ResolveResult::Fallback(matches)
    }
}

fn parse_block_index(file_name: &str) -> Option<u64> {
    let (_, rest) = file_name.split_once("_block_")?;
    let digits: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
    digits.parse().ok()
}

/// Original plaintext of a whole entry, preferring the extracted copy on disk.
fn load_original_plaintext(
    pak: &PakFile,
    pak_path: &str,
    entry: &PakEntry,
    options: &RepackOptions,
) -> Option<Vec<u8>> {
    if !options.reuse_blocks {
        return None;
    }
    let unpacked_root = options.input_folder.parent()?;
    let relative = pak_path.replace('/', std::path::MAIN_SEPARATOR_STR);
    // Extracted files live under the mount point, while PAK paths do not.
    let candidates = [
        unpacked_root.join(pak.mount_point()).join(&relative),
        unpacked_root.join(&relative),
    ];
    for on_disk in candidates {
        if on_disk.is_file() {
            if let Ok(data) = std::fs::read(long_path(&on_disk)) {
                return Some(data);
            }
        }
    }
    let stem = stem_of(Path::new(pak_path));
    pak.read_entry(entry, &stem).ok()
}

/// Original plaintext of every logical block of an entry.
fn load_original_blocks(
    pak: &PakFile,
    pak_path: &str,
    entry: &PakEntry,
    options: &RepackOptions,
) -> Vec<Option<Vec<u8>>> {
    let mut out = vec![None; entry.compressed_blocks.len()];
    if !options.reuse_blocks || entry.compressed_blocks.is_empty() {
        return out;
    }
    let stem = stem_of(Path::new(pak_path));
    let order =
        crypto::generate_block_indices(entry.compressed_blocks.len(), entry.encryption_method);
    for (logical, stored) in order.into_iter().enumerate() {
        let Some(block) = entry.compressed_blocks.get(stored) else {
            continue;
        };
        let slot = crypto::align_encrypted_content_size(block.len(), entry.encryption_method);
        let Ok(raw) = pak.peek(block.start, slot) else {
            continue;
        };
        let payload = if entry.encrypted {
            match crypto::decrypt_block(
                raw,
                &stem,
                entry.encryption_method,
                entry.encryption_key_id(),
            ) {
                Ok(data) => data,
                Err(_) => continue,
            }
        } else {
            raw.to_vec()
        };
        let plain = if entry.compression_method == CM_NONE {
            payload
        } else {
            match crate::compress::decompress_block(
                &payload,
                pak.zstd_dictionary(),
                entry.compression_method,
            ) {
                Ok(data) => data,
                Err(_) => continue,
            }
        };
        out[logical] = Some(plain);
    }
    out
}

/// Plan the patches for a regular (non block-file) input file.
fn plan_entry(
    pak: &PakFile,
    pak_path: &str,
    entry: &PakEntry,
    data: &[u8],
    original_plain: Option<&[u8]>,
    options: &RepackOptions,
) -> Result<EntryPlan> {
    if entry.encrypted && entry.encryption_method == EM_UNKNOWN_17 {
        return Err(Error::UnsupportedEntryEncryption {
            method: entry.encryption_method,
        });
    }
    if entry.compressed_blocks.is_empty() {
        return plan_uncompressed(pak, pak_path, entry, data);
    }

    let block_size = if entry.compression_block_size > 0 {
        entry.compression_block_size as usize
    } else {
        DEFAULT_BLOCK_SIZE as usize
    };
    let chunks: Vec<&[u8]> = data.chunks(block_size).collect();
    if chunks.len() > entry.compressed_blocks.len() {
        return Err(Error::Message(format!(
            "file has {} chunk(s) but the slot only has {} block(s)",
            chunks.len(),
            entry.compressed_blocks.len()
        )));
    }

    let mut logical = Vec::with_capacity(entry.compressed_blocks.len());
    let original_chunks: Vec<Option<&[u8]>> = match original_plain {
        Some(plain) => plain.chunks(block_size).map(Some).collect(),
        None => Vec::new(),
    };
    for index in 0..entry.compressed_blocks.len() {
        let new_data = chunks.get(index).copied();
        let original = original_chunks
            .get(index)
            .and_then(|chunk| chunk.map(|c| c.to_vec()));
        logical.push(LogicalBlock { new_data, original });
    }
    plan_blocks(pak, pak_path, entry, &logical, data, options)
}

/// Plan the patches for a multi-block entry from logical block descriptions.
fn plan_blocks(
    pak: &PakFile,
    pak_path: &str,
    entry: &PakEntry,
    logical: &[LogicalBlock<'_>],
    full_data: &[u8],
    options: &RepackOptions,
) -> Result<EntryPlan> {
    let stem = stem_of(Path::new(pak_path));
    let dictionary = pak.zstd_dictionary();
    let levels = candidate_levels(entry.compression_method, options.fast_levels);
    let order =
        crypto::generate_block_indices(entry.compressed_blocks.len(), entry.encryption_method);
    let mut patches: Vec<(u64, Vec<u8>)> = Vec::new();
    let mut compressed_bytes = 0u64;
    let mut slot_bytes = 0u64;
    let mut level_used = -1;
    let mut patched_blocks = 0usize;

    for (logical_index, block_desc) in logical.iter().enumerate() {
        let stored_index = *order
            .get(logical_index)
            .ok_or(Error::BlockIndexOutOfRange {
                index: logical_index,
                count: order.len(),
            })?;
        let block =
            *entry
                .compressed_blocks
                .get(stored_index)
                .ok_or(Error::BlockIndexOutOfRange {
                    index: stored_index,
                    count: entry.compressed_blocks.len(),
                })?;
        let slot = block.len();
        slot_bytes += slot;

        let reuse_raw = if entry.encrypted {
            let aligned = crypto::align_encrypted_content_size(slot, entry.encryption_method);
            pak.peek(block.start, aligned)?.to_vec()
        } else {
            pak.peek(block.start, slot)?.to_vec()
        };

        let unchanged = match (block_desc.new_data, block_desc.original.as_deref()) {
            (Some(new_data), Some(original)) => new_data == original,
            _ => false,
        };
        if unchanged || block_desc.new_data.is_none() {
            // Reuse the original stored bytes; only rewrite when they would differ.
            if reuse_raw.len() as u64
                != crypto::align_encrypted_content_size(slot, entry.encryption_method)
            {
                return Err(Error::Message(format!(
                    "cannot reuse block {logical_index}: stored size {} != slot {slot}",
                    reuse_raw.len()
                )));
            }
            compressed_bytes += slot;
            if !is_same_bytes(pak, block.start, &reuse_raw) {
                patches.push((block.start, reuse_raw));
                patched_blocks += 1;
            }
            continue;
        }
        let new_data = block_desc.new_data.expect("checked above");

        // Target capacity for the compressed payload. Real v14 archives store
        // encrypted slots that are *not* 16-byte aligned; the cipher then rounds
        // up and the extra bytes live in the alignment padding of the next block.
        let capacity = if entry.encrypted {
            crypto::align_encrypted_content_size(slot, entry.encryption_method)
        } else {
            slot
        };

        let Some(attempt) = find_fitting(
            new_data,
            capacity,
            entry.compression_method,
            dictionary,
            &levels,
        )?
        else {
            let (best_size, best_level) =
                best_effort_size(new_data, entry.compression_method, dictionary, &levels)?;
            return Err(Error::SlotOverflow {
                needed: best_size.max(new_data.len() as u64),
                slot,
            })
            .map_err(|error| {
                Error::Message(format!(
                    "{} (best {} bytes at level {}, slot {} bytes; file is too large for its slot)",
                    error, best_size, best_level, slot
                ))
            });
        };
        level_used = level_used.max(attempt.level);
        compressed_bytes += attempt.data.len() as u64;

        let stored = build_stored_payload(
            &attempt.data,
            slot,
            entry.encrypted,
            entry.encryption_method,
            entry.encryption_key_id(),
            &stem,
        )?;
        if !pak.is_write_range_safe(block.start, stored.len() as u64) {
            return Err(Error::Message(format!(
                "cannot repack block {logical_index}: encrypted payload needs {} bytes but only {slot} are allocated before the next stored region",
                stored.len()
            )));
        }
        if !is_same_bytes(pak, block.start, &stored) {
            patches.push((block.start, stored));
            patched_blocks += 1;
        }
    }

    Ok(EntryPlan {
        rel_path: pak_path.to_string(),
        patches,
        compressed_bytes,
        slot_bytes,
        level: level_used,
        blocks: patched_blocks,
        expected_len: full_data.len(),
        expected_sha1: crate::crypto::rsa::sha1(full_data),
    })
}

/// Plan the patch for an uncompressed (block-less) entry.
fn plan_uncompressed(
    pak: &PakFile,
    pak_path: &str,
    entry: &PakEntry,
    data: &[u8],
) -> Result<EntryPlan> {
    let slot = entry.size;
    if data.len() as u64 > slot {
        return Err(Error::SlotOverflow {
            needed: data.len() as u64,
            slot,
        });
    }
    let stem = stem_of(Path::new(pak_path));
    let stored = build_stored_payload(
        data,
        slot,
        entry.encrypted,
        entry.encryption_method,
        entry.encryption_key_id(),
        &stem,
    )?;
    if !pak.is_write_range_safe(entry.offset, stored.len() as u64) {
        return Err(Error::Message(format!(
            "cannot repack entry: payload needs {} bytes but only {slot} are allocated before the next stored region",
            stored.len()
        )));
    }
    let mut patches = Vec::new();
    if !is_same_bytes(pak, entry.offset, &stored) {
        patches.push((entry.offset, stored));
    }
    Ok(EntryPlan {
        rel_path: pak_path.to_string(),
        patches,
        compressed_bytes: data.len() as u64,
        slot_bytes: slot,
        level: -1,
        blocks: 1,
        expected_len: data.len(),
        expected_sha1: crate::crypto::rsa::sha1(data),
    })
}

/// Encrypt (when needed) and zero pad a payload to the full slot size.
/// Encrypted slots are rounded up to the 16-byte cipher block, so the returned
/// buffer may be up to 15 bytes longer than `slot`. The caller guarantees that
/// this padding is available (see `PakFile::is_write_range_safe`).
fn build_stored_payload(
    plaintext: &[u8],
    slot: u64,
    encrypted: bool,
    encryption_method: u32,
    encryption_key_id: u32,
    stem: &str,
) -> Result<Vec<u8>> {
    if !encrypted {
        if plaintext.len() as u64 > slot {
            return Err(Error::SlotOverflow {
                needed: plaintext.len() as u64,
                slot,
            });
        }
        let mut out = vec![0u8; slot as usize];
        out[..plaintext.len()].copy_from_slice(plaintext);
        return Ok(out);
    }
    let cipher_slot = crypto::align_encrypted_content_size(slot, encryption_method);
    if plaintext.len() as u64 > cipher_slot {
        return Err(Error::SlotOverflow {
            needed: plaintext.len() as u64,
            slot: cipher_slot,
        });
    }
    let mut padded = vec![0u8; cipher_slot as usize];
    padded[..plaintext.len()].copy_from_slice(plaintext);
    let cipher = crypto::encrypt_block(&padded, stem, encryption_method, encryption_key_id)?;
    if cipher.len() as u64 != cipher_slot {
        return Err(Error::Message(format!(
            "encrypted payload is {} bytes, expected {cipher_slot}",
            cipher.len()
        )));
    }
    Ok(cipher)
}

fn is_same_bytes(pak: &PakFile, offset: u64, data: &[u8]) -> bool {
    match pak.peek(offset, data.len() as u64) {
        Ok(existing) => existing == data,
        Err(_) => false,
    }
}

fn temp_path(output: &Path) -> PathBuf {
    let mut name = output
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| "output.pak".into());
    name.push_str(".tmp");
    output.with_file_name(name)
}

/// Re-read the written archive and check the modified entries.
fn verify_output(path: &Path, plans: &[EntryPlan]) -> Result<RepackVerification> {
    let pak = PakFile::open_with(
        path,
        OpenOptions {
            strict: false,
            skip_stem_hash_check: true,
            ..Default::default()
        },
    )?;
    let mut verification = RepackVerification::default();
    for plan in plans {
        verification.checked += 1;
        let Some((pak_path, entry)) = pak.find_entry_path(&plan.rel_path) else {
            verification.failed += 1;
            verification.failures.push(FileFailure {
                path: plan.rel_path.clone(),
                reason: "entry disappeared after repacking".into(),
            });
            continue;
        };
        let stem = stem_of(Path::new(&pak_path));
        match pak.read_entry(entry, &stem) {
            Ok(actual) => {
                if actual.len() < plan.expected_len {
                    verification.failed += 1;
                    verification.failures.push(FileFailure {
                        path: plan.rel_path.clone(),
                        reason: format!(
                            "verified {} bytes, expected at least {}",
                            actual.len(),
                            plan.expected_len
                        ),
                    });
                    continue;
                }
                let digest = crate::crypto::rsa::sha1(&actual[..plan.expected_len]);
                if digest != plan.expected_sha1 {
                    verification.failed += 1;
                    verification.failures.push(FileFailure {
                        path: plan.rel_path.clone(),
                        reason: "content hash mismatch after repacking".into(),
                    });
                } else {
                    verification.ok += 1;
                }
            }
            Err(error) => {
                verification.failed += 1;
                verification.failures.push(FileFailure {
                    path: plan.rel_path.clone(),
                    reason: format!("decode failed: {error}"),
                });
            }
        }
    }
    Ok(verification)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn block_index_parsing() {
        assert_eq!(parse_block_index("Item_block_0.uasset"), Some(0));
        assert_eq!(parse_block_index("Item_block_12.uasset"), Some(12));
        assert_eq!(parse_block_index("Item.uasset"), None);
    }

    #[test]
    fn stored_payload_pads_to_slot() {
        let stored = build_stored_payload(b"abc", 8, false, 0, 0, "x").unwrap();
        assert_eq!(stored, b"abc\0\0\0\0\0");
    }

    #[test]
    fn stored_payload_rejects_oversize() {
        let error = build_stored_payload(b"abcdefghij", 8, false, 0, 0, "x").unwrap_err();
        assert!(matches!(error, Error::SlotOverflow { .. }));
    }

    #[test]
    fn stored_payload_rounds_encrypted_slots_up() {
        // A real v14 encrypted slot may be e.g. 21 bytes; the cipher needs 32.
        let plaintext = vec![7u8; 21];
        let stored = build_stored_payload(&plaintext, 21, true, 16, 0, "file").unwrap();
        assert_eq!(stored.len(), 32);
        let back = crate::crypto::decrypt_block(&stored, "file", 16, 0).unwrap();
        assert_eq!(&back[..21], &plaintext[..]);
    }

    #[test]
    fn temp_name() {
        let temp = temp_path(Path::new("out/game.pak"));
        assert_eq!(temp, PathBuf::from("out/game.pak.tmp"));
    }
}
