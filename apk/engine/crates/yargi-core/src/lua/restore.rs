//! Restore PUBG Mobile Lua bytecode into the format understood by `unluac`.
//! The transformation was recovered by differential analysis and is validated
//! byte-for-byte against the reference front-end output (see
//! `docs/lua-bytecode-restore.md` and `tests/fixtures/lua/`):
//! * strings are XOR-encrypted with a 32-byte repeating key (position based),
//! * the low 7 bits of each instruction word hold a permuted opcode,
//! * debug info uses Lua 5.4 style compact line info (signed byte deltas plus an
//!   `abslineinfo` table) that must be expanded to absolute 32-bit line numbers,
//!   while the `abslineinfo` table itself is dropped.
//!
//! The rest of the container (header, function layout, constants, upvalues,
//! prototypes, locals, upvalue names) is copied through unchanged.

use std::collections::HashMap;

use crate::error::{Error, Result};

/// Repeating XOR key for string payloads (index = position inside the string).
pub const STRING_KEY: [u8; 32] = [
    0x11, 0x21, 0x36, 0x47, 0x46, 0x57, 0xA7, 0x8D, 0x9D, 0x84, 0x90, 0xD8, 0xAB, 0x00, 0x8C, 0x35,
    0x26, 0x1A, 0xF7, 0xE4, 0x58, 0x05, 0xB8, 0xB3, 0x15, 0x07, 0xD0, 0x2C, 0x1E, 0x8F, 0xF6, 0xC8,
];

const SIGNATURE: [u8; 4] = [0x1B, b'L', b'u', b'a'];
const VERSION_53: u8 = 0x53;
/// Hard cap to reject corrupt data before allocating.
const MAX_CODE: u32 = 4_000_000;
const MAX_ITEMS: u32 = 1_000_000;
const MAX_DEPTH: usize = 200;

fn invalid(message: impl Into<String>) -> Error {
    Error::Lua(message.into())
}

/// Map one original opcode byte to the restored (unluac) opcode byte.
/// The permutation acts on the low 6 bits (`x < 30 ? (x + 13) % 30 : x`, the
/// inverse of the `+17` rotation observed in the original files) and preserves
/// bits 6 and 7, which belong to the instruction's `A` operand.
#[inline]
pub fn opcode_to_restored(byte: u8) -> u8 {
    let low = byte & 0x3F;
    let mapped = if low < 30 { (low + 13) % 30 } else { low };
    (byte & 0xC0) | mapped
}

/// Decrypt one string payload in place (XOR with [`STRING_KEY`]).
#[inline]
fn decrypt(content: &[u8]) -> Vec<u8> {
    content
        .iter()
        .enumerate()
        .map(|(index, byte)| byte ^ STRING_KEY[index % STRING_KEY.len()])
        .collect()
}

struct Reader<'a> {
    data: &'a [u8],
    position: usize,
}

impl<'a> Reader<'a> {
    fn new(data: &'a [u8]) -> Self {
        Self { data, position: 0 }
    }

    fn remaining(&self) -> usize {
        self.data.len().saturating_sub(self.position)
    }

    fn take(&mut self, count: usize) -> Result<&'a [u8]> {
        let end = self
            .position
            .checked_add(count)
            .ok_or_else(|| invalid("offset overflow"))?;
        if end > self.data.len() {
            return Err(Error::UnexpectedEof {
                offset: self.position,
                needed: count,
                available: self.remaining(),
            });
        }
        let slice = &self.data[self.position..end];
        self.position = end;
        Ok(slice)
    }

    fn u8(&mut self) -> Result<u8> {
        Ok(self.take(1)?[0])
    }

    fn i8(&mut self) -> Result<i8> {
        Ok(self.u8()? as i8)
    }

    fn u32(&mut self) -> Result<u32> {
        let bytes = self.take(4)?;
        Ok(u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
    }

    fn i32(&mut self) -> Result<i32> {
        Ok(self.u32()? as i32)
    }

    fn count(&mut self, what: &str, max: u32) -> Result<u32> {
        let value = self.u32()?;
        if value > max {
            return Err(invalid(format!(
                "implausible {what} count {value} at offset {}",
                self.position - 4
            )));
        }
        Ok(value)
    }

    /// Read a length-prefixed string and return the still-encrypted payload.
    fn string(&mut self) -> Result<Vec<u8>> {
        let first = self.u8()?;
        let size = if first == 0xFF {
            self.u32()?
        } else {
            u32::from(first)
        };
        if size == 0 {
            return Ok(Vec::new());
        }
        Ok(self.take(size as usize - 1)?.to_vec())
    }
}

fn write_string(out: &mut Vec<u8>, content: &[u8], empty_as_zero: bool) -> Result<()> {
    if content.is_empty() && empty_as_zero {
        out.push(0);
        return Ok(());
    }
    let size = content.len() + 1;
    if size < 0xFF {
        out.push(size as u8);
    } else {
        out.push(0xFF);
        out.extend_from_slice(&(size as u32).to_le_bytes());
    }
    out.extend_from_slice(content);
    Ok(())
}

struct FunctionHeader {
    line_defined: i32,
}

/// Restore one chunk. The returned bytes match the reference front-end output
/// exactly.
pub fn restore(data: &[u8]) -> Result<Vec<u8>> {
    let mut reader = Reader::new(data);
    let header = reader.take(34)?;
    if header[..4] != SIGNATURE {
        return Err(invalid(format!(
            "bad Lua chunk signature {:02x?}",
            &header[..4]
        )));
    }
    if header[4] != VERSION_53 {
        return Err(invalid(format!(
            "unsupported Lua chunk version 0x{:02x}",
            header[4]
        )));
    }

    let mut out = Vec::with_capacity(data.len() + data.len() / 4 + 64);
    out.extend_from_slice(header);
    restore_function(&mut reader, &mut out, 0)?;
    if reader.remaining() != 0 {
        return Err(invalid(format!(
            "{} trailing byte(s) after the main function",
            reader.remaining()
        )));
    }
    Ok(out)
}

fn restore_function(reader: &mut Reader, out: &mut Vec<u8>, depth: usize) -> Result<()> {
    if depth > MAX_DEPTH {
        return Err(invalid("function nesting is too deep"));
    }

    let source = reader.string()?;
    write_string(out, &decrypt(&source), true)?;

    let header = FunctionHeader {
        line_defined: reader.i32()?,
    };
    let last_line_defined = reader.i32()?;
    let num_params = reader.u8()?;
    let is_vararg = reader.u8()?;
    let max_stack = reader.u8()?;
    out.extend_from_slice(&header.line_defined.to_le_bytes());
    out.extend_from_slice(&last_line_defined.to_le_bytes());
    out.extend_from_slice(&[num_params, is_vararg, max_stack]);

    let code_count = reader.count("code", MAX_CODE)?;
    out.extend_from_slice(&code_count.to_le_bytes());
    for _ in 0..code_count {
        let word = reader.u32()?;
        let restored = (word & 0xFFFF_FF00) | u32::from(opcode_to_restored(word as u8));
        out.extend_from_slice(&restored.to_le_bytes());
    }

    let constant_count = reader.count("constant", MAX_ITEMS)?;
    out.extend_from_slice(&constant_count.to_le_bytes());
    for index in 0..constant_count {
        let tag = reader.u8()?;
        out.push(tag);
        match tag {
            0 => {}
            1 => out.push(reader.u8()?),
            3 => out.extend_from_slice(reader.take(8)?),
            4 | 20 => write_string(out, &decrypt(&reader.string()?), false)?,
            19 => out.extend_from_slice(reader.take(8)?),
            other => {
                return Err(invalid(format!(
                    "unknown constant tag {other} at constant {index}"
                )))
            }
        }
    }

    let upvalue_count = reader.count("upvalue", MAX_ITEMS)?;
    out.extend_from_slice(&upvalue_count.to_le_bytes());
    for _ in 0..upvalue_count {
        out.extend_from_slice(reader.take(2)?);
    }

    let proto_count = reader.count("prototype", MAX_ITEMS)?;
    out.extend_from_slice(&proto_count.to_le_bytes());
    for _ in 0..proto_count {
        restore_function(reader, out, depth + 1)?;
    }

    restore_debug(reader, out, header.line_defined)
}

/// Convert compact Lua 5.4 style debug info into absolute line numbers.
fn restore_debug(reader: &mut Reader, out: &mut Vec<u8>, line_defined: i32) -> Result<()> {
    let line_count = reader.count("lineinfo", MAX_ITEMS)?;
    let mut deltas = Vec::with_capacity(line_count as usize);
    for _ in 0..line_count {
        deltas.push(reader.i8()?);
    }

    let abs_count = reader.count("abslineinfo", MAX_ITEMS)?;
    let mut absolute: HashMap<u32, i32> = HashMap::with_capacity(abs_count as usize);
    for _ in 0..abs_count {
        let pc = reader.u32()?;
        let line = reader.i32()?;
        absolute.insert(pc, line);
    }

    out.extend_from_slice(&line_count.to_le_bytes());
    let mut current = line_defined;
    for (pc, delta) in deltas.into_iter().enumerate() {
        let pc = pc as u32;
        if let Some(line) = absolute.get(&pc) {
            // At an abslineinfo entry the delta byte is a sentinel and must be
            // ignored; the running line is replaced outright.
            current = *line;
        } else {
            current = current.wrapping_add(i32::from(delta));
        }
        out.extend_from_slice(&current.to_le_bytes());
    }

    let local_count = reader.count("local", MAX_ITEMS)?;
    out.extend_from_slice(&local_count.to_le_bytes());
    for _ in 0..local_count {
        write_string(out, &decrypt(&reader.string()?), false)?;
        out.extend_from_slice(reader.take(8)?);
    }

    let upname_count = reader.count("upvalue name", MAX_ITEMS)?;
    out.extend_from_slice(&upname_count.to_le_bytes());
    for _ in 0..upname_count {
        write_string(out, &decrypt(&reader.string()?), false)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn opcode_rotation_matches_observed_pairs() {
        // (original, restored) pairs observed in real files.
        for (original, restored) in [
            (0x00u8, 0x0D),
            (0x0D, 0x1A),
            (0x11, 0x00),
            (0x1D, 0x0C),
            (0x1E, 0x1E),
            (0x40, 0x4D),
            (0x51, 0x40),
            (0x6C, 0x6C),
        ] {
            assert_eq!(
                opcode_to_restored(original),
                restored,
                "original {original:#04x}"
            );
        }
    }

    #[test]
    fn opcode_preserves_operand_bits() {
        for byte in 0u16..=0xFF {
            let byte = byte as u8;
            assert_eq!(opcode_to_restored(byte) & 0xC0, byte & 0xC0);
        }
    }

    #[test]
    fn opcode_mapping_is_a_bijection() {
        let mut seen = [false; 128];
        for byte in 0u16..=0x7F {
            let mapped = opcode_to_restored(byte as u8);
            assert_eq!(mapped & 0x80, 0);
            assert!(!seen[mapped as usize], "duplicate output {mapped:#04x}");
            seen[mapped as usize] = true;
        }
        assert!(seen.iter().all(|value| *value));
    }

    #[test]
    fn rejects_bad_signature() {
        let mut data = vec![0u8; 40];
        data[..4].copy_from_slice(b"nope");
        let error = restore(&data).expect_err("bad signature");
        assert!(matches!(error, Error::Lua(_)), "{error}");

        let error = restore(b"short").expect_err("truncated header");
        assert!(matches!(error, Error::UnexpectedEof { .. }), "{error}");
    }
}
