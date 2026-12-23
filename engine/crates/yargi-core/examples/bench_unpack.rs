//! Synthetic many-file PAK benchmark: builds a valid v11 PAK with `N` small
//! CM_NONE files in memory, then times `PakFile::unpack` to measure real
//! extraction throughput (files/sec) on this machine.
//!
//! Run: `cargo run --release -p yargi-core --example bench_unpack -- 30000`

use std::time::Instant;

use yargi_core::constants::CM_NONE;
use yargi_core::crypto::{rsa::sha1, zuc_keystream};
use yargi_core::format::ByteWriter;
use yargi_core::pak::{OpenOptions, PakFile, Progress, UnpackOptions};

/// Build a minimal valid v11 PAK holding `n` small uncompressed, unencrypted
/// files under mount `Game/Bench/`. Mirrors the on-disk layout the reader parses.
fn build_pak(n: usize) -> Vec<u8> {
    let ks = zuc_keystream();
    let mut data = Vec::new();
    let mut offsets = Vec::with_capacity(n);
    let mut sizes = Vec::with_capacity(n);
    for i in 0..n {
        let payload = format!("-- bench file {i}\nlocal value = {i}\nreturn value + {i}\n");
        let bytes = payload.as_bytes();
        offsets.push(data.len() as u64);
        sizes.push(bytes.len() as u64);
        data.extend_from_slice(bytes);
    }

    // Index: mount point, entry table, directory table.
    let mut index = ByteWriter::new();
    index.string("Game/Bench/");
    index.u32(n as u32);
    for i in 0..n {
        index.bytes(&[0u8; 20]); // content_hash
        index.u64(offsets[i]); // offset
        index.u64(sizes[i]); // uncompressed_size
        index.u32(CM_NONE); // compression_method
        index.u64(sizes[i]); // stored size
        index.u8(0); // unk1 (v>=5)
        index.bytes(&[0u8; 20]); // unk2 (v>=5)
        index.u32(0); // compression_block_size (v>=4)
        index.u8(0); // encrypted = false (v>=4)
    }
    index.u64(1); // one directory
    index.string(""); // directory path (relative to mount)
    index.u64(n as u64); // files in directory
    for i in 0..n {
        index.string(&format!("f{i}.lua"));
        index.i32(!(i as i32)); // negated entry index
    }
    let index_bytes = index.into_vec();
    let index_hash = sha1(&index_bytes);
    let index_offset = data.len() as u64;
    let index_size = index_bytes.len() as u64;

    // v11 footer extension (808 bytes) + base footer (45 bytes).
    let mut footer = Vec::new();
    // unk1[32] XOR-masked with keystream[7..15] (plain zero -> mask words).
    for word in &ks[7..15] {
        footer.extend_from_slice(&word.to_le_bytes());
    }
    footer.extend_from_slice(&[0u8; 256 * 3]); // packed key/iv/hash (opaque)
    footer.extend_from_slice(&ks[8].to_le_bytes()); // stem_hash (plain 0 ^ ks[8])
    footer.extend_from_slice(&ks[9].to_le_bytes()); // unk2 (plain 0 ^ ks[9])

    // Base footer (45 bytes), masked exactly like PakInfo::parse.
    let mut base = ByteWriter::new();
    base.u8((ks[3] & 0xFF) as u8); // index_encrypted = false
    base.u32(ks[2]); // magic = 0 ^ ks[2]
    base.u32(11); // version
    let mut masked_hash = index_hash;
    for (j, word) in ks[4..9].iter().enumerate() {
        let mask = word.to_le_bytes();
        for k in 0..4 {
            masked_hash[j * 4 + k] ^= mask[k];
        }
    }
    base.bytes(&masked_hash);
    let size_mask = ((ks[10] as u64) << 32) | ks[11] as u64;
    let offset_mask = ((ks[0] as u64) << 32) | ks[1] as u64;
    base.u64(index_size ^ size_mask);
    base.u64(index_offset ^ offset_mask);
    footer.extend_from_slice(base.as_slice());

    let mut pak = data;
    pak.extend_from_slice(&index_bytes);
    pak.extend_from_slice(&footer);
    pak
}

fn main() {
    let n: usize = std::env::args()
        .nth(1)
        .and_then(|s| s.parse().ok())
        .unwrap_or(20000);

    let base = std::env::args()
        .nth(2)
        .map(std::path::PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    let dir = base.join(format!("yargi-bench-{}", std::process::id()));
    println!("output base: {}", dir.display());
    std::fs::create_dir_all(&dir).unwrap();
    let pak_path = dir.join("bench.pak");

    let build_start = Instant::now();
    let pak_bytes = build_pak(n);
    std::fs::write(&pak_path, &pak_bytes).unwrap();
    println!(
        "built synthetic v11 PAK: {n} files, {:.1} MiB ({} ms)",
        pak_bytes.len() as f64 / (1024.0 * 1024.0),
        build_start.elapsed().as_millis()
    );

    let pak = PakFile::open_with(
        &pak_path,
        OpenOptions {
            skip_stem_hash_check: true,
            ..Default::default()
        },
    )
    .expect("open synthetic pak");
    println!("opened: {} indexed files", pak.file_count());

    for jobs in [12usize, 24] {
        let out = dir.join(format!("out-{jobs}"));
        let options = UnpackOptions {
            jobs,
            manifest: false,
            create_edited_dir: false,
            ..Default::default()
        };
        let start = Instant::now();
        let report = pak
            .unpack(&out, &options, &Progress::hidden())
            .expect("unpack");
        let elapsed = start.elapsed();
        let rate = report.written as f64 / elapsed.as_secs_f64().max(1e-9);
        println!(
            "unpack jobs={jobs}: written={} failed={} in {:.2}s -> {rate:.0} files/s",
            report.written,
            report.failed,
            elapsed.as_secs_f64()
        );
        let _ = std::fs::remove_dir_all(&out);
    }

    let _ = std::fs::remove_dir_all(&dir);
}
