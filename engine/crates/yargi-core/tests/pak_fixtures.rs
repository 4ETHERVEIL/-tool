//! End-to-end tests against independently generated PAK fixtures.
//! `tests/fixtures/paks/*.pak` are written by `tools/pakgen/gen_pak.py`, which
//! implements the container format from scratch (it does not use the Python
//! reader this crate was ported from). Parsing those archives therefore checks
//! the Rust reader against a second, independent implementation.

use std::path::{Path, PathBuf};

use serde_json::Value;
use sha2::{Digest, Sha256};
use yargi_core::pak::{OpenOptions, PakFile, Progress, UnpackOptions};
use yargi_core::repack::{repack, RepackOptions};

fn fixtures_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/paks")
}

fn fixture_paks() -> Vec<PathBuf> {
    let mut paks: Vec<PathBuf> = std::fs::read_dir(fixtures_dir())
        .expect("fixtures directory exists")
        .filter_map(|entry| entry.ok())
        .map(|entry| entry.path())
        .filter(|path| path.extension().map(|ext| ext == "pak").unwrap_or(false))
        .collect();
    paks.sort();
    assert!(!paks.is_empty(), "no PAK fixtures found");
    paks
}

fn expected_for(pak: &Path) -> Value {
    let path = PathBuf::from(format!("{}.expected.json", pak.display()));
    let text = std::fs::read_to_string(&path)
        .unwrap_or_else(|error| panic!("cannot read {}: {error}", path.display()));
    serde_json::from_str(&text).expect("invalid expected.json")
}

fn sha256(data: &[u8]) -> String {
    let digest = Sha256::digest(data);
    let mut out = String::with_capacity(64);
    for byte in digest {
        out.push_str(&format!("{byte:02x}"));
    }
    out
}

fn mount_prefix(expected: &Value) -> String {
    let mount = expected["sanitized_mount_point"]
        .as_str()
        .unwrap_or_default()
        .replace('\\', "/");
    if mount.is_empty() {
        String::new()
    } else {
        format!("{mount}/")
    }
}

/// Strip the extraction mount point from an expected relative path.
fn pak_relative<'a>(expected: &Value, relative: &'a str) -> &'a str {
    let prefix = mount_prefix(expected);
    relative.strip_prefix(&prefix).unwrap_or(relative)
}

fn stem_of(path: &str) -> String {
    Path::new(path)
        .file_stem()
        .map(|stem| stem.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.to_string())
}

fn decode_all(pak: &PakFile, expected: &Value) -> Vec<(String, Vec<u8>)> {
    let files = expected["files"].as_object().expect("files object");
    let mut out = Vec::new();
    for (relative, info) in files {
        let pak_rel = pak_relative(expected, relative);
        let (path, entry) = pak
            .find_entry_path(pak_rel)
            .unwrap_or_else(|| panic!("entry '{pak_rel}' is missing"));
        if info["unsupported"].as_bool().unwrap_or(false) {
            // Unsupported encryption (e.g. a dynamic key that is not public)
            // must fail with a descriptive error instead of decoding garbage.
            let error = pak
                .read_entry(entry, &stem_of(&path))
                .expect_err("unsupported entry should not decode");
            let message = error.to_string();
            assert!(
                message.contains("dynamic encryption key") || message.contains("unsupported"),
                "unexpected error for '{pak_rel}': {message}"
            );
            continue;
        }
        let data = pak
            .read_entry(entry, &stem_of(&path))
            .unwrap_or_else(|error| panic!("cannot read '{pak_rel}': {error}"));
        assert_eq!(
            data.len() as u64,
            info["size"].as_u64().unwrap(),
            "decoded size mismatch for '{pak_rel}'"
        );
        assert_eq!(
            sha256(&data),
            info["sha256"].as_str().unwrap(),
            "decoded hash mismatch for '{pak_rel}'"
        );
        out.push((relative.clone(), data));
    }
    out
}

#[test]
fn fixtures_parse_and_decode() {
    for pak_path in fixture_paks() {
        let expected = expected_for(&pak_path);
        let pak = PakFile::open(&pak_path)
            .unwrap_or_else(|error| panic!("cannot open {}: {error}", pak_path.display()));

        assert_eq!(
            pak.info().version(),
            expected["version"].as_u64().unwrap() as u32,
            "version mismatch for {}",
            pak_path.display()
        );
        assert_eq!(
            pak.mount_point_raw(),
            expected["mount_point"].as_str().unwrap()
        );
        assert_eq!(
            pak.mount_point().to_string_lossy().replace('\\', "/"),
            expected["sanitized_mount_point"].as_str().unwrap()
        );

        let files = expected["files"].as_object().unwrap();
        for (relative, info) in files {
            let pak_rel = pak_relative(&expected, relative);
            let (path, entry) = pak
                .find_entry_path(pak_rel)
                .unwrap_or_else(|| panic!("{}: missing entry {pak_rel}", pak_path.display()));
            assert_eq!(
                entry.compression_method,
                info["compression_method"].as_u64().unwrap() as u32,
                "compression method mismatch for {pak_rel}"
            );
            assert_eq!(
                entry.compression_name(),
                info["compression_method_name"].as_str().unwrap()
            );
            assert_eq!(
                entry.encryption_name(),
                info["encryption_method_name"].as_str().unwrap()
            );
            assert_eq!(
                entry.encrypted,
                info["encrypted"].as_bool().unwrap(),
                "encrypted flag mismatch for {pak_rel}"
            );
            assert_eq!(
                entry.compressed_blocks.len() as u64,
                info["num_blocks"].as_u64().unwrap(),
                "block count mismatch for {pak_rel}"
            );
            assert_eq!(
                entry.uncompressed_size,
                info["uncompressed_size"].as_u64().unwrap(),
                "uncompressed size mismatch for {pak_rel}"
            );
            if info["unsupported"].as_bool().unwrap_or(false) {
                assert!(
                    info["sha256"].is_null(),
                    "unsupported entries carry no hash"
                );
            }
            let _ = path;
        }

        // Every expected file decodes to the expected bytes.
        decode_all(&pak, &expected);

        // Dictionary detection for the zsdic fixture.
        if let Some(dict_sha) = expected["dict_sha256"].as_str() {
            let dictionary = pak
                .zstd_dictionary()
                .expect("dictionary should be detected");
            assert_eq!(sha256(dictionary), dict_sha);
        }
    }
}

#[test]
fn unpack_writes_expected_tree_and_manifest() {
    for pak_path in fixture_paks() {
        let expected = expected_for(&pak_path);
        let temp = tempfile::tempdir().unwrap();
        let unpacked = temp.path().join("unpacked").join(
            pak_path
                .file_stem()
                .map(|stem| stem.to_string_lossy().into_owned())
                .unwrap(),
        );

        let pak = PakFile::open(&pak_path).unwrap();
        let options = UnpackOptions {
            jobs: 4,
            ..Default::default()
        };
        let report = pak
            .unpack(&unpacked, &options, &Progress::hidden())
            .unwrap_or_else(|error| panic!("unpack failed for {}: {error}", pak_path.display()));

        assert_eq!(
            report.failed,
            0,
            "unpack failures for {}: {:?}",
            pak_path.display(),
            report.failures
        );
        let unsupported = expected["files"]
            .as_object()
            .unwrap()
            .values()
            .filter(|info| info["unsupported"].as_bool().unwrap_or(false))
            .count();
        assert_eq!(
            report.written,
            expected["files"].as_object().unwrap().len() - unsupported,
            "written file count mismatch for {}",
            pak_path.display()
        );
        assert_eq!(
            report.skipped,
            unsupported,
            "unsupported entries should be skipped for {}",
            pak_path.display()
        );
        assert!(unpacked.join("manifest.json").is_file());
        assert!(unpacked.join("edited").is_dir());

        for (relative, info) in expected["files"].as_object().unwrap() {
            if info["unsupported"].as_bool().unwrap_or(false) {
                continue;
            }
            let path = unpacked.join(relative.replace('/', std::path::MAIN_SEPARATOR_STR));
            let data = std::fs::read(&path).unwrap_or_else(|error| {
                panic!("cannot read extracted {}: {error}", path.display())
            });
            assert_eq!(
                data.len() as u64,
                info["size"].as_u64().unwrap(),
                "extracted size mismatch for {relative}"
            );
            assert_eq!(
                sha256(&data),
                info["sha256"].as_str().unwrap(),
                "extracted hash mismatch for {relative}"
            );
        }

        // The manifest must describe every file we wrote.
        let manifest_text = std::fs::read_to_string(unpacked.join("manifest.json")).unwrap();
        let manifest: Value = serde_json::from_str(&manifest_text).unwrap();
        assert_eq!(manifest["version"], "3.0");
        assert_eq!(
            manifest["total_files"].as_u64().unwrap(),
            (expected["files"].as_object().unwrap().len() - unsupported) as u64
        );
        assert_eq!(
            manifest["pak_file"],
            pak_path.file_name().unwrap().to_string_lossy().as_ref()
        );
    }
}

#[test]
fn block_split_mode_roundtrips_file_contents() {
    for pak_path in fixture_paks() {
        let expected = expected_for(&pak_path);
        let temp = tempfile::tempdir().unwrap();
        let unpacked = temp.path().join("unpacked").join("split");
        let pak = PakFile::open(&pak_path).unwrap();
        let options = UnpackOptions {
            block_split: true,
            jobs: 2,
            ..Default::default()
        };
        let report = pak
            .unpack(&unpacked, &options, &Progress::hidden())
            .unwrap();
        assert_eq!(
            report.failed, 0,
            "block split failures: {:?}",
            report.failures
        );

        let manifest_text = std::fs::read_to_string(unpacked.join("manifest.json")).unwrap();
        let manifest: Value = serde_json::from_str(&manifest_text).unwrap();
        assert_eq!(manifest["extraction_mode"], "blocks");
        let unsupported = expected["files"]
            .as_object()
            .unwrap()
            .values()
            .filter(|info| info["unsupported"].as_bool().unwrap_or(false))
            .count();
        assert_eq!(
            manifest["total_files"].as_u64().unwrap(),
            (expected["files"].as_object().unwrap().len() - unsupported) as u64,
            "manifest should describe every extracted file"
        );
        assert!(
            !manifest["block_files"].as_object().unwrap().is_empty(),
            "manifest should list the extracted block files"
        );

        for (relative, info) in expected["files"].as_object().unwrap() {
            if info["unsupported"].as_bool().unwrap_or(false) {
                continue;
            }
            let path = unpacked.join(relative.replace('/', std::path::MAIN_SEPARATOR_STR));
            let compressed = info["num_blocks"].as_u64().unwrap() > 0;
            if !compressed {
                // Block splitting only applies to compressed entries.
                let data = std::fs::read(&path).unwrap();
                assert_eq!(sha256(&data), info["sha256"].as_str().unwrap());
                continue;
            }
            let directory = path.parent().unwrap();
            let file_name = path.file_name().unwrap().to_string_lossy().into_owned();
            let stem = Path::new(&file_name)
                .file_stem()
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap();
            let extension = Path::new(&file_name)
                .extension()
                .map(|e| format!(".{}", e.to_string_lossy()))
                .unwrap_or_default();
            let mut assembled = Vec::new();
            for index in 0.. {
                let block_path = directory.join(format!("{stem}_block_{index}{extension}"));
                if !block_path.is_file() {
                    break;
                }
                assembled.extend_from_slice(&std::fs::read(&block_path).unwrap());
            }
            assert_eq!(
                assembled.len() as u64,
                info["size"].as_u64().unwrap(),
                "reassembled size mismatch for {relative}"
            );
            assert_eq!(
                sha256(&assembled),
                info["sha256"].as_str().unwrap(),
                "reassembled hash mismatch for {relative}"
            );
        }
    }
}

fn unpack_for_repack(pak_path: &Path) -> (tempfile::TempDir, PathBuf, PakFile) {
    let temp = tempfile::tempdir().unwrap();
    let unpacked = temp.path().join("unpacked").join(
        pak_path
            .file_stem()
            .map(|stem| stem.to_string_lossy().into_owned())
            .unwrap(),
    );
    let pak = PakFile::open(pak_path).unwrap();
    let report = pak
        .unpack(
            &unpacked,
            &UnpackOptions {
                jobs: 2,
                ..Default::default()
            },
            &Progress::hidden(),
        )
        .unwrap();
    assert_eq!(report.failed, 0);
    (temp, unpacked, pak)
}

fn modify_file(path: &Path, flip_bytes: usize) {
    let mut data = std::fs::read(path).unwrap();
    assert!(!data.is_empty());
    let step = (data.len() / flip_bytes.max(1)).max(1);
    for index in (0..data.len()).step_by(step).take(flip_bytes) {
        data[index] ^= 0x01;
    }
    std::fs::write(path, data).unwrap();
}

#[test]
fn repack_updates_modified_file_and_keeps_others() {
    for pak_path in fixture_paks() {
        let expected = expected_for(&pak_path);
        let (temp, unpacked, pak) = unpack_for_repack(&pak_path);
        let mut candidates: Vec<(&String, &Value)> =
            expected["files"].as_object().unwrap().iter().collect();
        // Prefer entries that cannot fail the slot check (uncompressed files),
        // then the rest. A compressed fixture may legitimately be too small to
        // hold a recompressed payload, so the test takes the first candidate
        // that actually fits - just like a real modding session.
        candidates.sort_by_key(|(_, info)| {
            let compression = info["compression_method"].as_u64().unwrap_or(0);
            let encrypted = info["encrypted"].as_bool().unwrap_or(false);
            match (compression, encrypted) {
                (0, true) => 0,
                (0, false) => 1,
                _ => 2,
            }
        });

        let edited_root = unpacked.join("edited");
        let mut last_error = String::new();
        let mut verified = false;

        for (index, (relative, _info)) in candidates.iter().enumerate() {
            if _info["unsupported"].as_bool().unwrap_or(false) {
                continue;
            }
            let pak_rel = pak_relative(&expected, relative).to_string();
            let extracted = unpacked.join(relative.replace('/', std::path::MAIN_SEPARATOR_STR));
            let Ok(original) = std::fs::read(&extracted) else {
                continue;
            };
            if original.is_empty() {
                continue;
            }
            // Same length, only a handful of flipped bytes: the modified payload
            // must still fit the original slot, like a real game mod.
            let mut modified = original.clone();
            let step = (modified.len() / 8).max(1);
            for offset in (0..modified.len()).step_by(step).take(4) {
                modified[offset] ^= 0x01;
            }

            if edited_root.exists() {
                std::fs::remove_dir_all(&edited_root).unwrap();
            }
            let edited_path = edited_root.join(pak_rel.replace('/', std::path::MAIN_SEPARATOR_STR));
            std::fs::create_dir_all(edited_path.parent().unwrap()).unwrap();
            std::fs::write(&edited_path, &modified).unwrap();

            let extension = Path::new(&pak_rel)
                .extension()
                .map(|ext| ext.to_string_lossy().to_lowercase())
                .unwrap_or_default();
            let output = temp.path().join(format!("repacked_{index}.pak"));
            let report = match repack(
                &pak,
                &RepackOptions {
                    input_folder: edited_root.clone(),
                    output_pak: output.clone(),
                    extensions: vec![extension],
                    verify: true,
                    ..Default::default()
                },
                &Progress::hidden(),
            ) {
                Ok(report) => report,
                Err(error) => {
                    last_error = error.to_string();
                    continue;
                }
            };
            if report.failed > 0 || report.succeeded != 1 {
                last_error = format!("{:?}", report.failures);
                continue;
            }
            let verification = report.verification.expect("verification should run");
            assert_eq!(
                verification.failed,
                0,
                "verification failures for {}: {:?}",
                pak_path.display(),
                verification.failures
            );

            // Re-open the repacked archive and check the modified file.
            let repacked = PakFile::open(&output).unwrap();
            let (path, entry) = repacked
                .find_entry_path(&pak_rel)
                .unwrap_or_else(|| panic!("modified entry missing in {}", output.display()));
            let data = repacked.read_entry(entry, &stem_of(&path)).unwrap();
            assert_eq!(
                &data[..modified.len()],
                &modified[..],
                "modified content mismatch for {pak_rel} in {}",
                pak_path.display()
            );

            // Every other file must be bit identical to before.
            for (other_relative, other_info) in expected["files"].as_object().unwrap() {
                if other_relative == *relative
                    || other_info["unsupported"].as_bool().unwrap_or(false)
                {
                    continue;
                }
                let other_rel = pak_relative(&expected, other_relative);
                let (other_path, other_entry) = repacked.find_entry_path(other_rel).unwrap();
                let other_data = repacked
                    .read_entry(other_entry, &stem_of(&other_path))
                    .unwrap();
                assert_eq!(
                    sha256(&other_data),
                    other_info["sha256"].as_str().unwrap(),
                    "untouched file changed for {other_rel} in {}",
                    pak_path.display()
                );
            }
            verified = true;
            break;
        }
        assert!(
            verified,
            "no candidate could be repacked for {}: {last_error}",
            pak_path.display()
        );
    }
}

#[test]
fn repack_from_block_files() {
    let pak_path = fixtures_dir().join("basic.pak");
    let expected = expected_for(&pak_path);
    let temp = tempfile::tempdir().unwrap();
    let unpacked = temp.path().join("unpacked").join("basic");
    let pak = PakFile::open(&pak_path).unwrap();
    let report = pak
        .unpack(
            &unpacked,
            &UnpackOptions {
                block_split: true,
                jobs: 2,
                ..Default::default()
            },
            &Progress::hidden(),
        )
        .unwrap();
    assert_eq!(report.failed, 0);

    // Pick the multi-block file and modify its first block file.
    let (relative, info) = expected["files"]
        .as_object()
        .unwrap()
        .iter()
        .find(|(_, info)| info["num_blocks"].as_u64().unwrap_or(0) >= 2)
        .map(|(relative, info)| (relative.clone(), info.clone()))
        .expect("a multi-block fixture file");
    let pak_rel = pak_relative(&expected, &relative).to_string();
    let file_name = Path::new(&pak_rel)
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap();
    let stem = Path::new(&file_name)
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap();
    let extension = Path::new(&file_name)
        .extension()
        .map(|e| format!(".{}", e.to_string_lossy()))
        .unwrap_or_default();
    let block0 = unpacked
        .join(relative.replace('/', std::path::MAIN_SEPARATOR_STR))
        .parent()
        .unwrap()
        .join(format!("{stem}_block_0{extension}"));
    assert!(block0.is_file(), "block file missing: {}", block0.display());
    modify_file(&block0, 4);

    let edited_root = unpacked.join("edited");
    std::fs::create_dir_all(edited_root.join(Path::new(&pak_rel).parent().unwrap())).unwrap();
    let edited_block0 = edited_root
        .join(Path::new(&pak_rel).parent().unwrap())
        .join(format!("{stem}_block_0{extension}"));
    std::fs::copy(&block0, &edited_block0).unwrap();

    let output = temp.path().join("repacked").join("basic.pak");
    let report = repack(
        &pak,
        &RepackOptions {
            input_folder: edited_root,
            output_pak: output.clone(),
            extensions: vec!["bin".to_string()],
            verify: true,
            ..Default::default()
        },
        &Progress::hidden(),
    )
    .unwrap();
    assert_eq!(
        report.failed, 0,
        "block repack failures: {:?}",
        report.failures
    );
    assert_eq!(report.succeeded, 1);
    assert_eq!(report.verification.unwrap().failed, 0);

    // The reconstructed file must now start with the modified first block.
    let repacked = PakFile::open(&output).unwrap();
    let (path, entry) = repacked.find_entry_path(&pak_rel).unwrap();
    let data = repacked.read_entry(entry, &stem_of(&path)).unwrap();
    let modified_block = std::fs::read(&edited_block0).unwrap();
    assert_eq!(&data[..modified_block.len()], &modified_block[..]);
    assert_eq!(data.len() as u64, info["size"].as_u64().unwrap());
}

#[test]
fn wrong_stem_hash_is_a_warning() {
    // Renaming a fixture invalidates the stem CRC32; lenient mode must still open it.
    let temp = tempfile::tempdir().unwrap();
    let source = fixtures_dir().join("basic.pak");
    let renamed = temp.path().join("renamed.pak");
    std::fs::copy(&source, &renamed).unwrap();
    let pak = PakFile::open(&renamed).expect("lenient open should succeed");
    assert!(pak
        .warnings()
        .iter()
        .any(|warning| warning.contains("stem hash mismatch")));
}

/// Build a minimal, structurally valid footer for an arbitrary PAK version.
fn fake_pak(version: u32) -> Vec<u8> {
    use yargi_core::crypto::zuc_keystream;
    let keystream = zuc_keystream();
    let mut buffer = vec![0u8; 1024];
    let base = buffer.len() - 45;
    // index_encrypted = 0
    buffer[base] = (keystream[3] & 0xFF) as u8;
    let magic = 0x4C51_5443u32 ^ keystream[2];
    buffer[base + 1..base + 5].copy_from_slice(&magic.to_le_bytes());
    buffer[base + 5..base + 9].copy_from_slice(&version.to_le_bytes());
    // index_hash = zeros -> stored value is the mask itself
    let hash_mask = [
        keystream[4],
        keystream[5],
        keystream[6],
        keystream[7],
        keystream[8],
    ];
    for (chunk, word) in buffer[base + 9..base + 29]
        .as_chunks_mut::<4>()
        .0
        .iter_mut()
        .zip(hash_mask.iter())
    {
        chunk.copy_from_slice(&word.to_le_bytes());
    }
    let size_mask = ((keystream[10] as u64) << 32) | keystream[11] as u64;
    let offset_mask = ((keystream[0] as u64) << 32) | keystream[1] as u64;
    buffer[base + 29..base + 37].copy_from_slice(&size_mask.to_le_bytes());
    buffer[base + 37..base + 45].copy_from_slice(&offset_mask.to_le_bytes());
    buffer
}

#[test]
fn unknown_pak_version_requires_opt_in() {
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("future.pak");
    std::fs::write(&path, fake_pak(15)).unwrap();

    let error = PakFile::open(&path).expect_err("v15 must be rejected by default");
    assert!(
        matches!(
            error,
            yargi_core::Error::UnsupportedVersion { version: 15, .. }
        ),
        "unexpected error: {error}"
    );

    // Opting in proceeds past the version gate (and then fails on the invalid
    // empty index, which is fine for this test).
    let error = PakFile::open_with(
        &path,
        OpenOptions {
            allow_unknown_version: true,
            ..Default::default()
        },
    )
    .expect_err("empty index cannot be parsed");
    assert!(!matches!(
        error,
        yargi_core::Error::UnsupportedVersion { .. }
    ));
}

#[test]
fn repack_unaligned_encrypted_slot_from_v14_fixture() {
    let pak_path = fixtures_dir().join("v14.pak");
    if !pak_path.is_file() {
        // The v14 fixture is generated by tools/pakgen on demand.
        return;
    }
    let expected = expected_for(&pak_path);
    let (temp, unpacked, pak) = unpack_for_repack(&pak_path);

    // Pick an encrypted, compressed file whose slot is not 16-byte aligned.
    let mut chosen: Option<(String, String, bool)> = None;
    for (relative, info) in expected["files"].as_object().unwrap() {
        if info["unsupported"].as_bool().unwrap_or(false)
            || !info["encrypted"].as_bool().unwrap_or(false)
            || info["compression_method"].as_u64().unwrap_or(0) == 0
        {
            continue;
        }
        let pak_rel = pak_relative(&expected, relative).to_string();
        let Some((_, entry)) = pak.find_entry_path(&pak_rel) else {
            continue;
        };
        let unaligned = entry
            .compressed_blocks
            .iter()
            .any(|block| block.len() % 16 != 0);
        let extension = Path::new(&pak_rel)
            .extension()
            .map(|ext| ext.to_string_lossy().to_lowercase())
            .unwrap_or_default();
        chosen = Some((relative.clone(), extension, unaligned));
        if unaligned {
            break;
        }
    }
    let (relative, extension, unaligned) = chosen.expect("an encrypted compressed fixture file");
    assert!(
        unaligned,
        "v14 fixture should contain an unaligned encrypted slot"
    );

    let extracted = unpacked.join(relative.replace('/', std::path::MAIN_SEPARATOR_STR));
    let mut modified = std::fs::read(&extracted).unwrap();
    assert!(!modified.is_empty());
    let step = (modified.len() / 8).max(1);
    for offset in (0..modified.len()).step_by(step).take(2) {
        modified[offset] ^= 0x01;
    }
    let pak_rel = pak_relative(&expected, &relative).to_string();
    let edited_root = unpacked.join("edited");
    let edited_path = edited_root.join(pak_rel.replace('/', std::path::MAIN_SEPARATOR_STR));
    std::fs::create_dir_all(edited_path.parent().unwrap()).unwrap();
    std::fs::write(&edited_path, &modified).unwrap();

    let output = temp.path().join("repacked_v14.pak");
    let report = repack(
        &pak,
        &RepackOptions {
            input_folder: edited_root,
            output_pak: output.clone(),
            extensions: vec![extension],
            verify: true,
            ..Default::default()
        },
        &Progress::hidden(),
    )
    .expect("repack of an unaligned encrypted slot");
    assert_eq!(report.failed, 0, "failures: {:?}", report.failures);
    assert_eq!(report.succeeded, 1);
    let verification = report.verification.expect("verification should run");
    assert_eq!(verification.failed, 0, "{:?}", verification.failures);

    let repacked = PakFile::open(&output).unwrap();
    let (path, entry) = repacked.find_entry_path(&pak_rel).unwrap();
    let data = repacked.read_entry(entry, &stem_of(&path)).unwrap();
    assert_eq!(&data[..modified.len()], &modified[..]);
}
