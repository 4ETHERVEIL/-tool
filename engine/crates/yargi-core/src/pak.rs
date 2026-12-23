//! High level PAK reader: footer/index parsing, file decoding and extraction.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use memmap2::Mmap;
use rayon::prelude::*;

use crate::compress::decompress_block;
use crate::constants::*;
use crate::crypto::{self, zuc_keystream};
use crate::error::{Error, Result};
use crate::format::{ByteReader, PakEntry, TencentPakInfo};
use crate::manifest::{manifest_key, ManifestGenerator, MANIFEST_FILE_NAME};
use crate::util::{
    create_dir_all, long_path, sanitize_file_name, sanitize_relative, stem_of, write_file,
    write_file_no_mkdir,
};

/// Stack reserved for each extraction worker (deep decode paths stay safe).
const WORKER_STACK_SIZE: usize = 8 * 1024 * 1024;

// ---------------------------------------------------------------------------
// Open options / progress
// ---------------------------------------------------------------------------

/// Behaviour knobs for opening a PAK.
#[derive(Debug, Clone)]
pub struct OpenOptions {
    /// Turn integrity warnings into hard errors.
    pub strict: bool,
    /// Skip the `SHA1(index)` verification.
    pub skip_index_hash_check: bool,
    /// Also verify the RSA-wrapped index hash copy (real game PAKs only).
    pub verify_wrapped_index_hash: bool,
    /// Skip the file-stem CRC32 verification.
    pub skip_stem_hash_check: bool,
    /// Override zstd-dictionary PAK detection.
    pub zstd_dict_pak: Option<bool>,
    /// Try to read PAK versions newer than `MAX_SUPPORTED_VERSION` using the
    /// same footer/index layout (the index hash still validates the parse).
    pub allow_unknown_version: bool,
    /// Maximum decompressed size of a single block (0 = unlimited).
    pub max_block_size: u64,
    /// Maximum decompressed size of a single entry (0 = unlimited).
    pub max_entry_size: u64,
}

impl Default for OpenOptions {
    fn default() -> Self {
        OpenOptions {
            strict: false,
            skip_index_hash_check: false,
            verify_wrapped_index_hash: false,
            skip_stem_hash_check: false,
            zstd_dict_pak: None,
            allow_unknown_version: false,
            max_block_size: 1 << 30,
            max_entry_size: 8 << 30,
        }
    }
}

/// Callback invoked with `(position, optional total, optional message)`.
///
/// Xenora addition: lets a host process (the Android front end) receive real
/// extraction/repack progress without scraping terminal output.
pub type ProgressHook = std::sync::Arc<dyn Fn(u64, Option<u64>, Option<String>) + Send + Sync>;

/// Thin wrapper around an optional progress bar.
#[derive(Clone, Default)]
pub struct Progress {
    bar: Option<indicatif::ProgressBar>,
    hook: Option<ProgressHook>,
}

impl std::fmt::Debug for Progress {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("Progress")
            .field("has_bar", &self.bar.is_some())
            .field("has_hook", &self.hook.is_some())
            .finish()
    }
}

impl Progress {
    /// Create a bar for `total` items.
    pub fn bar(total: u64) -> Self {
        let bar = indicatif::ProgressBar::new(total);
        bar.set_style(
            indicatif::ProgressStyle::with_template(
                "{spinner:.green} [{elapsed_precise}] [{bar:40.cyan/blue}] {pos}/{len} ({per_sec}, ETA {eta}) {msg}",
            )
            .unwrap_or_else(|_| indicatif::ProgressStyle::default_bar()),
        );
        bar.enable_steady_tick(std::time::Duration::from_millis(100));
        Progress { bar: Some(bar), hook: None }
    }

    /// Create a silent progress sink that forwards updates to `hook`.
    /// (Xenora addition; uses a hidden indicatif bar so positions are tracked.)
    pub fn with_hook(hook: ProgressHook) -> Self {
        Progress {
            bar: Some(indicatif::ProgressBar::hidden()),
            hook: Some(hook),
        }
    }

    /// A silent progress sink.
    pub fn hidden() -> Self {
        Progress { bar: None, hook: None }
    }

    fn notify(&self, message: Option<String>) {
        if let (Some(hook), Some(bar)) = (&self.hook, &self.bar) {
            hook(bar.position(), bar.length(), message);
        }
    }

    /// Reset the total item count (e.g. after filtering the task list).
    pub fn set_length(&self, total: u64) {
        if let Some(bar) = &self.bar {
            bar.set_length(total);
        }
        self.notify(None);
    }

    /// Advance by one.
    pub fn inc(&self) {
        if let Some(bar) = &self.bar {
            bar.inc(1);
        }
        self.notify(None);
    }

    /// Set the status message.
    pub fn message(&self, message: impl Into<std::borrow::Cow<'static, str>>) {
        let message = message.into();
        if let Some(bar) = &self.bar {
            bar.set_message(message.to_string());
        }
        self.notify(Some(message.into_owned()));
    }

    /// Finish and clear the bar.
    pub fn finish(&self) {
        if let Some(bar) = &self.bar {
            bar.finish_and_clear();
        }
        self.notify(None);
    }
}

/// A per-file failure.
#[derive(Debug, Clone)]
pub struct FileFailure {
    /// PAK-relative path (or absolute path for output related failures).
    pub path: String,
    /// Human readable reason.
    pub reason: String,
}

/// Extraction options.
#[derive(Debug, Clone)]
pub struct UnpackOptions {
    /// Split every compressed file into `block_split_size` chunks (`_block_N`).
    pub block_split: bool,
    /// Size of the split chunks in bytes.
    pub block_split_size: usize,
    /// Overwrite existing files.
    pub overwrite: bool,
    /// Skip files that already exist (when `overwrite` is false).
    pub skip_existing: bool,
    /// Generate `manifest.json`.
    pub manifest: bool,
    /// Flush the manifest after every file (slower, crash safe).
    pub realtime_manifest: bool,
    /// Create the `edited` helper folder next to the manifest.
    pub create_edited_dir: bool,
    /// Count unsupported entries as skipped instead of failed.
    pub skip_unsupported: bool,
    /// Optional `globset` filter applied to PAK-relative paths.
    pub pattern: Option<globset::GlobSet>,
    /// Worker threads (0 = rayon default).
    pub jobs: usize,
    /// Stop after this many failures (0 = unlimited).
    pub max_errors: usize,
}

impl Default for UnpackOptions {
    fn default() -> Self {
        UnpackOptions {
            block_split: false,
            block_split_size: 64 * 1024,
            overwrite: true,
            skip_existing: false,
            manifest: true,
            realtime_manifest: false,
            create_edited_dir: true,
            skip_unsupported: true,
            pattern: None,
            jobs: 0,
            max_errors: 0,
        }
    }
}

/// Result of an extraction run.
#[derive(Debug, Clone)]
pub struct UnpackReport {
    /// Total matching entries.
    pub total: usize,
    /// Files written.
    pub written: usize,
    /// Files skipped because they already existed.
    pub skipped: usize,
    /// Failed entries.
    pub failed: usize,
    /// Failure details.
    pub failures: Vec<FileFailure>,
    /// Non fatal warnings (hash mismatches, unsupported entries, ...).
    pub warnings: Vec<String>,
    /// Total bytes written.
    pub bytes_written: u64,
    /// Path of the generated manifest, if any.
    pub manifest_path: Option<PathBuf>,
    /// Wall clock duration.
    pub elapsed: Duration,
}

/// Aggregate PAK statistics.
#[derive(Debug, Clone, Default)]
pub struct PakSummary {
    /// Container version.
    pub version: u32,
    /// Container magic.
    pub magic: u32,
    /// Raw mount point string.
    pub mount_point: String,
    /// Number of indexed files.
    pub file_count: usize,
    /// Number of indexed directories.
    pub directory_count: usize,
    /// Sum of declared uncompressed sizes.
    pub total_uncompressed: u64,
    /// Sum of allocated slot sizes.
    pub total_stored: u64,
    /// Number of encrypted entries.
    pub encrypted_files: usize,
    /// Number of compressed entries.
    pub compressed_files: usize,
    /// Compression method histogram.
    pub compression: BTreeMap<String, usize>,
    /// Encryption method histogram.
    pub encryption: BTreeMap<String, usize>,
    /// Whether a zstd dictionary was found.
    pub has_zstd_dictionary: bool,
}

// ---------------------------------------------------------------------------
// PakFile
// ---------------------------------------------------------------------------

/// An opened PAK file (memory mapped).
pub struct PakFile {
    path: PathBuf,
    data: Mmap,
    info: TencentPakInfo,
    mount_point: PathBuf,
    mount_point_raw: String,
    index: BTreeMap<String, BTreeMap<String, PakEntry>>,
    zstd_dictionary: Option<Vec<u8>>,
    warnings: Vec<String>,
    options: OpenOptions,
    /// Sorted starts of every stored data region (used to check that repack
    /// writes stay inside their padding gaps).
    data_starts: Vec<u64>,
}

impl std::fmt::Debug for PakFile {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PakFile")
            .field("path", &self.path)
            .field("version", &self.info.version())
            .field("files", &self.file_count())
            .finish()
    }
}

impl PakFile {
    /// Open a PAK with default options.
    pub fn open(path: impl AsRef<Path>) -> Result<Self> {
        Self::open_with(path, OpenOptions::default())
    }

    /// Open a PAK with explicit options.
    #[allow(unsafe_code)]
    pub fn open_with(path: impl AsRef<Path>, options: OpenOptions) -> Result<Self> {
        let path = path.as_ref().to_path_buf();
        let file = std::fs::File::open(&path).map_err(|error| Error::io(&path, error))?;
        // SAFETY: the mapping is read-only and the file is not modified while the
        // mapping lives; the file handle is owned by the mapping afterwards.
        let data = unsafe { Mmap::map(&file) }.map_err(|error| Error::io(&path, error))?;

        if data.len() < 64 {
            return Err(Error::InvalidHeader(format!(
                "{} is only {} bytes long",
                path.display(),
                data.len()
            )));
        }

        let keystream = zuc_keystream();
        let info = TencentPakInfo::parse(&data, &keystream)?;
        let mut pak = PakFile {
            path,
            data,
            info,
            mount_point: PathBuf::new(),
            mount_point_raw: String::new(),
            index: BTreeMap::new(),
            zstd_dictionary: None,
            warnings: Vec::new(),
            options,
            data_starts: Vec::new(),
        };
        pak.validate_version()?;
        pak.verify_stem_hash()?;
        pak.load_index()?;
        pak.build_data_layout();
        Ok(pak)
    }

    fn validate_version(&mut self) -> Result<()> {
        let version = self.info.version();
        if !(MIN_SUPPORTED_VERSION..=MAX_SUPPORTED_VERSION).contains(&version) {
            if self.options.allow_unknown_version && version > MAX_SUPPORTED_VERSION {
                self.warnings.push(format!(
                    "PAK version {version} is newer than the supported {MAX_SUPPORTED_VERSION}; \
                     trying the v12-compatible layout anyway"
                ));
                return Ok(());
            }
            return Err(Error::UnsupportedVersion {
                version,
                min: MIN_SUPPORTED_VERSION,
                max: MAX_SUPPORTED_VERSION,
            });
        }
        Ok(())
    }

    /// CRC32 over the UTF-32LE encoded file stem, matching the reference tool.
    fn verify_stem_hash(&mut self) -> Result<()> {
        if self.info.version() < 9 || self.options.skip_stem_hash_check {
            return Ok(());
        }
        let stem = self
            .path
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_default();
        let mut bytes = Vec::with_capacity(stem.chars().count() * 4);
        for ch in stem.chars() {
            bytes.extend_from_slice(&(ch as u32).to_le_bytes());
        }
        let computed = crc32fast::hash(&bytes);
        if computed != self.info.stem_hash {
            let message = format!(
                "stem hash mismatch for '{}' (declared {:#010x}, computed {:#010x})",
                stem, self.info.stem_hash, computed
            );
            if self.options.strict {
                return Err(Error::StemHashMismatch {
                    stem,
                    declared: self.info.stem_hash,
                    computed,
                });
            }
            self.warnings.push(message);
        }
        Ok(())
    }

    fn load_index(&mut self) -> Result<()> {
        let offset = usize::try_from(self.info.index_offset())
            .map_err(|_| Error::InvalidHeader("index offset does not fit usize".into()))?;
        let size = usize::try_from(self.info.index_size())
            .map_err(|_| Error::InvalidHeader("index size does not fit usize".into()))?;
        let end = offset
            .checked_add(size)
            .ok_or_else(|| Error::InvalidHeader("index range overflow".into()))?;
        if end > self.data.len() {
            return Err(Error::InvalidHeader(format!(
                "index range {}..{} exceeds file size {}",
                offset,
                end,
                self.data.len()
            )));
        }

        let raw = &self.data[offset..end];
        let index_data: Vec<u8> = if self.info.index_encrypted() {
            crypto::decrypt_index(raw, &self.info)?
        } else {
            raw.to_vec()
        };

        self.verify_index_hash(&index_data)?;
        self.parse_index(&index_data)
    }

    fn verify_index_hash(&mut self, index_data: &[u8]) -> Result<()> {
        if self.options.skip_index_hash_check {
            return Ok(());
        }
        let computed = crate::crypto::rsa::sha1(index_data);
        if self.info.version() >= 8 && self.options.verify_wrapped_index_hash {
            let unwrapped =
                crate::crypto::rsa::rsa_extract(&self.info.packed_index_hash, &RSA_MOD_2);
            if unwrapped.len() != 20 || unwrapped[..] != computed[..] {
                return Err(Error::IndexHashWrappedMismatch);
            }
        }
        if computed != self.info.base.index_hash {
            let message = format!(
                "index hash mismatch (declared {}, computed {})",
                crate::util::hex_encode(&self.info.base.index_hash),
                crate::util::hex_encode(&computed)
            );
            if self.options.strict {
                return Err(Error::IndexHashMismatch {
                    declared: crate::util::hex_encode(&self.info.base.index_hash),
                    computed: crate::util::hex_encode(&computed),
                });
            }
            self.warnings.push(message);
        }
        Ok(())
    }

    fn is_zstd_dict_pak(&self) -> bool {
        if let Some(override_value) = self.options.zstd_dict_pak {
            return override_value;
        }
        self.path
            .file_name()
            .map(|name| name.to_string_lossy().to_lowercase().contains("zsdic"))
            .unwrap_or(false)
    }

    fn parse_index(&mut self, index_data: &[u8]) -> Result<()> {
        let mut reader = ByteReader::new(index_data);
        self.mount_point_raw = reader.string()?;
        self.mount_point = sanitize_relative(&self.mount_point_raw);

        let entry_count = reader.u32()? as usize;
        if entry_count > 10_000_000 {
            return Err(Error::InvalidHeader(format!(
                "index declares an implausible entry count ({entry_count})"
            )));
        }
        let mut entries = Vec::with_capacity(entry_count);
        for _ in 0..entry_count {
            entries.push(PakEntry::parse(&mut reader, self.info.version())?);
        }

        let directory_count = reader.u64()?;
        if directory_count > 10_000_000 {
            return Err(Error::InvalidHeader(format!(
                "index declares an implausible directory count ({directory_count})"
            )));
        }
        let zstd_dict_pak = self.is_zstd_dict_pak();
        let mut index: BTreeMap<String, BTreeMap<String, PakEntry>> = BTreeMap::new();

        for _ in 0..directory_count {
            let dir_raw = reader.string()?;
            let dir_path = sanitize_relative(&dir_raw);
            let dir_key = manifest_key(&dir_path);

            let file_count = reader.u64()?;
            if file_count > 10_000_000 {
                return Err(Error::InvalidHeader(format!(
                    "directory '{dir_raw}' declares an implausible file count ({file_count})"
                )));
            }
            let mut files: BTreeMap<String, PakEntry> = BTreeMap::new();
            for _ in 0..file_count {
                let file_name = reader.string()?;
                let negated = reader.i32()?;
                let index_in_table = !negated;
                if index_in_table < 0 || index_in_table as usize >= entries.len() {
                    return Err(Error::InvalidHeader(format!(
                        "directory '{dir_raw}' references invalid entry index {index_in_table}"
                    )));
                }
                let entry = entries[index_in_table as usize].clone();
                let safe_name = match sanitize_file_name(&file_name) {
                    Some(name) => name.to_string_lossy().into_owned(),
                    None => {
                        self.warnings.push(format!(
                            "skipping unsafe file name '{file_name}' in '{dir_raw}'"
                        ));
                        continue;
                    }
                };
                files.insert(safe_name, entry);
            }

            let dir_name = dir_path
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            // A zstd dictionary directory holds exactly one plain, uncompressed
            // entry. Detect it by structure (not only by the file name) so that
            // renamed/copied dictionary PAKs keep working; ambiguous cases fall
            // back to extracting the directory as regular files.
            if dir_name == ZSTD_DICT_DIR {
                if files.len() == 1 {
                    if let Some((_, dict_entry)) = files.iter().next() {
                        match self.load_zstd_dictionary(dict_entry) {
                            Ok(dictionary) => {
                                self.zstd_dictionary = Some(dictionary);
                                continue;
                            }
                            Err(error) => self.warnings.push(format!(
                                "directory '{dir_raw}' looks like a zstd dictionary but could not be parsed ({error}); extracting it as normal files"
                            )),
                        }
                    }
                } else {
                    let note = format!(
                        "zstd dictionary directory '{dir_raw}' contains {} files (expected 1)",
                        files.len()
                    );
                    if zstd_dict_pak || self.options.strict {
                        self.warnings.push(note);
                    }
                }
            }
            index.entry(dir_key).or_default().extend(files);
        }

        if reader.remaining() > 0 {
            let remaining = reader.remaining();
            // v13+ indexes end with a small trailer (13 bytes in the wild: a
            // length-prefixed duplicate of the mount point). It is not needed
            // for reading or slot patching, so accept it silently.
            if !(self.info.version() >= 13 && remaining <= MAX_INDEX_TRAILER) {
                self.warnings.push(format!(
                    "index parser stopped {remaining} byte(s) before the end of the index"
                ));
            }
        }

        self.index = index;
        Ok(())
    }

    fn load_zstd_dictionary(&self, entry: &PakEntry) -> Result<Vec<u8>> {
        if entry.encrypted || entry.compression_method != CM_NONE {
            return Err(Error::InvalidHeader(
                "zstd dictionary entry must be plain and uncompressed".into(),
            ));
        }
        let raw = self.peek(entry.offset, entry.size)?;
        let mut reader = ByteReader::new(raw);
        let dict_size = reader.u64()?;
        let _unknown = reader.u32()?;
        let repeated = reader.u32()?;
        if dict_size != repeated as u64 {
            return Err(Error::InvalidHeader(format!(
                "zstd dictionary size mismatch ({dict_size} vs {repeated})"
            )));
        }
        let dict_size = usize::try_from(dict_size)
            .map_err(|_| Error::InvalidHeader("zstd dictionary size overflow".into()))?;
        Ok(reader.bytes(dict_size)?.to_vec())
    }

    /// Raw slice of the mapped file.
    pub fn peek(&self, offset: u64, size: u64) -> Result<&[u8]> {
        let start = usize::try_from(offset)
            .map_err(|_| Error::InvalidHeader("offset does not fit usize".into()))?;
        let length = usize::try_from(size)
            .map_err(|_| Error::InvalidHeader("size does not fit usize".into()))?;
        let end = start
            .checked_add(length)
            .ok_or_else(|| Error::InvalidHeader("offset+size overflow".into()))?;
        if end > self.data.len() {
            return Err(Error::InvalidHeader(format!(
                "data range {start}..{end} exceeds file size {}",
                self.data.len()
            )));
        }
        Ok(&self.data[start..end])
    }

    /// Path of the source file.
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Raw mount point as stored in the index.
    pub fn mount_point_raw(&self) -> &str {
        &self.mount_point_raw
    }

    /// Sanitized mount point.
    pub fn mount_point(&self) -> &Path {
        &self.mount_point
    }

    /// Footer information.
    pub fn info(&self) -> &TencentPakInfo {
        &self.info
    }

    /// Collected warnings.
    pub fn warnings(&self) -> &[String] {
        &self.warnings
    }

    /// Zstd dictionary, if this is a dictionary PAK.
    pub fn zstd_dictionary(&self) -> Option<&[u8]> {
        self.zstd_dictionary.as_deref()
    }

    /// Number of indexed files.
    pub fn file_count(&self) -> usize {
        self.index.values().map(|files| files.len()).sum()
    }

    /// Number of indexed directories.
    pub fn directory_count(&self) -> usize {
        self.index.len()
    }

    /// Iterate over `(directory, file name, entry)` tuples.
    pub fn iter_entries(&self) -> impl Iterator<Item = (&str, &str, &PakEntry)> {
        self.index.iter().flat_map(|(dir, files)| {
            files
                .iter()
                .map(move |(name, entry)| (dir.as_str(), name.as_str(), entry))
        })
    }

    /// Iterate over PAK-relative paths (`dir/name`).
    pub fn iter_paths(&self) -> impl Iterator<Item = (String, &PakEntry)> {
        self.iter_entries().map(|(dir, name, entry)| {
            let path = if dir.is_empty() {
                name.to_string()
            } else {
                format!("{dir}/{name}")
            };
            (path, entry)
        })
    }

    /// Look up an entry by its PAK-relative path.
    pub fn find_entry(&self, relative: &str) -> Option<&PakEntry> {
        let normalized = relative.replace('\\', "/");
        let (dir, name) = match normalized.rsplit_once('/') {
            Some((dir, name)) => (dir, name),
            None => ("", normalized.as_str()),
        };
        self.index.get(dir)?.get(name)
    }

    /// Look up an entry by its PAK-relative path, returning the path too.
    pub fn find_entry_path(&self, relative: &str) -> Option<(String, &PakEntry)> {
        let normalized = relative.replace('\\', "/");
        let entry = self.find_entry(&normalized)?;
        let (dir, name) = match normalized.rsplit_once('/') {
            Some((dir, name)) => (dir.to_string(), name.to_string()),
            None => (String::new(), normalized),
        };
        let path = if dir.is_empty() {
            name
        } else {
            format!("{dir}/{name}")
        };
        Some((path, entry))
    }

    /// Find entries whose file name equals `name` (repack fallback).
    pub fn find_by_file_name(&self, name: &str) -> Vec<(String, &PakEntry)> {
        self.iter_paths()
            .filter(|(_, _entry)| {
                self.iter_entries()
                    .any(|(_, file_name, _)| file_name == name)
            })
            .filter(|(path, _)| path.rsplit('/').next() == Some(name))
            .collect()
    }

    /// Decode one entry into its plaintext bytes.
    pub fn read_entry(&self, entry: &PakEntry, stem: &str) -> Result<Vec<u8>> {
        let key_id = entry.encryption_key_id();
        match entry.compression_method {
            CM_NONE => {
                let aligned =
                    crypto::align_encrypted_content_size(entry.size, entry.encryption_method);
                let raw = self.peek(entry.offset, aligned)?;
                let data = if entry.encrypted {
                    crypto::decrypt_block(raw, stem, entry.encryption_method, key_id)?
                } else {
                    raw.to_vec()
                };
                self.check_entry_size(data.len())?;
                Ok(data)
            }
            method => {
                let mut out = Vec::new();
                let order = crypto::generate_block_indices(
                    entry.compressed_blocks.len(),
                    entry.encryption_method,
                );
                for block_index in order {
                    let block = entry.compressed_blocks.get(block_index).ok_or(
                        Error::BlockIndexOutOfRange {
                            index: block_index,
                            count: entry.compressed_blocks.len(),
                        },
                    )?;
                    let slot =
                        crypto::align_encrypted_content_size(block.len(), entry.encryption_method);
                    let raw = self.peek(block.start, slot)?;
                    let payload = if entry.encrypted {
                        crypto::decrypt_block(raw, stem, entry.encryption_method, key_id)?
                    } else {
                        raw.to_vec()
                    };
                    let plain = decompress_block(&payload, self.zstd_dictionary(), method)?;
                    self.check_block_size(plain.len())?;
                    out.extend_from_slice(&plain);
                }
                self.check_entry_size(out.len())?;
                Ok(out)
            }
        }
    }

    /// Build the sorted list of stored data region starts (debug/repack safety).
    fn build_data_layout(&mut self) {
        let mut starts: Vec<u64> = Vec::with_capacity(self.file_count());
        for (_, entry) in self.iter_paths() {
            if entry.compressed_blocks.is_empty() {
                if entry.size > 0 {
                    starts.push(entry.offset);
                }
            } else {
                for block in &entry.compressed_blocks {
                    starts.push(block.start);
                }
            }
        }
        starts.sort_unstable();
        starts.dedup();
        self.data_starts = starts;
    }

    /// Sorted starts of every stored data region.
    pub fn data_starts(&self) -> &[u64] {
        &self.data_starts
    }

    /// First offset that is not data anymore (the index).
    pub fn data_end(&self) -> u64 {
        self.info.index_offset()
    }

    /// Smallest data-region start strictly greater than `after`.
    pub fn next_data_start(&self, after: u64) -> Option<u64> {
        match self.data_starts.binary_search(&after) {
            Ok(index) => self.data_starts.get(index + 1).copied(),
            Err(index) => self.data_starts.get(index).copied(),
        }
    }

    /// Whether `[start, start + len)` stays inside its own slot/padding area.
    /// Encrypted slots are not always 16-byte aligned, so repacking writes
    /// `align_up(slot)` bytes. This check guarantees the extra bytes land in the
    /// padding gap before the next stored region instead of corrupting it.
    pub fn is_write_range_safe(&self, start: u64, len: u64) -> bool {
        let end = match start.checked_add(len) {
            Some(end) => end,
            None => return false,
        };
        if end > self.data_end() {
            return false;
        }
        match self.next_data_start(start) {
            Some(next) => end <= next,
            None => true,
        }
    }

    fn check_block_size(&self, size: usize) -> Result<()> {
        if self.options.max_block_size > 0 && size as u64 > self.options.max_block_size {
            return Err(Error::Message(format!(
                "decompressed block is {} bytes, above the configured limit of {}",
                size, self.options.max_block_size
            )));
        }
        Ok(())
    }

    fn check_entry_size(&self, size: usize) -> Result<()> {
        if self.options.max_entry_size > 0 && size as u64 > self.options.max_entry_size {
            return Err(Error::Message(format!(
                "decompressed entry is {} bytes, above the configured limit of {}",
                size, self.options.max_entry_size
            )));
        }
        Ok(())
    }

    /// Compute aggregate statistics.
    pub fn summary(&self) -> PakSummary {
        let mut summary = PakSummary {
            version: self.info.version(),
            magic: self.info.base.magic,
            mount_point: self.mount_point_raw.clone(),
            directory_count: self.directory_count(),
            has_zstd_dictionary: self.zstd_dictionary.is_some(),
            ..Default::default()
        };
        for (_, entry) in self.iter_paths() {
            summary.file_count += 1;
            summary.total_uncompressed = summary
                .total_uncompressed
                .saturating_add(entry.uncompressed_size);
            summary.total_stored = summary.total_stored.saturating_add(entry.total_slot_size());
            if entry.encrypted {
                summary.encrypted_files += 1;
            }
            if entry.compression_method != CM_NONE {
                summary.compressed_files += 1;
            }
            *summary
                .compression
                .entry(entry.compression_name())
                .or_insert(0) += 1;
            *summary
                .encryption
                .entry(entry.encryption_name())
                .or_insert(0) += 1;
        }
        summary
    }

    /// Extract all (or filtered) entries.
    pub fn unpack(
        &self,
        output_root: &Path,
        options: &UnpackOptions,
        progress: &Progress,
    ) -> Result<UnpackReport> {
        let started = Instant::now();
        let mut report = UnpackReport {
            total: 0,
            written: 0,
            skipped: 0,
            failed: 0,
            failures: Vec::new(),
            warnings: self.warnings.clone(),
            bytes_written: 0,
            manifest_path: None,
            elapsed: Duration::ZERO,
        };

        let target_root = output_root.join(self.mount_point());
        create_dir_all(&target_root).map_err(|error| Error::io(&target_root, error))?;

        // Build the task list first so the progress bar knows the total.
        let mut tasks: Vec<DumpTask> = Vec::new();
        for (dir, name, entry) in self.iter_entries() {
            let rel = if dir.is_empty() {
                name.to_string()
            } else {
                format!("{dir}/{name}")
            };
            if let Some(pattern) = &options.pattern {
                if !pattern.is_match(&rel) {
                    continue;
                }
            }
            let dir_path = sanitize_relative(dir);
            let Some(file_name) = sanitize_file_name(name) else {
                report.failures.push(FileFailure {
                    path: rel,
                    reason: "unsafe file name".into(),
                });
                continue;
            };
            let output_path = target_root.join(dir_path).join(file_name);
            if output_path.exists() && !options.overwrite && options.skip_existing {
                report.skipped += 1;
                continue;
            }
            let split_blocks = options.block_split && !entry.compressed_blocks.is_empty();
            tasks.push(DumpTask {
                entry: entry.clone(),
                stem: Path::new(name)
                    .file_stem()
                    .map(|s| s.to_string_lossy().into_owned())
                    .unwrap_or_else(|| name.to_string()),
                output_path,
                manifest_path: rel,
                split_blocks,
            });
        }
        report.total = tasks.len();
        progress.set_length(tasks.len() as u64);
        progress.message("extracting");

        // Pre-create every output directory once (serially) so the parallel
        // workers do not repeat `create_dir_all` for each of thousands of small
        // files. This removes a major per-file syscall bottleneck on SSD dumps.
        let mut dirs: Vec<PathBuf> = tasks
            .iter()
            .filter_map(|task| task.output_path.parent().map(Path::to_path_buf))
            .collect();
        dirs.sort();
        dirs.dedup();
        for dir in &dirs {
            create_dir_all(dir).map_err(|error| Error::io(dir, error))?;
        }

        struct Outcome {
            written: u64,
            bytes: u64,
            error: Option<String>,
            /// True when the entry uses an encryption method this build cannot handle.
            unsupported: bool,
            /// (original file path, block index, block size)
            block_records: Vec<(String, usize, u64)>,
        }

        let execute = |task: &DumpTask| -> (String, Outcome) {
            let mut outcome = Outcome {
                written: 0,
                bytes: 0,
                error: None,
                unsupported: false,
                block_records: Vec::new(),
            };

            let result = if task.split_blocks {
                self.unpack_blocks_split(task, options)
                    .map(|(bytes, records)| {
                        outcome.block_records = records;
                        bytes
                    })
            } else {
                self.unpack_plain(task, options)
            };
            match result {
                Ok(bytes) => {
                    outcome.written = 1;
                    outcome.bytes = bytes;
                }
                Err(error) => {
                    outcome.unsupported = matches!(
                        error,
                        Error::UnsupportedEncryption { .. }
                            | Error::UnsupportedEntryEncryption { .. }
                            | Error::MissingDynamicKey { .. }
                            | Error::MissingStaticKey { .. }
                    );
                    outcome.error = Some(error.to_string());
                }
            }
            // Live progress: advance the bar as each file finishes inside the
            // worker pool, not after the whole batch (which froze the bar at 0).
            progress.inc();
            (task.manifest_path.clone(), outcome)
        };

        // Always use an explicit pool with a generous stack: extraction decodes
        // and decompresses every entry, and `jobs == 0` means "use every logical
        // core" rather than the rayon global pool (whose default stack is small).
        let threads = if options.jobs == 0 {
            std::thread::available_parallelism()
                .map(|value| value.get())
                .unwrap_or(4)
        } else {
            options.jobs
        };
        let pool = rayon::ThreadPoolBuilder::new()
            .num_threads(threads)
            .stack_size(WORKER_STACK_SIZE)
            .build()
            .map_err(|error| Error::Message(format!("cannot build thread pool: {error}")))?;
        let outcomes: Vec<(String, Outcome)> =
            pool.install(|| tasks.par_iter().map(execute).collect());

        // Apply results serially (manifest order is deterministic).
        let mut generator = if options.manifest {
            let mut generator = ManifestGenerator::new(
                self.path
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default()
                    .as_str(),
                if options.realtime_manifest {
                    Some(output_root.to_path_buf())
                } else {
                    None
                },
            );
            generator.set_extraction_mode(options.block_split);
            Some(generator)
        } else {
            None
        };

        for (task, (_path, outcome)) in tasks.iter().zip(outcomes) {
            if let Some(error) = outcome.error {
                if outcome.unsupported && options.skip_unsupported {
                    report.skipped += 1;
                    report
                        .warnings
                        .push(format!("{}: {error}", task.manifest_path));
                    continue;
                }
                report.failed += 1;
                if report.failures.len() < 1000 {
                    report.failures.push(FileFailure {
                        path: task.manifest_path.clone(),
                        reason: error,
                    });
                }
                if options.max_errors > 0 && report.failed >= options.max_errors {
                    break;
                }
            } else if outcome.written > 0 {
                report.written += 1;
                report.bytes_written += outcome.bytes;
                if let Some(generator) = generator.as_mut() {
                    if task.split_blocks {
                        for (parent, index, size) in &outcome.block_records {
                            generator.add_block_file_entry(parent, *index, *size, &task.entry);
                        }
                    } else {
                        generator.add_file_entry(
                            &task.manifest_path,
                            &task.entry,
                            task.entry.data_offset(),
                            task.entry.data_size(),
                        );
                    }
                }
            }
        }

        if let Some(generator) = generator.as_mut() {
            let manifest_path = generator.save(output_root)?;
            report.manifest_path = Some(manifest_path);
        }
        if options.create_edited_dir {
            let edited = output_root.join("edited");
            if !edited.exists() {
                create_dir_all(&edited).map_err(|error| Error::io(&edited, error))?;
            }
        }

        progress.finish();
        report.elapsed = started.elapsed();
        Ok(report)
    }

    /// Write one entry to disk, returning the number of bytes written.
    fn unpack_plain(&self, task: &DumpTask, options: &UnpackOptions) -> Result<u64> {
        let data = self.read_entry(&task.entry, &task.stem)?;
        if task.output_path.exists() && !options.overwrite {
            return Ok(0);
        }
        // Parent directories were pre-created by `unpack`.
        write_file_no_mkdir(&task.output_path, &data)
            .map_err(|error| Error::io(&task.output_path, error))?;
        Ok(data.len() as u64)
    }

    /// Block-splitting extraction: rebuild the whole file then split it.
    /// Returns `(bytes_written, block_records)` where every record is
    /// `(pak-relative parent path, block index, block size)` for the manifest.
    fn unpack_blocks_split(
        &self,
        task: &DumpTask,
        options: &UnpackOptions,
    ) -> Result<(u64, BlockRecords)> {
        let mut data = self.read_entry(&task.entry, &task.stem)?;
        if task.entry.uncompressed_size > 0 && data.len() as u64 > task.entry.uncompressed_size {
            data.truncate(task.entry.uncompressed_size as usize);
        }
        let file_name = task
            .output_path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let stem = Path::new(&file_name)
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_else(|| file_name.clone());
        let extension = Path::new(&file_name)
            .extension()
            .map(|e| format!(".{}", e.to_string_lossy()))
            .unwrap_or_default();
        let parent = task
            .output_path
            .parent()
            .map(Path::to_path_buf)
            .unwrap_or_default();
        // Parent directories were pre-created by `unpack`.

        let chunk_size = options.block_split_size.max(1);
        let mut written = 0u64;
        let mut records = Vec::new();
        for (index, chunk) in data.chunks(chunk_size).enumerate() {
            let block_path = parent.join(format!("{stem}_block_{index}{extension}"));
            write_file_no_mkdir(&block_path, chunk)
                .map_err(|error| Error::io(&block_path, error))?;
            written += chunk.len() as u64;
            records.push((task.manifest_path.clone(), index, chunk.len() as u64));
        }
        Ok((written, records))
    }

    /// Extract a single entry to an explicit path.
    pub fn extract_entry_to(&self, relative: &str, output_path: &Path) -> Result<u64> {
        let (_, entry) = self
            .find_entry_path(relative)
            .ok_or_else(|| Error::Message(format!("entry not found: {relative}")))?;
        let stem = stem_of(Path::new(relative));
        let data = self.read_entry(entry, &stem)?;
        write_file(output_path, &data).map_err(|error| Error::io(output_path, error))?;
        Ok(data.len() as u64)
    }

    /// Verify that every entry decodes and matches its declared size.
    pub fn verify_all(&self, progress: &Progress) -> VerifyReport {
        let entries: Vec<(String, &PakEntry)> = self.iter_paths().collect();
        let outcomes: Vec<std::result::Result<(), (String, String, bool)>> = entries
            .par_iter()
            .map(|(path, entry)| {
                progress.inc();
                let stem = stem_of(Path::new(path));
                match self.read_entry(entry, &stem) {
                    Ok(data) => {
                        let actual = data.len() as u64;
                        if entry.uncompressed_size > 0
                            && entry.compression_method != CM_NONE
                            && actual < entry.uncompressed_size
                        {
                            Err((
                                path.clone(),
                                format!(
                                    "decoded {actual} bytes but the index declares {}",
                                    entry.uncompressed_size
                                ),
                                false,
                            ))
                        } else {
                            Ok(())
                        }
                    }
                    Err(error) => {
                        let unsupported = matches!(
                            error,
                            Error::UnsupportedEncryption { .. }
                                | Error::UnsupportedEntryEncryption { .. }
                                | Error::MissingDynamicKey { .. }
                                | Error::MissingStaticKey { .. }
                        );
                        Err((path.clone(), error.to_string(), unsupported))
                    }
                }
            })
            .collect();

        let mut report = VerifyReport {
            checked: outcomes.len(),
            ..Default::default()
        };
        for outcome in outcomes {
            match outcome {
                Ok(()) => report.ok += 1,
                Err((path, reason, unsupported)) => {
                    if unsupported {
                        report.unsupported += 1;
                    } else {
                        report.failed += 1;
                    }
                    report.failures.push(FileFailure { path, reason });
                }
            }
        }
        progress.finish();
        report
    }

    /// Copy the PAK to `destination` (used by repacking before patching).
    pub fn copy_to(&self, destination: &Path) -> Result<()> {
        std::fs::copy(&self.path, long_path(destination))
            .map_err(|error| Error::io(destination, error))?;
        Ok(())
    }

    /// Access the mapped bytes (read-only).
    pub fn data(&self) -> &[u8] {
        &self.data
    }

    /// The manifest file name expected next to the extraction root.
    pub fn manifest_file_name() -> &'static str {
        MANIFEST_FILE_NAME
    }
}

/// `(pak-relative parent path, block index, block size)` recorded for the manifest.
type BlockRecords = Vec<(String, usize, u64)>;

/// Task description shared by the extraction helpers.
struct DumpTask {
    entry: PakEntry,
    stem: String,
    output_path: PathBuf,
    manifest_path: String,
    split_blocks: bool,
}

/// Result of verifying a PAK.
#[derive(Debug, Clone, Default)]
pub struct VerifyReport {
    /// Entries checked.
    pub checked: usize,
    /// Entries that decoded correctly.
    pub ok: usize,
    /// Entries that use encryption methods whose key material is not public.
    pub unsupported: usize,
    /// Entries that failed for other reasons.
    pub failed: usize,
    /// Failure details (including unsupported entries).
    pub failures: Vec<FileFailure>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sanitized_mount_point() {
        let path = sanitize_relative("Game/../../etc");
        assert_eq!(path, PathBuf::from("Game/etc"));
    }

    #[test]
    fn open_missing_file_errors() {
        let error = PakFile::open("definitely/not/here.pak").unwrap_err();
        assert!(matches!(error, Error::Io { .. }));
    }

    #[test]
    fn open_tiny_file_errors() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("tiny.pak");
        std::fs::write(&path, [0u8; 10]).unwrap();
        let error = PakFile::open(&path).unwrap_err();
        assert!(matches!(error, Error::InvalidHeader(_)));
    }

    #[test]
    fn progress_is_silent_by_default() {
        let progress = Progress::hidden();
        progress.inc();
        progress.message("x");
        progress.finish();
    }

    #[test]
    fn unpack_advances_progress_once_per_file() {
        // The bar must advance inside the worker pool (live), reaching the task
        // total — not stay at 0 until the batch finishes.
        let fixture =
            PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/paks/edge.pak");
        let pak = PakFile::open(&fixture).unwrap();
        let dir = tempfile::tempdir().unwrap();
        let bar = indicatif::ProgressBar::new(0);
        bar.set_draw_target(indicatif::ProgressDrawTarget::hidden());
        let progress = Progress {
            bar: Some(bar.clone()),
            hook: None,
        };
        let options = UnpackOptions {
            jobs: 2,
            ..Default::default()
        };
        let report = pak.unpack(dir.path(), &options, &progress).unwrap();
        assert!(report.written > 0);
        assert_eq!(bar.position() as usize, report.total);
    }
}
