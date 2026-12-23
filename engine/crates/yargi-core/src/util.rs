//! Small byte/hex/path helpers shared by the whole crate.

use std::borrow::Cow;
use std::path::{Component, Path, PathBuf};

/// Round `x` up to the next multiple of `n`.
/// `n == 0` yields `x` (defensive: never panics, never divides by zero).
pub fn align_up(x: u64, n: u64) -> u64 {
    if n == 0 || x.is_multiple_of(n) {
        x
    } else {
        x + (n - x % n)
    }
}

/// Pad `data` with zero bytes up to the next multiple of `n`.
/// Returns the input unchanged when it is already aligned (Python's `pad_to_n`
/// behaves the same way, including for empty input).
pub fn pad_to_n(data: &[u8], n: usize) -> Cow<'_, [u8]> {
    if n == 0 {
        return Cow::Borrowed(data);
    }
    let rem = data.len() % n;
    if rem == 0 {
        Cow::Borrowed(data)
    } else {
        let mut out = Vec::with_capacity(data.len() + n - rem);
        out.extend_from_slice(data);
        out.resize(out.len() + (n - rem), 0);
        Cow::Owned(out)
    }
}

/// Pad `data` in place up to the next multiple of `n`.
pub fn pad_to_n_in_place(data: &mut Vec<u8>, n: usize) {
    if n == 0 {
        return;
    }
    let rem = data.len() % n;
    if rem != 0 {
        data.resize(data.len() + (n - rem), 0);
    }
}

/// Encode bytes as lowercase hex.
pub fn hex_encode(bytes: &[u8]) -> String {
    const DIGITS: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for &b in bytes {
        out.push(DIGITS[(b >> 4) as usize] as char);
        out.push(DIGITS[(b & 0x0F) as usize] as char);
    }
    out
}

/// Error returned by [`hex_decode`] / [`hex_bytes`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FromHexError;

impl std::fmt::Display for FromHexError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("invalid hex string")
    }
}

impl std::error::Error for FromHexError {}

const fn hex_val(byte: u8) -> u8 {
    match byte {
        b'0'..=b'9' => byte - b'0',
        b'a'..=b'f' => byte - b'a' + 10,
        b'A'..=b'F' => byte - b'A' + 10,
        _ => 0xFF,
    }
}

/// Decode a hex string at compile time; panics in const context on bad input.
pub const fn hex_bytes<const N: usize>(input: &str) -> [u8; N] {
    let bytes = input.as_bytes();
    assert!(bytes.len() == N * 2, "hex literal has the wrong length");
    let mut out = [0u8; N];
    let mut i = 0;
    while i < N {
        let hi = hex_val(bytes[i * 2]);
        let lo = hex_val(bytes[i * 2 + 1]);
        assert!(hi != 0xFF && lo != 0xFF, "invalid hex literal");
        out[i] = (hi << 4) | lo;
        i += 1;
    }
    out
}

/// Decode a runtime hex string (whitespace is ignored).
pub fn hex_decode(input: &str) -> Result<Vec<u8>, FromHexError> {
    let cleaned: String = input.chars().filter(|c| !c.is_whitespace()).collect();
    if !cleaned.len().is_multiple_of(2) {
        return Err(FromHexError);
    }
    let mut out = Vec::with_capacity(cleaned.len() / 2);
    let bytes = cleaned.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        let hi = hex_val(bytes[i]);
        let lo = hex_val(bytes[i + 1]);
        if hi == 0xFF || lo == 0xFF {
            return Err(FromHexError);
        }
        out.push((hi << 4) | lo);
        i += 2;
    }
    Ok(out)
}

/// Strip directory components that could escape the extraction root.
/// The reference implementation drops every `..` component of the mount point;
/// we do the same and additionally drop `.`/root/prefix components so untrusted
/// PAK indexes cannot address files outside the output directory.
pub fn sanitize_relative(path: &str) -> PathBuf {
    let mut out = PathBuf::new();
    for raw in path.split(['/', '\\']) {
        let part = raw.trim();
        if part.is_empty() || part == "." || part == ".." {
            continue;
        }
        // Drop Windows drive prefixes ("C:") and anything that is not a plain name.
        let candidate = Path::new(part);
        match candidate.components().next() {
            Some(Component::Normal(_)) if candidate.components().count() == 1 => {
                out.push(part);
            }
            _ => continue,
        }
    }
    out
}

/// Sanitize a single file name component (no separators, no traversal).
pub fn sanitize_file_name(name: &str) -> Option<PathBuf> {
    let trimmed = name.trim();
    if trimmed.is_empty() || trimmed == "." || trimmed == ".." {
        return None;
    }
    let candidate = Path::new(trimmed);
    let mut components = candidate.components();
    match (components.next(), components.next()) {
        (Some(Component::Normal(_)), None) => Some(PathBuf::from(trimmed)),
        _ => None,
    }
}

/// The stem of the *last* path component, matching Python's `PurePath.stem`.
/// ```text
/// "dir/item.uasset"   -> "item"
/// "dir/archive"       -> "archive"
/// "dir/.gitignore"    -> ".gitignore"
/// "dir/a.b.c"         -> "a.b"
/// ```
pub fn stem_of(path: &Path) -> String {
    match path.file_stem() {
        Some(stem) => stem.to_string_lossy().into_owned(),
        None => path.to_string_lossy().into_owned(),
    }
}

/// Paths longer than this many UTF-16 code units need the verbatim (`\\?\`)
/// prefix on Windows. Shorter paths are left in their normal form: verbatim
/// paths disable Win32 normalization and add per-call overhead, which matters
/// when extracting hundreds of thousands of small files.
#[cfg(windows)]
const LONG_PATH_THRESHOLD: usize = 240;

/// On Windows, prefix a path with `\\?\` only when it is long enough to need it
/// (beyond `MAX_PATH` headroom). Short paths are returned unchanged so the common
/// case avoids verbatim-path overhead.
#[cfg(windows)]
pub fn long_path(path: &Path) -> PathBuf {
    use std::ffi::OsString;
    use std::os::windows::ffi::{OsStrExt, OsStringExt};

    if path.as_os_str().is_empty() {
        return path.to_path_buf();
    }
    let wide: Vec<u16> = path.as_os_str().encode_wide().collect();
    const PREFIX: &[u16] = &[b'\\' as u16, b'\\' as u16, b'?' as u16, b'\\' as u16];
    if wide.starts_with(PREFIX) {
        return path.to_path_buf();
    }
    // Relative paths cannot be prefixed; leave them to the OS.
    if !path.is_absolute() {
        return path.to_path_buf();
    }
    // Only long paths need the verbatim prefix; keep short paths normal.
    if wide.len() <= LONG_PATH_THRESHOLD {
        return path.to_path_buf();
    }
    let mut out: Vec<u16> = PREFIX.to_vec();
    if wide.starts_with(&[b'\\' as u16, b'\\' as u16]) {
        // UNC: \\server\share -> \\?\UNC\server\share
        out.truncate(4);
        out.extend_from_slice(&[b'U' as u16, b'N' as u16, b'C' as u16, b'\\' as u16]);
        out.extend_from_slice(&wide[2..]);
    } else {
        out.extend_from_slice(&wide);
    }
    PathBuf::from(OsString::from_wide(&out))
}

/// On non-Windows platforms long path handling is not needed.
#[cfg(not(windows))]
pub fn long_path(path: &Path) -> PathBuf {
    path.to_path_buf()
}

/// Create a directory and all its parents, using long-path support on Windows.
pub fn create_dir_all(path: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(long_path(path))
}

/// Write a file, creating parents first and using long-path support on Windows.
pub fn write_file(path: &Path, data: &[u8]) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            create_dir_all(parent)?;
        }
    }
    std::fs::write(long_path(path), data)
}

/// Write a file whose parent directory already exists (no `create_dir_all`).
/// The parallel extractor pre-creates every output directory once, so calling
/// the mkdir-checking [`write_file`] per file would repeat thousands of needless
/// directory syscalls; this variant skips them.
pub fn write_file_no_mkdir(path: &Path, data: &[u8]) -> std::io::Result<()> {
    std::fs::write(long_path(path), data)
}

/// Human readable byte size (e.g. `12.3 MiB`).
pub fn human_bytes(bytes: u64) -> String {
    const UNITS: [&str; 5] = ["B", "KiB", "MiB", "GiB", "TiB"];
    let mut value = bytes as f64;
    let mut unit = 0;
    while value >= 1024.0 && unit + 1 < UNITS.len() {
        value /= 1024.0;
        unit += 1;
    }
    if unit == 0 {
        format!("{bytes} B")
    } else {
        format!("{value:.2} {}", UNITS[unit])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn align_and_pad() {
        assert_eq!(align_up(0, 16), 0);
        assert_eq!(align_up(1, 16), 16);
        assert_eq!(align_up(16, 16), 16);
        assert_eq!(align_up(17, 16), 32);
        assert_eq!(align_up(7, 0), 7);
        assert_eq!(&*pad_to_n(b"", 16), b"");
        assert_eq!(&*pad_to_n(b"abcd", 4), b"abcd");
        assert_eq!(&*pad_to_n(b"abcde", 4), b"abcde\0\0\0");
        let mut v = b"ab".to_vec();
        pad_to_n_in_place(&mut v, 4);
        assert_eq!(v, b"ab\0\0");
    }

    #[test]
    fn hex_roundtrip() {
        let data = [0x00u8, 0x01, 0xAB, 0xFF];
        assert_eq!(hex_encode(&data), "0001abff");
        assert_eq!(hex_decode("0001ABFF").unwrap(), data);
        assert_eq!(hex_decode(" 00 01 ab ff ").unwrap(), data);
        assert!(hex_decode("abc").is_err());
        assert!(hex_decode("zz").is_err());
        const CONST_BYTES: [u8; 3] = hex_bytes::<3>("a1b2c3");
        assert_eq!(CONST_BYTES, [0xA1, 0xB2, 0xC3]);
    }

    #[test]
    fn sanitize_paths() {
        assert_eq!(
            sanitize_relative("../../../etc/passwd"),
            PathBuf::from("etc/passwd")
        );
        assert_eq!(
            sanitize_relative("Game/Content/../"),
            PathBuf::from("Game/Content")
        );
        assert_eq!(sanitize_relative(""), PathBuf::new());
        assert_eq!(
            sanitize_relative("C:/Windows/System32"),
            PathBuf::from("Windows/System32")
        );
        assert_eq!(sanitize_file_name(".."), None);
        assert_eq!(sanitize_file_name("a/b"), None);
        assert_eq!(
            sanitize_file_name("file.lua"),
            Some(PathBuf::from("file.lua"))
        );
    }

    #[test]
    fn stems() {
        assert_eq!(stem_of(Path::new("dir/Item.uasset")), "Item");
        assert_eq!(stem_of(Path::new("dir/noext")), "noext");
        assert_eq!(stem_of(Path::new("dir/a.b.c")), "a.b");
        assert_eq!(stem_of(Path::new("dir/.gitignore")), ".gitignore");
    }

    #[test]
    fn human_sizes() {
        assert_eq!(human_bytes(0), "0 B");
        assert_eq!(human_bytes(1023), "1023 B");
        assert_eq!(human_bytes(1024), "1.00 KiB");
        assert_eq!(human_bytes(1536), "1.50 KiB");
    }
}
