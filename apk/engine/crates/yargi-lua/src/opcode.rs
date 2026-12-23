//! Lua 5.3 instruction decoding.
//! Layout (Lua 5.3 `lopcodes.h`, confirmed against the reference decompiler's
//! `CodeExtract` bit fields):
//! * `op`  — bits 0..5   (6 bits)
//! * `A`   — bits 6..13  (8 bits)
//! * `C`   — bits 14..22 (9 bits)
//! * `B`   — bits 23..31 (9 bits)
//! * `Bx`  — bits 14..31 (18 bits)
//! * `sBx` — `Bx - 131071`
//! * `Ax`  — bits 6..31  (26 bits)
//!
//! The restored PUBG chunks use this exact layout; the obfuscated game files use
//! the same layout with a permuted opcode field (`yargi_core::lua::restore`
//! undoes it).

/// Lua 5.3 opcodes, in the canonical order of the reference VM.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
#[repr(u8)]
pub enum Opcode {
    Move = 0,
    LoadK = 1,
    LoadKX = 2,
    LoadBool = 3,
    LoadNil = 4,
    GetUpval = 5,
    GetTabUp = 6,
    GetTable = 7,
    SetTabUp = 8,
    SetupVal = 9,
    SetTable = 10,
    NewTable = 11,
    Self_ = 12,
    Add = 13,
    Sub = 14,
    Mul = 15,
    Mod = 16,
    Pow = 17,
    Div = 18,
    IDiv = 19,
    BAnd = 20,
    BOr = 21,
    BXor = 22,
    Shl = 23,
    Shr = 24,
    Unm = 25,
    BNot = 26,
    Not = 27,
    Len = 28,
    Concat = 29,
    Jmp = 30,
    Eq = 31,
    Lt = 32,
    Le = 33,
    Test = 34,
    TestSet = 35,
    Call = 36,
    TailCall = 37,
    Return = 38,
    ForLoop = 39,
    ForPrep = 40,
    TForCall = 41,
    TForLoop = 42,
    SetList = 43,
    Closure = 44,
    VarArg = 45,
    ExtraArg = 46,
}

impl Opcode {
    /// Number of defined Lua 5.3 opcodes.
    pub const COUNT: u8 = 47;

    /// Decode an opcode number, returning `None` for values `>= 47`.
    pub fn from_u8(value: u8) -> Option<Self> {
        if value >= Self::COUNT {
            return None;
        }
        // SAFETY: the enum is `repr(u8)` and the discriminant is in range.
        Some(unsafe { std::mem::transmute::<u8, Opcode>(value) })
    }

    /// Mnemonic used by the reference disassembler (`OP_` prefix omitted).
    pub fn mnemonic(self) -> &'static str {
        match self {
            Opcode::Move => "MOVE",
            Opcode::LoadK => "LOADK",
            Opcode::LoadKX => "LOADKX",
            Opcode::LoadBool => "LOADBOOL",
            Opcode::LoadNil => "LOADNIL",
            Opcode::GetUpval => "GETUPVAL",
            Opcode::GetTabUp => "GETTABUP",
            Opcode::GetTable => "GETTABLE",
            Opcode::SetTabUp => "SETTABUP",
            Opcode::SetupVal => "SETUPVAL",
            Opcode::SetTable => "SETTABLE",
            Opcode::NewTable => "NEWTABLE",
            Opcode::Self_ => "SELF",
            Opcode::Add => "ADD",
            Opcode::Sub => "SUB",
            Opcode::Mul => "MUL",
            Opcode::Mod => "MOD",
            Opcode::Pow => "POW",
            Opcode::Div => "DIV",
            Opcode::IDiv => "IDIV",
            Opcode::BAnd => "BAND",
            Opcode::BOr => "BOR",
            Opcode::BXor => "BXOR",
            Opcode::Shl => "SHL",
            Opcode::Shr => "SHR",
            Opcode::Unm => "UNM",
            Opcode::BNot => "BNOT",
            Opcode::Not => "NOT",
            Opcode::Len => "LEN",
            Opcode::Concat => "CONCAT",
            Opcode::Jmp => "JMP",
            Opcode::Eq => "EQ",
            Opcode::Lt => "LT",
            Opcode::Le => "LE",
            Opcode::Test => "TEST",
            Opcode::TestSet => "TESTSET",
            Opcode::Call => "CALL",
            Opcode::TailCall => "TAILCALL",
            Opcode::Return => "RETURN",
            Opcode::ForLoop => "FORLOOP",
            Opcode::ForPrep => "FORPREP",
            Opcode::TForCall => "TFORCALL",
            Opcode::TForLoop => "TFORLOOP",
            Opcode::SetList => "SETLIST",
            Opcode::Closure => "CLOSURE",
            Opcode::VarArg => "VARARG",
            Opcode::ExtraArg => "EXTRAARG",
        }
    }
}

/// One decoded instruction word.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Instruction {
    /// Raw 32-bit word as stored in the chunk.
    pub word: u32,
    /// Decoded opcode (`None` for corrupt/unknown words).
    pub opcode: Option<Opcode>,
    pub a: u32,
    pub b: u32,
    pub c: u32,
    pub bx: u32,
    pub sbx: i32,
    pub ax: u32,
}

impl Instruction {
    /// `true` when the argument `index` is a constant reference (`RK` encoding,
    /// index >= 256) for the restored Lua 5.3 format.
    pub fn is_constant(index: u32) -> bool {
        index >= 256
    }
}

/// Split a raw word into the Lua 5.3 fields.
#[inline]
pub fn decode(word: u32) -> Instruction {
    let opcode = Opcode::from_u8((word & 0x3F) as u8);
    let a = (word >> 6) & 0xFF;
    let c = (word >> 14) & 0x1FF;
    let b = (word >> 23) & 0x1FF;
    let bx = (word >> 14) & 0x3FFFF;
    let ax = (word >> 6) & 0x3FFFFFF;
    Instruction {
        word,
        opcode,
        a,
        b,
        c,
        bx,
        sbx: bx as i32 - 131_071,
        ax,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn known_opcode_numbers_match_lua_53() {
        assert_eq!(Opcode::Move as u8, 0);
        assert_eq!(Opcode::Concat as u8, 29);
        assert_eq!(Opcode::Jmp as u8, 30);
        assert_eq!(Opcode::Call as u8, 36);
        assert_eq!(Opcode::SetList as u8, 43);
        assert_eq!(Opcode::Closure as u8, 44);
        assert_eq!(Opcode::VarArg as u8, 45);
        assert_eq!(Opcode::ExtraArg as u8, 46);
        assert_eq!(Opcode::COUNT, 47);
        assert!(Opcode::from_u8(47).is_none());
        assert_eq!(Opcode::from_u8(44), Some(Opcode::Closure));
    }

    #[test]
    fn decoding_fields_round_trips() {
        // iABC: op=7 (GETTABLE), A=3, C=4, B=5
        let word = 7 | (3 << 6) | (4 << 14) | (5 << 23);
        let instruction = decode(word);
        assert_eq!(instruction.opcode, Some(Opcode::GetTable));
        assert_eq!(instruction.a, 3);
        assert_eq!(instruction.c, 4);
        assert_eq!(instruction.b, 5);
        assert_eq!(instruction.bx, (5 << 9) | 4);
        assert_eq!(instruction.sbx, (5 << 9 | 4) - 131_071);

        // iAx: op=1 (LOADK), Ax=300
        let word = 1 | (300 << 6);
        let instruction = decode(word);
        assert_eq!(instruction.opcode, Some(Opcode::LoadK));
        assert_eq!(instruction.ax, 300);

        // iAsBx: op=30 (JMP), A=0, sBx=-5
        let bx = (131_071 - 5) as u32;
        let word = 30 | (bx << 14);
        let instruction = decode(word);
        assert_eq!(instruction.opcode, Some(Opcode::Jmp));
        assert_eq!(instruction.sbx, -5);
    }

    #[test]
    fn mnemonic_coverage() {
        for value in 0..Opcode::COUNT {
            let opcode = Opcode::from_u8(value).expect("valid opcode");
            assert!(!opcode.mnemonic().is_empty());
        }
    }
}
