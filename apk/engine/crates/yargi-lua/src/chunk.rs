//! Parser for restored PUBG Mobile Lua 5.3 chunks.
//! The restored format is the standard Lua 5.3 binary container (with a 1-byte
//! string size encoding used by the game's Lua fork) produced by
//! [`yargi_core::lua::restore`]. The parser never panics on malformed input: it
//! returns an error instead, so a corrupt file only fails its own entry.

use thiserror::Error;

/// Errors produced while parsing or restoring Lua chunks.
#[derive(Debug, Error)]
pub enum LuaError {
    #[error("unexpected end of Lua data: needed {needed} byte(s) at offset {offset}, {available} available")]
    Eof {
        offset: usize,
        needed: usize,
        available: usize,
    },
    #[error("bad Lua chunk signature")]
    BadSignature,
    #[error("unsupported Lua chunk version 0x{0:02x} (supported: 0x53)")]
    UnsupportedVersion(u8),
    #[error("unsupported Lua header field {field}={value} (expected {expected})")]
    UnsupportedField {
        field: &'static str,
        value: u32,
        expected: u32,
    },
    #[error("implausible {what} count {count} at offset {offset}")]
    BadCount {
        what: &'static str,
        count: u32,
        offset: usize,
    },
    #[error("unknown constant tag {tag} at offset {offset}")]
    BadConstantTag { tag: u8, offset: usize },
    #[error("function nesting is too deep")]
    TooDeep,
    #[error("trailing {0} byte(s) after the main function")]
    Trailing(usize),
    #[error("restore failed: {0}")]
    Restore(#[from] yargi_core::error::Error),
}

/// Convenience alias.
pub type Result<T> = std::result::Result<T, LuaError>;

const MAX_CODE: u32 = 4_000_000;
const MAX_ITEMS: u32 = 1_000_000;
const MAX_DEPTH: usize = 200;

/// Parsed Lua chunk header (validated to the supported format).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Header {
    pub version: u8,
    pub format: u8,
    pub int_size: u8,
    pub size_t_size: u8,
    pub instruction_size: u8,
    pub integer_size: u8,
    pub float_size: u8,
}

/// One constant from a function's constant table.
#[derive(Debug, Clone, PartialEq)]
pub enum Constant {
    Nil,
    Boolean(bool),
    Number(f64),
    Integer(i64),
    /// String payload bytes (Lua strings are byte strings, not necessarily UTF-8).
    String(Vec<u8>),
}

impl Constant {
    /// Interpret the constant as a `u8`-indexable string, if it is one.
    pub fn as_string(&self) -> Option<&[u8]> {
        match self {
            Constant::String(bytes) => Some(bytes),
            _ => None,
        }
    }
}

/// An upvalue descriptor.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Upvalue {
    pub instack: bool,
    pub index: u8,
}

/// A local variable debug entry.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Local {
    pub name: Vec<u8>,
    pub start_pc: i32,
    pub end_pc: i32,
}

/// A parsed Lua function (prototype).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Function {
    /// Chunk name (`@<path>` for the main function, empty for prototypes).
    pub source: Vec<u8>,
    pub line_defined: i32,
    pub last_line_defined: i32,
    pub num_params: u8,
    pub is_vararg: u8,
    pub max_stack_size: u8,
    pub code: Vec<u32>,
    pub constants: Vec<Constant>,
    pub upvalues: Vec<Upvalue>,
    pub protos: Vec<Function>,
    pub line_info: Vec<i32>,
    pub locals: Vec<Local>,
    pub upvalue_names: Vec<Vec<u8>>,
}

impl Function {
    /// Decoded instruction at `pc`, or `None` when out of range.
    pub fn instruction(&self, pc: usize) -> Option<crate::Instruction> {
        self.code.get(pc).map(|word| crate::decode(*word))
    }

    /// Total number of instructions in this function and all its prototypes.
    pub fn total_code(&self) -> usize {
        self.code.len() + self.protos.iter().map(Function::total_code).sum::<usize>()
    }

    /// Depth-first iteration over this function and all prototypes.
    pub fn walk(&self) -> impl Iterator<Item = &Function> {
        let mut stack = vec![self];
        std::iter::from_fn(move || {
            let current = stack.pop()?;
            stack.extend(current.protos.iter().rev());
            Some(current)
        })
    }

    /// Every constant string in this function and its prototypes.
    pub fn all_strings(&self) -> impl Iterator<Item = &[u8]> {
        self.walk()
            .flat_map(|function| function.constants.iter())
            .filter_map(Constant::as_string)
    }
}

/// A fully parsed chunk.
#[derive(Debug, Clone, PartialEq)]
pub struct Chunk {
    pub header: Header,
    /// Number of upvalues of the main closure (header byte after the sizes).
    pub main_upvalues: u8,
    pub main: Function,
    /// Number of bytes consumed by the parser (equals the input length on
    /// success).
    pub consumed: usize,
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
            .ok_or_else(|| LuaError::Eof {
                offset: self.position,
                needed: count,
                available: self.remaining(),
            })?;
        if end > self.data.len() {
            return Err(LuaError::Eof {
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

    fn u32(&mut self) -> Result<u32> {
        let bytes = self.take(4)?;
        Ok(u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
    }

    fn i32(&mut self) -> Result<i32> {
        Ok(self.u32()? as i32)
    }

    fn i64(&mut self) -> Result<i64> {
        let bytes = self.take(8)?;
        Ok(i64::from_le_bytes(bytes.try_into().expect("8 bytes read")))
    }

    fn f64(&mut self) -> Result<f64> {
        let bytes = self.take(8)?;
        Ok(f64::from_le_bytes(bytes.try_into().expect("8 bytes read")))
    }

    fn count(&mut self, what: &'static str, max: u32) -> Result<u32> {
        let offset = self.position;
        let value = self.u32()?;
        if value > max {
            return Err(LuaError::BadCount {
                what,
                count: value,
                offset,
            });
        }
        Ok(value)
    }

    fn string(&mut self) -> Result<Vec<u8>> {
        let offset = self.position;
        let first = self.u8()?;
        let size = if first == 0xFF {
            let size = self.u32()?;
            if size > 16 * 1024 * 1024 {
                return Err(LuaError::BadCount {
                    what: "string length",
                    count: size,
                    offset,
                });
            }
            size
        } else {
            u32::from(first)
        };
        if size == 0 {
            return Ok(Vec::new());
        }
        Ok(self.take(size as usize - 1)?.to_vec())
    }
}

/// Parse a restored Lua chunk from raw bytes.
pub fn parse_restored(data: &[u8]) -> Result<Chunk> {
    let mut reader = Reader::new(data);
    let header_bytes = reader.take(33)?;
    if &header_bytes[..4] != b"\x1bLua" {
        return Err(LuaError::BadSignature);
    }
    let version = header_bytes[4];
    if version != 0x53 {
        return Err(LuaError::UnsupportedVersion(version));
    }
    let format = header_bytes[5];
    let luac_data = &header_bytes[6..12];
    let int_size = header_bytes[12];
    let size_t_size = header_bytes[13];
    let instruction_size = header_bytes[14];
    let integer_size = header_bytes[15];
    let float_size = header_bytes[16];
    if luac_data != [0x19, 0x93, 0x0d, 0x0a, 0x1a, 0x0a] {
        return Err(LuaError::BadSignature);
    }
    for (field, value, expected) in [
        ("format", format, 0u32),
        ("int_size", int_size, 4),
        ("size_t_size", size_t_size, 4),
        ("instruction_size", instruction_size, 4),
        ("integer_size", integer_size, 8),
        ("float_size", float_size, 8),
    ] {
        if u32::from(value) != expected {
            return Err(LuaError::UnsupportedField {
                field,
                value: u32::from(value),
                expected,
            });
        }
    }
    let header = Header {
        version,
        format,
        int_size,
        size_t_size,
        instruction_size,
        integer_size,
        float_size,
    };
    // Main closure upvalue count.
    let main_upvalues = reader.u8()?;
    let main = parse_function(&mut reader, 0)?;
    let consumed = reader.position;
    if consumed != data.len() {
        return Err(LuaError::Trailing(data.len() - consumed));
    }
    Ok(Chunk {
        header,
        main_upvalues,
        main,
        consumed,
    })
}

/// Parse an *original* (obfuscated) game chunk by restoring it first.
pub fn parse(data: &[u8]) -> Result<Chunk> {
    let restored = yargi_core::lua::restore(data)?;
    parse_restored(&restored)
}

fn parse_function(reader: &mut Reader<'_>, depth: usize) -> Result<Function> {
    if depth > MAX_DEPTH {
        return Err(LuaError::TooDeep);
    }
    let source = reader.string()?;
    let line_defined = reader.i32()?;
    let last_line_defined = reader.i32()?;
    let num_params = reader.u8()?;
    let is_vararg = reader.u8()?;
    let max_stack_size = reader.u8()?;

    let code_count = reader.count("code", MAX_CODE)?;
    let mut code = Vec::with_capacity(code_count as usize);
    for _ in 0..code_count {
        code.push(reader.u32()?);
    }

    let constant_count = reader.count("constant", MAX_ITEMS)?;
    let mut constants = Vec::with_capacity(constant_count as usize);
    for _ in 0..constant_count {
        let offset = reader.position;
        let tag = reader.u8()?;
        constants.push(match tag {
            0 => Constant::Nil,
            1 => Constant::Boolean(reader.u8()? != 0),
            3 => Constant::Number(reader.f64()?),
            19 => Constant::Integer(reader.i64()?),
            4 | 20 => Constant::String(reader.string()?),
            other => return Err(LuaError::BadConstantTag { tag: other, offset }),
        });
    }

    let upvalue_count = reader.count("upvalue", MAX_ITEMS)?;
    let mut upvalues = Vec::with_capacity(upvalue_count as usize);
    for _ in 0..upvalue_count {
        let instack = reader.u8()? != 0;
        let index = reader.u8()?;
        upvalues.push(Upvalue { instack, index });
    }

    let proto_count = reader.count("prototype", MAX_ITEMS)?;
    let mut protos = Vec::with_capacity(proto_count as usize);
    for _ in 0..proto_count {
        protos.push(parse_function(reader, depth + 1)?);
    }

    let line_count = reader.count("lineinfo", MAX_ITEMS)?;
    let mut line_info = Vec::with_capacity(line_count as usize);
    for _ in 0..line_count {
        line_info.push(reader.i32()?);
    }

    let local_count = reader.count("local", MAX_ITEMS)?;
    let mut locals = Vec::with_capacity(local_count as usize);
    for _ in 0..local_count {
        let name = reader.string()?;
        let start_pc = reader.i32()?;
        let end_pc = reader.i32()?;
        locals.push(Local {
            name,
            start_pc,
            end_pc,
        });
    }

    let upname_count = reader.count("upvalue name", MAX_ITEMS)?;
    let mut upvalue_names = Vec::with_capacity(upname_count as usize);
    for _ in 0..upname_count {
        upvalue_names.push(reader.string()?);
    }

    Ok(Function {
        source,
        line_defined,
        last_line_defined,
        num_params,
        is_vararg,
        max_stack_size,
        code,
        constants,
        upvalues,
        protos,
        line_info,
        locals,
        upvalue_names,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn fixtures() -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../yargi-core/tests/fixtures/lua")
    }

    #[test]
    fn reference_restored_fixtures_parse_completely() {
        let root = fixtures();
        let entries = std::fs::read_dir(&root).expect("fixture dir");
        let mut cases = 0;
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().and_then(|ext| ext.to_str()) != Some("luac") {
                continue;
            }
            cases += 1;
            let data = std::fs::read(&path).expect("fixture read");
            let chunk =
                parse_restored(&data).unwrap_or_else(|error| panic!("{}: {error}", path.display()));
            assert_eq!(chunk.consumed, data.len(), "{}", path.display());
            assert!(!chunk.main.code.is_empty(), "{}", path.display());
            assert!(
                chunk.main.total_code() >= chunk.main.code.len(),
                "{}",
                path.display()
            );
            for function in chunk.main.walk() {
                for (pc, word) in function.code.iter().enumerate() {
                    let instruction = crate::decode(*word);
                    assert!(
                        instruction.opcode.is_some(),
                        "{}: unknown opcode {:#04x} at pc {pc}",
                        path.display(),
                        word & 0x3F
                    );
                }
                if !function.line_info.is_empty() {
                    assert_eq!(
                        function.line_info.len(),
                        function.code.len(),
                        "{}: lineinfo length mismatch",
                        path.display()
                    );
                }
            }
        }
        assert!(
            cases >= 10,
            "expected at least 10 restored fixtures, got {cases}"
        );
    }

    #[test]
    fn original_fixtures_restore_then_parse() {
        let root = fixtures();
        let entries = std::fs::read_dir(&root).expect("fixture dir");
        let mut cases = 0;
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().and_then(|ext| ext.to_str()) != Some("lua") {
                continue;
            }
            cases += 1;
            let data = std::fs::read(&path).expect("fixture read");
            let chunk = parse(&data).unwrap_or_else(|error| panic!("{}: {error}", path.display()));
            assert!(!chunk.main.code.is_empty(), "{}", path.display());
            assert!(
                chunk.main.source.starts_with(b"@."),
                "{}: unexpected source {:?}",
                path.display(),
                String::from_utf8_lossy(&chunk.main.source)
            );
        }
        assert!(
            cases >= 10,
            "expected at least 10 original fixtures, got {cases}"
        );
    }

    #[test]
    fn rejects_bad_input() {
        assert!(matches!(parse_restored(b"nope"), Err(LuaError::Eof { .. })));
        let mut data = vec![0u8; 34];
        data[..4].copy_from_slice(b"\x1bLua");
        data[4] = 0x54;
        assert!(matches!(
            parse_restored(&data),
            Err(LuaError::UnsupportedVersion(0x54))
        ));
    }
}
