//! Convert standard Lua 5.3 bytecode into the PUBG Mobile Lua chunk layout.
//!
//! This is the inverse of `yargi_core::lua::restore`:
//! * string payloads (source names, string constants, local/upvalue names) are
//!   XOR-masked with the 32-byte position-based key,
//! * instruction opcodes in the low 6 bits are rotated (+17 mod 30 for the
//!   first 30 opcodes, identity above),
//! * absolute debug line numbers are re-encoded into Lua 5.4-style signed
//!   deltas plus an `abslineinfo` table.
//!
//! The container layout is byte-for-byte the inverse of the restore pass that
//! is validated against real game chunks (see `yargi_core::lua::restore`).
//! `restore(obfuscate(chunk))` is checked by unit tests, and decompiling the
//! obfuscated output reproduces the original source.

use yargi_core::lua::STRING_KEY;

const MAX_CODE: u32 = 4_000_000;
const MAX_ITEMS: u32 = 1_000_000;
const MAX_DEPTH: usize = 200;

fn encrypt(content: &[u8]) -> Vec<u8> {
    content
        .iter()
        .enumerate()
        .map(|(index, byte)| byte ^ STRING_KEY[index % STRING_KEY.len()])
        .collect()
}

/// Inverse of `yargi_core::lua::opcode_to_restored`: restored -> original.
#[inline]
pub fn opcode_to_original(byte: u8) -> u8 {
    let low = byte & 0x3F;
    let mapped = if low < 30 { (low + 17) % 30 } else { low };
    (byte & 0xC0) | mapped
}

struct Reader<'a> {
    data: &'a [u8],
    position: usize,
    /// Width of `size_t` in the compiler-produced chunk header (4 or 8).
    /// The stock Lua 5.3 dumper uses it for the `0xFF` long-string escape.
    size_t_width: usize,
}

impl<'a> Reader<'a> {
    fn new(data: &'a [u8], size_t_width: usize) -> Self {
        Self {
            data,
            position: 0,
            size_t_width,
        }
    }

    fn remaining(&self) -> usize {
        self.data.len().saturating_sub(self.position)
    }

    fn take(&mut self, count: usize) -> Result<&'a [u8], String> {
        let end = self
            .position
            .checked_add(count)
            .ok_or_else(|| "offset overflow while reading Lua chunk".to_string())?;
        if end > self.data.len() {
            return Err(format!(
                "unexpected end of Lua chunk: needed {count} byte(s) at offset {}, {} available",
                self.position,
                self.remaining()
            ));
        }
        let slice = &self.data[self.position..end];
        self.position = end;
        Ok(slice)
    }

    fn u8(&mut self) -> Result<u8, String> {
        Ok(self.take(1)?[0])
    }

    fn u32(&mut self) -> Result<u32, String> {
        let bytes = self.take(4)?;
        Ok(u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
    }

    fn u64(&mut self) -> Result<u64, String> {
        let bytes = self.take(8)?;
        Ok(u64::from_le_bytes([
            bytes[0], bytes[1], bytes[2], bytes[3], bytes[4], bytes[5], bytes[6], bytes[7],
        ]))
    }

    fn i32(&mut self) -> Result<i32, String> {
        Ok(self.u32()? as i32)
    }

    fn count(&mut self, what: &str, max: u32) -> Result<u32, String> {
        let value = self.u32()?;
        if value > max {
            return Err(format!(
                "implausible {what} count {value} at offset {}",
                self.position - 4
            ));
        }
        Ok(value)
    }

    fn string(&mut self) -> Result<&'a [u8], String> {
        let first = self.u8()?;
        let size: u64 = if first == 0xFF {
            match self.size_t_width {
                8 => self.u64()?,
                4 => u64::from(self.u32()?),
                other => return Err(format!("unsupported size_t width {other}")),
            }
        } else {
            u64::from(first)
        };
        if size == 0 {
            return Ok(&[]);
        }
        let length = usize::try_from(size - 1)
            .map_err(|_| "Lua string length does not fit in memory".to_string())?;
        self.take(length)
    }
}

fn write_string(out: &mut Vec<u8>, content: &[u8], empty_as_zero: bool) -> Result<(), String> {
    if content.is_empty() && empty_as_zero {
        out.push(0);
        return Ok(());
    }
    let size = content
        .len()
        .checked_add(1)
        .ok_or_else(|| "Lua string is too large".to_string())?;
    let size = u32::try_from(size).map_err(|_| "Lua string exceeds 4 GiB".to_string())?;
    if size < 0xFF {
        out.push(size as u8);
    } else {
        out.push(0xFF);
        out.extend_from_slice(&size.to_le_bytes());
    }
    out.extend_from_slice(&encrypt(content));
    Ok(())
}

/// Convert a standard little-endian Lua 5.3 binary chunk into PUBG format.
pub fn obfuscate(standard: &[u8]) -> Result<Vec<u8>, String> {
    if standard.len() < 34 {
        return Err("Lua chunk is shorter than the 34-byte header".to_string());
    }
    let header = &standard[..34];
    if &header[..4] != b"\x1bLua" {
        return Err("not a Lua binary chunk (bad signature)".to_string());
    }
    if header[4] != 0x53 || header[5] != 0x00 {
        return Err(format!(
            "unsupported Lua chunk version/format {:#04x}/{:#04x} (expected Lua 5.3)",
            header[4], header[5]
        ));
    }
    if &header[6..12] != b"\x19\x93\r\n\x1a\n" {
        return Err("unexpected Lua header marker bytes".to_string());
    }
    // The bundled Lua 5.3.6 compiler runs on 64-bit Android, so its header
    // advertises `sizeof(size_t) == 8` and uses an 8-byte escape for long
    // strings. Real PUBG chunks use the 32-bit size_t layout (4), and both the
    // restore pass and yargi's parser expect the normalised byte 13 == 4, so
    // we accept either width here and emit the 4-byte layout below.
    let int_size = header[12];
    let size_t_size = header[13];
    let instruction_size = header[14];
    let integer_size = header[15];
    let float_size = header[16];
    if int_size != 4
        || (size_t_size != 4 && size_t_size != 8)
        || instruction_size != 4
        || integer_size != 8
        || float_size != 8
    {
        return Err(
            "unsupported Lua data model (expected 32-bit int/Instruction, 64-bit integer/number, and 4- or 8-byte size_t)"
                .to_string(),
        );
    }
    let check_integer = u64::from_le_bytes(
        header[17..25]
            .try_into()
            .map_err(|_| "truncated Lua integer header".to_string())?,
    );
    let check_float = f64::from_le_bytes(
        header[25..33]
            .try_into()
            .map_err(|_| "truncated Lua number header".to_string())?,
    );
    if check_integer != 0x5678 || check_float != 370.5 {
        return Err("unsupported Lua endianness or numeric format".to_string());
    }

    let mut out = Vec::with_capacity(standard.len() + standard.len() / 3 + 64);
    out.extend_from_slice(header);
    out[13] = 4; // normalise size_t to the 32-bit layout used by PUBG chunks
    let mut reader = Reader::new(standard, usize::from(size_t_size));
    reader.position = 34;
    write_function(&mut reader, &mut out, 0)?;
    if reader.remaining() != 0 {
        return Err(format!(
            "{} trailing byte(s) after the main Lua function",
            reader.remaining()
        ));
    }
    Ok(out)
}

fn write_function(reader: &mut Reader<'_>, out: &mut Vec<u8>, depth: usize) -> Result<(), String> {
    if depth > MAX_DEPTH {
        return Err("Lua function nesting is too deep".to_string());
    }

    // Source name (empty for nested prototypes in standard chunks).
    let source = reader.string()?.to_vec();
    write_string(out, &source, true)?;

    let line_defined = reader.i32()?;
    let last_line_defined = reader.i32()?;
    let header_tail = reader.take(3)?;
    out.extend_from_slice(&line_defined.to_le_bytes());
    out.extend_from_slice(&last_line_defined.to_le_bytes());
    out.extend_from_slice(header_tail);

    let code_count = reader.count("code", MAX_CODE)?;
    out.extend_from_slice(&code_count.to_le_bytes());
    for _ in 0..code_count {
        let word = reader.u32()?;
        let transformed = (word & 0xFFFF_FF00) | u32::from(opcode_to_original(word as u8));
        out.extend_from_slice(&transformed.to_le_bytes());
    }

    let constant_count = reader.count("constant", MAX_ITEMS)?;
    out.extend_from_slice(&constant_count.to_le_bytes());
    for index in 0..constant_count {
        let tag = reader.u8()?;
        out.push(tag);
        match tag {
            0 => {}
            1 => {
                let value = reader.u8()?;
                out.push(value);
            }
            3 => out.extend_from_slice(reader.take(8)?),
            4 | 20 => {
                let content = reader.string()?.to_vec();
                // Empty string constants use size 1 (`0x01`) in the original
                // layout, never the source-string `0x00` shorthand.
                write_string(out, &content, false)?;
            }
            19 => out.extend_from_slice(reader.take(8)?),
            other => {
                return Err(format!(
                    "unknown Lua constant tag {other} at constant {index}"
                ))
            }
        }
    }

    let upvalue_count = reader.count("upvalue", MAX_ITEMS)?;
    out.extend_from_slice(&upvalue_count.to_le_bytes());
    out.extend_from_slice(reader.take(upvalue_count as usize * 2)?);

    let proto_count = reader.count("prototype", MAX_ITEMS)?;
    out.extend_from_slice(&proto_count.to_le_bytes());
    for _ in 0..proto_count {
        write_function(reader, out, depth + 1)?;
    }

    // Debug section: absolute lines -> compact deltas + abslineinfo.
    let line_count = reader.count("lineinfo", MAX_CODE)?;
    if line_count != 0 && line_count != code_count {
        return Err(format!(
            "Lua debug line info has {line_count} entries for {code_count} instructions"
        ));
    }
    let mut lines = Vec::with_capacity(line_count as usize);
    for _ in 0..line_count {
        lines.push(reader.i32()?);
    }

    let mut deltas: Vec<i8> = Vec::with_capacity(lines.len());
    let mut absolute: Vec<(u32, i32)> = Vec::new();
    let mut current = i64::from(line_defined);
    for (pc, line) in lines.iter().enumerate() {
        let diff = i64::from(*line) - current;
        if (-127..=127).contains(&diff) {
            deltas.push(diff as i8);
        } else {
            // Sentinel at an abslineinfo entry; the line is stored outright.
            deltas.push(-128);
            absolute.push((pc as u32, *line));
        }
        current = i64::from(*line);
    }

    out.extend_from_slice(&line_count.to_le_bytes());
    for delta in &deltas {
        out.push(*delta as u8);
    }
    let abs_count =
        u32::try_from(absolute.len()).map_err(|_| "too many Lua line resets".to_string())?;
    out.extend_from_slice(&abs_count.to_le_bytes());
    for (pc, line) in &absolute {
        out.extend_from_slice(&pc.to_le_bytes());
        out.extend_from_slice(&line.to_le_bytes());
    }

    let local_count = reader.count("local", MAX_ITEMS)?;
    out.extend_from_slice(&local_count.to_le_bytes());
    for _ in 0..local_count {
        let name = reader.string()?.to_vec();
        write_string(out, &name, false)?;
        out.extend_from_slice(reader.take(8)?);
    }

    let upname_count = reader.count("upvalue name", MAX_ITEMS)?;
    out.extend_from_slice(&upname_count.to_le_bytes());
    for _ in 0..upname_count {
        let name = reader.string()?.to_vec();
        write_string(out, &name, false)?;
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lua_sys;

    #[test]
    fn opcode_inverse_round_trips_for_every_byte() {
        for value in 0u16..=0xFF {
            let byte = value as u8;
            let restored = yargi_core::lua::opcode_to_restored(byte);
            assert_eq!(opcode_to_original(restored), byte, "byte {byte:#04x}");
        }
    }

    #[test]
    fn compiled_source_survives_obfuscation_and_restore() {
        let source = br#"
local function add(a, b)
  return a + b
end
local t = { 1, 2, 3 }
return add(t[1], t[2]), "xenora-engine"
"#;
        let standard = lua_sys::compile_lua(source, "@xenora_test.lua", false)
            .expect("stock Lua compiler should accept the test source");
        assert!(standard.starts_with(b"\x1bLua\x53"));

        let obfuscated = obfuscate(&standard).expect("obfuscation should succeed");
        let restored = yargi_core::lua::restore(&obfuscated)
            .expect("yargi restore must accept the obfuscated chunk");

        // Normalised header must advertise the 32-bit size_t layout and keep
        // the standard Lua 5.3 data model bytes.
        assert_eq!(&restored[12..17], &[4u8, 4, 4, 8, 8]);
        // Both the original (obfuscated) chunk and the restored chunk must
        // parse as Lua 5.3 chunks, and decompilation must recover the logic.
        // Note: `yargi_lua::parse` expects an original PUBG chunk and runs the
        // restore pass internally, so the already-restored bytes are parsed
        // with `parse_restored` instead.
        let chunk = yargi_lua::parse(&obfuscated).expect("original chunk should parse");
        assert!(chunk.main.total_code() > 0);
        let restored_chunk =
            yargi_lua::chunk::parse_restored(&restored).expect("restored chunk should parse");
        assert_eq!(chunk.main.total_code(), restored_chunk.main.total_code());
        let decompiled = yargi_lua::decompile_restored_with_fallback(&restored)
            .expect("restored chunk should decompile");
        assert!(decompiled.source.contains("xenora-engine"), "{}", decompiled.source);
        assert!(decompiled.source.contains("a + b"), "{}", decompiled.source);
    }

    #[test]
    fn long_strings_use_compact_escape_after_obfuscation() {
        // Longer than 254 bytes so the stock dumper uses the 0xFF size_t
        // escape. The obfuscated chunk must use the 4-byte escape expected by
        // `restore`, and round-trip byte-for-byte through restore.
        let payload = "xenora-long-string-".repeat(30);
        let source = format!("return \"{payload}\"");
        let standard = lua_sys::compile_lua(source.as_bytes(), "@long.lua", false)
            .expect("stock Lua compiler should accept the test source");
        let obfuscated = obfuscate(&standard).expect("long string obfuscation should succeed");
        let restored = yargi_core::lua::restore(&obfuscated)
            .expect("yargi restore must accept the obfuscated long string");
        let decompiled = yargi_lua::decompile_restored_with_fallback(&restored)
            .expect("restored long string chunk should decompile");
        assert!(decompiled.source.contains(&payload), "{}", decompiled.source);
        // Round-trip through obfuscate(restore(...)) should be stable: the
        // restored chunk has header size_t 4 and the same logical content.
        let again = obfuscate(&restored).expect("re-obfuscating the restored chunk should succeed");
        let restored_again = yargi_core::lua::restore(&again).expect("second restore should succeed");
        assert_eq!(restored, restored_again);
    }

    #[test]
    fn rejects_non_lua_input() {
        assert!(obfuscate(b"not a chunk").is_err());
    }
}
