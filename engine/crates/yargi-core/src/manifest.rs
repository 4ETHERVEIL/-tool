//! `manifest.json` generation and reading.
//! The manifest is the contract between extraction and repacking: it records how
//! every extracted file was stored (compression, encryption, block layout) so a
//! modified file can be packed back into exactly the same slots.
//! The generated JSON is byte-compatible with the Python tool (version `3.0`),
//! and version `2.1` manifests are upgraded on read.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::constants::ZSTD_DICT_DIR;
use crate::error::{Error, Result};
use crate::format::PakEntry;
use crate::util::{create_dir_all, long_path, write_file};

/// Current manifest format version.
pub const MANIFEST_VERSION: &str = "3.0";
/// Name of the manifest file inside the extraction root.
pub const MANIFEST_FILE_NAME: &str = "manifest.json";

/// One block entry inside a file entry.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct ManifestBlockInfo {
    /// Logical block index.
    #[serde(default)]
    pub index: u64,
    /// Absolute start offset in the PAK.
    #[serde(default)]
    pub start: u64,
    /// Absolute end offset in the PAK.
    #[serde(default)]
    pub end: u64,
    /// Slot size.
    #[serde(default)]
    pub size: u64,
    /// Logical offset of the block inside the uncompressed file.
    #[serde(default)]
    pub offset_in_file: u64,
    /// Expected maximum (uncompressed) block size.
    #[serde(default)]
    pub max_size: u64,
}

/// Per-file manifest entry.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ManifestFileEntry {
    #[serde(default)]
    pub offset: u64,
    #[serde(default)]
    pub total_size: u64,
    #[serde(default)]
    pub uncompressed_size: u64,
    #[serde(default)]
    pub compression_method: u32,
    #[serde(default)]
    pub compression_method_name: String,
    #[serde(default)]
    pub compression_block_size: u32,
    #[serde(default)]
    pub encrypted: bool,
    #[serde(default)]
    pub encryption_method: u32,
    #[serde(default)]
    pub encryption_method_name: String,
    #[serde(default)]
    pub blocks: Vec<ManifestBlockInfo>,
    #[serde(default)]
    pub num_blocks: u64,
    #[serde(default)]
    pub content_hash: Option<String>,
    #[serde(default)]
    pub unk1: u8,
    #[serde(default)]
    pub unk2: Option<String>,

    /// Present when the file was extracted as fixed-size block files.
    #[serde(default, skip_serializing_if = "is_false")]
    pub extracted_as_blocks: bool,
    /// Block file names written for this parent file (v3.0 field).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub block_filenames: Vec<String>,
    /// Block file names as stored by v2.1 manifests.
    #[serde(default, rename = "block_files", skip_serializing_if = "Vec::is_empty")]
    pub legacy_block_files: Vec<String>,

    /// Unknown fields are preserved so a round-trip never loses information.
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}

fn is_false(value: &bool) -> bool {
    !*value
}

/// One extracted block file description.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ManifestBlockFile {
    /// PAK-relative path of the parent file.
    #[serde(default)]
    pub parent_file: String,
    #[serde(default)]
    pub block_index: u64,
    #[serde(default)]
    pub block_size: u64,
    #[serde(default)]
    pub extracted_filename: String,
    #[serde(default)]
    pub original_filename: String,
    #[serde(default)]
    pub compression_method: u32,
    #[serde(default)]
    pub compression_method_name: String,
    #[serde(default)]
    pub encrypted: bool,
    #[serde(default)]
    pub encryption_method: u32,
}

/// Aggregate statistics stored under `summary`.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ManifestSummary {
    #[serde(default)]
    pub compression_distribution: BTreeMap<String, u64>,
    #[serde(default)]
    pub encryption_distribution: BTreeMap<String, u64>,
    #[serde(default)]
    pub avg_blocks_per_file: f64,
}

/// The complete `manifest.json` document.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Manifest {
    #[serde(default)]
    pub pak_file: String,
    #[serde(default)]
    pub created_at: String,
    #[serde(default)]
    pub version: String,
    #[serde(default)]
    pub total_files: u64,
    #[serde(default)]
    pub total_blocks: u64,
    #[serde(default)]
    pub compression_stats: BTreeMap<String, u64>,
    #[serde(default)]
    pub encryption_stats: BTreeMap<String, u64>,
    #[serde(default)]
    pub extraction_mode: String,
    #[serde(default)]
    pub files: BTreeMap<String, ManifestFileEntry>,
    #[serde(default)]
    pub block_files: BTreeMap<String, ManifestBlockFile>,
    #[serde(default)]
    pub block_file_mappings: BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub summary: Option<ManifestSummary>,
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}

impl Default for Manifest {
    fn default() -> Self {
        Manifest {
            pak_file: String::new(),
            created_at: current_timestamp(),
            version: MANIFEST_VERSION.to_string(),
            total_files: 0,
            total_blocks: 0,
            compression_stats: BTreeMap::new(),
            encryption_stats: BTreeMap::new(),
            extraction_mode: "full".to_string(),
            files: BTreeMap::new(),
            block_files: BTreeMap::new(),
            block_file_mappings: BTreeMap::new(),
            summary: None,
            extra: BTreeMap::new(),
        }
    }
}

/// Local timestamp shaped like Python's `datetime.now().isoformat()`.
pub fn current_timestamp() -> String {
    let now = chrono::Local::now();
    let micros = chrono::Timelike::nanosecond(&now) / 1_000;
    let base = now.format("%Y-%m-%dT%H:%M:%S").to_string();
    if micros == 0 {
        base
    } else {
        format!("{base}.{micros:06}")
    }
}

/// Normalize a path for manifest keys (`\` -> `/`).
pub fn manifest_key(path: &Path) -> String {
    path.to_string_lossy().replace('\\', "/")
}

/// Incrementally builds a manifest during extraction.
#[derive(Debug, Clone)]
pub struct ManifestGenerator {
    manifest: Manifest,
    /// When set, the manifest is flushed after every file.
    realtime_path: Option<PathBuf>,
    last_realtime_files: u64,
}

impl ManifestGenerator {
    /// Create a generator for `pak_name`; `realtime_path` enables incremental writes.
    pub fn new(pak_name: &str, realtime_path: Option<PathBuf>) -> Self {
        let manifest = Manifest {
            pak_file: pak_name.to_string(),
            ..Default::default()
        };
        ManifestGenerator {
            manifest,
            realtime_path,
            last_realtime_files: 0,
        }
    }

    /// Select `full` or `blocks` extraction mode.
    pub fn set_extraction_mode(&mut self, use_block_splitting: bool) {
        self.manifest.extraction_mode = if use_block_splitting {
            "blocks".to_string()
        } else {
            "full".to_string()
        };
    }

    /// Borrow the underlying manifest.
    pub fn manifest(&self) -> &Manifest {
        &self.manifest
    }

    /// Record a fully extracted file.
    pub fn add_file_entry(
        &mut self,
        file_path: &str,
        entry: &PakEntry,
        actual_offset: u64,
        actual_size: u64,
    ) {
        let file_key = file_path.replace('\\', "/");
        let block_size = entry.compression_block_size;
        let blocks: Vec<ManifestBlockInfo> = entry
            .compressed_blocks
            .iter()
            .enumerate()
            .map(|(index, block)| {
                let size = block.len();
                ManifestBlockInfo {
                    index: index as u64,
                    start: block.start,
                    end: block.end,
                    size,
                    offset_in_file: if block_size > 0 {
                        index as u64 * block_size as u64
                    } else {
                        0
                    },
                    max_size: if block_size > 0 {
                        block_size as u64
                    } else {
                        size
                    },
                }
            })
            .collect();

        let file_entry = ManifestFileEntry {
            offset: actual_offset,
            total_size: actual_size,
            uncompressed_size: entry.uncompressed_size,
            compression_method: entry.compression_method,
            compression_method_name: entry.compression_name(),
            compression_block_size: entry.compression_block_size,
            encrypted: entry.encrypted,
            encryption_method: if entry.encrypted {
                entry.encryption_method
            } else {
                0
            },
            encryption_method_name: entry.encryption_name(),
            num_blocks: blocks.len() as u64,
            blocks,
            content_hash: Some(crate::util::hex_encode(&entry.content_hash)),
            unk1: entry.unk1,
            unk2: if entry.unk2.iter().any(|b| *b != 0) {
                Some(crate::util::hex_encode(&entry.unk2))
            } else {
                None
            },
            ..Default::default()
        };

        self.manifest.total_files += 1;
        self.manifest.total_blocks += file_entry.num_blocks;
        *self
            .manifest
            .compression_stats
            .entry(file_entry.compression_method_name.clone())
            .or_insert(0) += 1;
        *self
            .manifest
            .encryption_stats
            .entry(file_entry.encryption_method_name.clone())
            .or_insert(0) += 1;
        self.manifest.files.insert(file_key, file_entry);

        self.maybe_write_realtime();
    }

    /// Record one extracted block file (block-splitting extraction mode).
    pub fn add_block_file_entry(
        &mut self,
        original_file_path: &str,
        block_index: usize,
        block_size: u64,
        entry: &PakEntry,
    ) {
        let file_key = original_file_path.replace('\\', "/");
        let filename = Path::new(&file_key)
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| file_key.clone());
        let stem = Path::new(&filename)
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_else(|| filename.clone());
        let extension = Path::new(&filename)
            .extension()
            .map(|e| format!(".{}", e.to_string_lossy()))
            .unwrap_or_default();
        let extracted_filename = format!("{stem}_block_{block_index}{extension}");

        let block_entry = ManifestBlockFile {
            parent_file: file_key.clone(),
            block_index: block_index as u64,
            block_size,
            extracted_filename: extracted_filename.clone(),
            original_filename: filename,
            compression_method: entry.compression_method,
            compression_method_name: entry.compression_name(),
            encrypted: entry.encrypted,
            encryption_method: if entry.encrypted {
                entry.encryption_method
            } else {
                0
            },
        };
        self.manifest
            .block_files
            .insert(extracted_filename.clone(), block_entry);
        self.manifest
            .block_file_mappings
            .insert(extracted_filename.clone(), file_key.clone());

        let parent = self.manifest.files.entry(file_key).or_insert_with(|| {
            self.manifest.total_files += 1;
            ManifestFileEntry {
                uncompressed_size: entry.uncompressed_size,
                compression_method: entry.compression_method,
                compression_method_name: entry.compression_name(),
                num_blocks: 0,
                extracted_as_blocks: true,
                ..Default::default()
            }
        });
        parent.block_filenames.push(extracted_filename);
        parent.num_blocks += 1;

        self.maybe_write_realtime();
    }

    fn maybe_write_realtime(&mut self) {
        let Some(path) = self.realtime_path.clone() else {
            return;
        };
        if self.manifest.total_files == self.last_realtime_files {
            return;
        }
        self.last_realtime_files = self.manifest.total_files;
        let _ = self.write_to_dir(&path);
    }

    /// Finalize and write `manifest.json` into `dir`.
    pub fn save(&mut self, dir: &Path) -> Result<PathBuf> {
        let path = dir.join(MANIFEST_FILE_NAME);
        self.write_to_dir(dir)?;
        Ok(path)
    }

    /// Serialize into `dir/manifest.json`.
    pub fn write_to_dir(&mut self, dir: &Path) -> Result<()> {
        self.refresh_summary();
        create_dir_all(dir).map_err(|error| Error::io(dir, error))?;
        let path = dir.join(MANIFEST_FILE_NAME);
        let json = serde_json::to_string_pretty(&self.manifest)
            .map_err(|error| Error::Manifest(error.to_string()))?;
        write_file(&path, json.as_bytes()).map_err(|error| Error::io(&path, error))?;
        Ok(())
    }

    fn refresh_summary(&mut self) {
        let avg = if self.manifest.total_files > 0 {
            self.manifest.total_blocks as f64 / self.manifest.total_files as f64
        } else {
            0.0
        };
        self.manifest.summary = Some(ManifestSummary {
            compression_distribution: self.manifest.compression_stats.clone(),
            encryption_distribution: self.manifest.encryption_stats.clone(),
            avg_blocks_per_file: avg,
        });
    }
}

/// Kind of match returned by [`ManifestReader::find`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MatchKind {
    /// The exact key exists.
    Exact,
    /// The key matched after separator normalization.
    Normalized,
    /// Only the file name matched (least reliable).
    FileName,
}

/// Reads a manifest for repacking.
#[derive(Debug, Clone)]
pub struct ManifestReader {
    /// Raw document.
    pub manifest: Manifest,
    /// `full` or `blocks`.
    pub extraction_mode: String,
    /// Block file lookup.
    pub block_files: BTreeMap<String, ManifestBlockFile>,
    /// Block file -> parent file map.
    pub block_file_mappings: BTreeMap<String, String>,
}

impl ManifestReader {
    /// Load a manifest from disk, upgrading v2.1 documents.
    pub fn load(path: &Path) -> Result<Self> {
        let raw = std::fs::read(long_path(path)).map_err(|error| Error::io(path, error))?;
        let text = String::from_utf8_lossy(&raw);
        let manifest: Manifest = serde_json::from_str(&text)
            .map_err(|error| Error::Manifest(format!("{}: {error}", path.display())))?;
        Ok(Self::from_manifest(manifest))
    }

    /// Build a reader from an already parsed document.
    pub fn from_manifest(manifest: Manifest) -> Self {
        let mut reader = ManifestReader {
            extraction_mode: manifest.extraction_mode.clone(),
            block_files: manifest.block_files.clone(),
            block_file_mappings: manifest.block_file_mappings.clone(),
            manifest,
        };
        if reader.manifest.version == "2.1" {
            reader.convert_v21_to_v30();
        }
        reader.extraction_mode = reader.manifest.extraction_mode.clone();
        reader.block_files = reader.manifest.block_files.clone();
        reader.block_file_mappings = reader.manifest.block_file_mappings.clone();
        reader
    }

    /// Whether the PAK was extracted using block splitting.
    pub fn is_block_mode(&self) -> bool {
        self.extraction_mode == "blocks"
    }

    /// Upgrade a v2.1 document in memory.
    fn convert_v21_to_v30(&mut self) {
        let files: Vec<(String, ManifestFileEntry)> = self
            .manifest
            .files
            .iter()
            .map(|(path, info)| (path.clone(), info.clone()))
            .collect();
        for (file_path, file_info) in files {
            if !file_info.extracted_as_blocks {
                continue;
            }
            let legacy = if file_info.legacy_block_files.is_empty() {
                file_info.block_filenames.clone()
            } else {
                file_info.legacy_block_files.clone()
            };
            for (index, block_filename) in legacy.iter().enumerate() {
                let entry = ManifestBlockFile {
                    parent_file: file_path.clone(),
                    block_index: index as u64,
                    block_size: 0,
                    extracted_filename: block_filename.clone(),
                    original_filename: Path::new(&file_path)
                        .file_name()
                        .map(|n| n.to_string_lossy().into_owned())
                        .unwrap_or_default(),
                    compression_method: file_info.compression_method,
                    compression_method_name: file_info.compression_method_name.clone(),
                    encrypted: file_info.encrypted,
                    encryption_method: file_info.encryption_method,
                };
                self.manifest
                    .block_files
                    .insert(block_filename.clone(), entry);
                self.manifest
                    .block_file_mappings
                    .insert(block_filename.clone(), file_path.clone());
            }
        }
        self.manifest.version = MANIFEST_VERSION.to_string();
    }

    fn normalize(path: &str) -> String {
        path.replace('\\', "/")
    }

    /// Find file info with the reference implementation's fallback chain.
    pub fn find(&self, file_path: &str) -> Option<(&ManifestFileEntry, MatchKind)> {
        if let Some(info) = self.manifest.files.get(file_path) {
            return Some((info, MatchKind::Exact));
        }
        let normalized = Self::normalize(file_path);
        for (path, info) in self.manifest.files.iter() {
            if Self::normalize(path) == normalized {
                return Some((info, MatchKind::Normalized));
            }
        }
        let file_name = Path::new(&normalized)
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())?;
        for (path, info) in self.manifest.files.iter() {
            if Path::new(path).file_name().map(|n| n.to_string_lossy())
                == Some(file_name.as_str().into())
            {
                return Some((info, MatchKind::FileName));
            }
        }
        None
    }

    /// All manifest blocks that belong to `file_path`, ordered by index.
    pub fn blocks_for_file(&self, file_path: &str) -> Vec<&ManifestBlockFile> {
        let normalized = Self::normalize(file_path);
        let mut blocks: Vec<&ManifestBlockFile> = self
            .block_files
            .values()
            .filter(|block| Self::normalize(&block.parent_file) == normalized)
            .collect();
        blocks.sort_by_key(|block| block.block_index);
        blocks
    }

    /// Build the block-file lookup used by repacking.
    /// Maps `relative/path/inside/edited/<block file>` to the block descriptor.
    pub fn block_lookup(&self) -> BTreeMap<String, ManifestBlockFile> {
        let mut lookup = BTreeMap::new();
        for block in self.block_files.values() {
            let parent_dir = Path::new(&block.parent_file)
                .parent()
                .map(Path::new)
                .unwrap_or_else(|| Path::new(""));
            let key = manifest_key(&parent_dir.join(&block.extracted_filename));
            lookup.insert(key, block.clone());
        }
        lookup
    }

    /// Whether `dir_name` is the zstd dictionary directory.
    pub fn is_dict_dir(dir_name: &str) -> bool {
        dir_name == ZSTD_DICT_DIR
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::constants::{CM_ZSTD, EM_SM4_4};
    use crate::format::CompressedBlock;

    fn sample_entry() -> PakEntry {
        PakEntry {
            content_hash: [1u8; 20],
            offset: 4096,
            uncompressed_size: 150_000,
            compression_method: CM_ZSTD,
            size: 0,
            unk1: 7,
            unk2: [0u8; 20],
            compressed_blocks: vec![
                CompressedBlock { start: 0, end: 160 },
                CompressedBlock {
                    start: 160,
                    end: 320,
                },
                CompressedBlock {
                    start: 320,
                    end: 480,
                },
            ],
            compression_block_size: 65536,
            encrypted: true,
            encryption_method: EM_SM4_4,
            index_new_sep: 0,
        }
    }

    #[test]
    fn generator_records_file_entries() {
        let mut generator = ManifestGenerator::new("test.pak", None);
        generator.set_extraction_mode(false);
        generator.add_file_entry("dir/Item.uasset", &sample_entry(), 4096, 160);
        let manifest = generator.manifest();
        assert_eq!(manifest.total_files, 1);
        assert_eq!(manifest.total_blocks, 3);
        assert_eq!(manifest.compression_stats.get("CM_ZSTD"), Some(&1));
        assert_eq!(manifest.encryption_stats.get("EM_SM4_4"), Some(&1));
        let entry = manifest.files.get("dir/Item.uasset").unwrap();
        assert_eq!(entry.num_blocks, 3);
        assert_eq!(entry.blocks[1].offset_in_file, 65536);
        assert_eq!(entry.blocks[1].max_size, 65536);
        assert_eq!(entry.encryption_method_name, "EM_SM4_4");
    }

    #[test]
    fn generator_records_block_files() {
        let mut generator = ManifestGenerator::new("test.pak", None);
        generator.set_extraction_mode(true);
        let entry = sample_entry();
        generator.add_block_file_entry("dir/texture.ubulk", 0, 65536, &entry);
        generator.add_block_file_entry("dir/texture.ubulk", 1, 1234, &entry);
        let manifest = generator.manifest();
        assert_eq!(manifest.extraction_mode, "blocks");
        assert_eq!(manifest.total_files, 1);
        assert_eq!(manifest.block_files.len(), 2);
        let block = manifest.block_files.get("texture_block_1.ubulk").unwrap();
        assert_eq!(block.block_index, 1);
        assert_eq!(block.parent_file, "dir/texture.ubulk");
        let parent = manifest.files.get("dir/texture.ubulk").unwrap();
        assert!(parent.extracted_as_blocks);
        assert_eq!(parent.num_blocks, 2);
        assert_eq!(
            parent.block_filenames,
            vec!["texture_block_0.ubulk", "texture_block_1.ubulk"]
        );
    }

    #[test]
    fn json_roundtrip_and_v21_upgrade() {
        let mut generator = ManifestGenerator::new("test.pak", None);
        generator.set_extraction_mode(true);
        generator.add_block_file_entry("dir/a.lua", 0, 10, &sample_entry());
        let dir = tempfile::tempdir().unwrap();
        generator.write_to_dir(dir.path()).unwrap();
        let reader = ManifestReader::load(&dir.path().join(MANIFEST_FILE_NAME)).unwrap();
        assert!(reader.is_block_mode());
        assert_eq!(reader.block_files.len(), 1);
        assert!(reader.find("dir/a.lua").is_some());
        assert_eq!(reader.find("dir/a.lua").unwrap().1, MatchKind::Exact);
        assert_eq!(reader.find("dir\\a.lua").unwrap().1, MatchKind::Normalized);
        assert_eq!(reader.find("other/a.lua").unwrap().1, MatchKind::FileName);

        let v21 = serde_json::json!({
            "pak_file": "old.pak",
            "version": "2.1",
            "extraction_mode": "blocks",
            "files": {
                "x/y.lua": {
                    "uncompressed_size": 5,
                    "compression_method": 1,
                    "compression_method_name": "CM_ZLIB",
                    "encrypted": false,
                    "extracted_as_blocks": true,
                    "block_files": ["y_block_0.lua"]
                }
            }
        });
        let manifest: Manifest = serde_json::from_value(v21).unwrap();
        let reader = ManifestReader::from_manifest(manifest);
        assert_eq!(reader.manifest.version, "3.0");
        let block = reader.block_files.get("y_block_0.lua").unwrap();
        assert_eq!(block.parent_file, "x/y.lua");
        assert_eq!(block.original_filename, "y.lua");
        assert_eq!(reader.block_lookup().len(), 1);
    }

    #[test]
    fn timestamp_shape() {
        let stamp = current_timestamp();
        assert!(stamp.len() >= 19, "{stamp}");
        assert_eq!(&stamp[4..5], "-");
        assert_eq!(&stamp[10..11], "T");
    }
}
