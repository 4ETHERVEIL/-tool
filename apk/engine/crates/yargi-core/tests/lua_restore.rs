//! Byte-exact validation of the Lua restore transform against captured
//! reference pairs (original chunk + the bytes the reference front-end fed to
//! unluac). `manifest.json` pins sizes and SHA-256 digests.

use std::path::PathBuf;

use serde::Deserialize;
use sha2::{Digest, Sha256};

#[derive(Debug, Deserialize)]
struct Case {
    case: String,
    original: String,
    expected: String,
    original_size: usize,
    expected_size: usize,
    original_sha256: String,
    expected_sha256: String,
}

fn fixtures() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/lua")
}

fn manifest() -> Vec<Case> {
    let path = fixtures().join("manifest.json");
    let text = std::fs::read_to_string(&path).unwrap_or_else(|error| {
        panic!("cannot read {}: {error}", path.display());
    });
    serde_json::from_str(&text).expect("fixture manifest is valid JSON")
}

#[test]
fn reference_pairs_restore_byte_identically() {
    let cases = manifest();
    assert!(
        cases.len() >= 10,
        "expected at least 10 reference pairs, found {}",
        cases.len()
    );
    let root = fixtures();
    for case in &cases {
        let original = std::fs::read(root.join(&case.original))
            .unwrap_or_else(|error| panic!("{}: {error}", case.original));
        let expected = std::fs::read(root.join(&case.expected))
            .unwrap_or_else(|error| panic!("{}: {error}", case.expected));

        assert_eq!(original.len(), case.original_size, "{}", case.case);
        assert_eq!(expected.len(), case.expected_size, "{}", case.case);
        assert_eq!(
            hex::encode(Sha256::digest(&original)),
            case.original_sha256,
            "{} input fixture changed",
            case.case
        );
        assert_eq!(
            hex::encode(Sha256::digest(&expected)),
            case.expected_sha256,
            "{} expected fixture changed",
            case.case
        );

        let actual = yargi_core::lua::restore(&original)
            .unwrap_or_else(|error| panic!("{}: restore failed: {error:#}", case.case));
        if actual != expected {
            let offset = actual
                .iter()
                .zip(expected.iter())
                .position(|(a, b)| a != b)
                .unwrap_or_else(|| actual.len().min(expected.len()));
            panic!(
                "{}: restored bytes differ at offset {offset} (len {} vs {})",
                case.case,
                actual.len(),
                expected.len()
            );
        }
    }
}

#[test]
fn trailing_garbage_is_rejected() {
    let case = &manifest()[0];
    let mut original = std::fs::read(fixtures().join(&case.original)).expect("fixture");
    original.push(0);
    let error = yargi_core::lua::restore(&original).expect_err("trailing byte must fail");
    let message = format!("{error}");
    assert!(message.contains("trailing"), "{message}");
}

#[test]
fn truncated_input_is_rejected() {
    let case = &manifest()[0];
    let original = std::fs::read(fixtures().join(&case.original)).expect("fixture");
    for cut in [0usize, 5, 20, 40, original.len() / 2] {
        let error =
            yargi_core::lua::restore(&original[..cut]).expect_err("truncated input must fail");
        let message = format!("{error}");
        assert!(
            message.contains("unexpected end") || message.contains("bad Lua"),
            "{message}"
        );
    }
}
