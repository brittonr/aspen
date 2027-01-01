//! Packed Preserves wire tags (`0x80..0xB7`).

pub(crate) const FALSE: u8 = 0x80;
pub(crate) const TRUE: u8 = 0x81;
pub(crate) const END: u8 = 0x84;
pub(crate) const ANNOTATION: u8 = 0x85;
pub(crate) const EMBEDDED: u8 = 0x86;
pub(crate) const IEEE754: u8 = 0x87;
pub(crate) const SIGNED_INTEGER: u8 = 0xB0;
pub(crate) const STRING: u8 = 0xB1;
pub(crate) const BYTE_STRING: u8 = 0xB2;
pub(crate) const SYMBOL: u8 = 0xB3;
pub(crate) const RECORD: u8 = 0xB4;
pub(crate) const SEQUENCE: u8 = 0xB5;
pub(crate) const SET: u8 = 0xB6;
pub(crate) const DICTIONARY: u8 = 0xB7;

/// Width of the only admitted IEEE 754 payload (binary64).
pub(crate) const IEEE754_WIDTH: usize = 8;

/// One packed wire tag. Every other byte in tag position is invalid.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[octet::sealed_enum]
pub(crate) enum Tag {
    False,
    True,
    End,
    Annotation,
    Embedded,
    Ieee754,
    SignedInteger,
    String,
    ByteString,
    Symbol,
    Record,
    Sequence,
    Set,
    Dictionary,
}

impl Tag {
    pub const fn from_byte(byte: u8) -> Option<Self> {
        match byte {
            FALSE => Some(Self::False),
            TRUE => Some(Self::True),
            END => Some(Self::End),
            ANNOTATION => Some(Self::Annotation),
            EMBEDDED => Some(Self::Embedded),
            IEEE754 => Some(Self::Ieee754),
            SIGNED_INTEGER => Some(Self::SignedInteger),
            STRING => Some(Self::String),
            BYTE_STRING => Some(Self::ByteString),
            SYMBOL => Some(Self::Symbol),
            RECORD => Some(Self::Record),
            SEQUENCE => Some(Self::Sequence),
            SET => Some(Self::Set),
            DICTIONARY => Some(Self::Dictionary),
            _ => None,
        }
    }

    pub const fn byte(self) -> u8 {
        match self {
            Self::False => FALSE,
            Self::True => TRUE,
            Self::End => END,
            Self::Annotation => ANNOTATION,
            Self::Embedded => EMBEDDED,
            Self::Ieee754 => IEEE754,
            Self::SignedInteger => SIGNED_INTEGER,
            Self::String => STRING,
            Self::ByteString => BYTE_STRING,
            Self::Symbol => SYMBOL,
            Self::Record => RECORD,
            Self::Sequence => SEQUENCE,
            Self::Set => SET,
            Self::Dictionary => DICTIONARY,
        }
    }
}
