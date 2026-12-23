//! Diagnostic helper: compare zlib/zstd recompression sizes against a fixture slot.
//! Run with: `cargo run -p yargi-core --example sizes -- <pak> <pak-relative-path>`

use yargi_core::compress::compress_block;
use yargi_core::constants::{CM_ZLIB, CM_ZSTD};
use yargi_core::pak::PakFile;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args().skip(1);
    let pak_path = args.next().expect("usage: sizes <pak> <relative path>");
    let relative = args.next().expect("usage: sizes <pak> <relative path>");
    let pak = PakFile::open(&pak_path)?;
    let (path, entry) = pak.find_entry_path(&relative).ok_or("entry not found")?;
    let data = pak.read_entry(entry, &path)?;
    std::fs::write("target/recomp_sample.bin", &data)?;
    println!("entry          {path}");
    println!("plain size     {}", data.len());
    println!("slot size      {}", entry.total_slot_size());
    println!("method         {}", entry.compression_name());
    if entry.compression_method == CM_ZLIB {
        for level in (1..=9).rev() {
            let size = compress_block(&data, CM_ZLIB, level, None)?.len();
            println!("zlib level {level:>2}  {size}");
        }
    }
    if entry.compression_method == CM_ZSTD {
        for level in [22, 19, 15, 12, 9, 6, 3, 1] {
            let size = compress_block(&data, CM_ZSTD, level, None)?.len();
            println!("zstd level {level:>2}  {size}");
        }
    }
    Ok(())
}
