//! Decode failures and their classes.

/// Why a packed input was rejected.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum DecodeError {
    InputTooLarge {
        max_bytes: u64,
    },
    DepthExceeded {
        max_depth: u64,
    },
    NodesExceeded {
        max_nodes: u64,
    },
    ContainerExceeded {
        max_items: u64,
    },
    Truncated,
    InvalidTag(u8),
    /// An end marker outside any compound.
    UnexpectedEnd,
    MissingRecordLabel,
    /// A dictionary key, `Embedded` prefix, or annotation closed without its value.
    MissingValue,
    LengthOverflow,
    InvalidUtf8,
    /// An IEEE 754 atom whose payload is not exactly 8 bytes.
    InvalidFloatWidth,
    DuplicateElement,
    NonCanonicalLength,
    NonCanonicalInteger,
    UnsortedElements,
    Annotation,
    TrailingBytes,
}

/// The kind of rejection: a configured ceiling, bytes no Preserves reader accepts, or parseable
/// bytes that differ from the canonical encoding of the value they denote.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum DecodeErrorClass {
    Limit,
    Malformed,
    NonCanonical,
}

impl DecodeError {
    pub const fn class(self) -> DecodeErrorClass {
        match self {
            Self::InputTooLarge { .. }
            | Self::DepthExceeded { .. }
            | Self::NodesExceeded { .. }
            | Self::ContainerExceeded { .. } => DecodeErrorClass::Limit,
            Self::Truncated
            | Self::InvalidTag(_)
            | Self::UnexpectedEnd
            | Self::MissingRecordLabel
            | Self::MissingValue
            | Self::LengthOverflow
            | Self::InvalidUtf8
            | Self::InvalidFloatWidth
            | Self::DuplicateElement => DecodeErrorClass::Malformed,
            Self::NonCanonicalLength
            | Self::NonCanonicalInteger
            | Self::UnsortedElements
            | Self::Annotation
            | Self::TrailingBytes => DecodeErrorClass::NonCanonical,
        }
    }
}

impl core::fmt::Display for DecodeError {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::InputTooLarge { max_bytes } => write!(formatter, "packed input exceeds {max_bytes} bytes"),
            Self::DepthExceeded { max_depth } => write!(formatter, "packed input exceeds nesting depth {max_depth}"),
            Self::NodesExceeded { max_nodes } => write!(formatter, "packed input exceeds {max_nodes} values"),
            Self::ContainerExceeded { max_items } => write!(formatter, "packed compound exceeds {max_items} children"),
            Self::Truncated => formatter.write_str("packed input ends inside a value"),
            Self::InvalidTag(byte) => write!(formatter, "invalid packed tag {byte:#04x}"),
            Self::UnexpectedEnd => formatter.write_str("packed end marker outside a compound"),
            Self::MissingRecordLabel => formatter.write_str("packed record has no label"),
            Self::MissingValue => formatter.write_str("packed key, embedded, or annotation prefix has no value"),
            Self::LengthOverflow => formatter.write_str("packed length does not fit"),
            Self::InvalidUtf8 => formatter.write_str("packed string or symbol is not UTF-8"),
            Self::InvalidFloatWidth => formatter.write_str("packed IEEE 754 value is not 8 bytes wide"),
            Self::DuplicateElement => formatter.write_str("packed set element or dictionary key is duplicated"),
            Self::NonCanonicalLength => formatter.write_str("packed length varint is not minimal"),
            Self::NonCanonicalInteger => formatter.write_str("packed integer is not minimal"),
            Self::UnsortedElements => {
                formatter.write_str("packed set elements or dictionary keys are not in canonical order")
            }
            Self::Annotation => formatter.write_str("packed annotations are not canonical"),
            Self::TrailingBytes => formatter.write_str("packed input has bytes after the value"),
        }
    }
}

/// A strict canonical decode failure with the `molten` shell's established class and message.
///
/// Bytes no Preserves reader accepts are [`crate::fault::FailureKind::Preserves`] failures;
/// parseable bytes that are not the canonical encoding of their value, or that exceed a limit, are
/// [`crate::fault::FailureKind::InvalidHarness`] denials. The rail's `strict_canonical_decode` and
/// the dataspace kernel's snapshot decoder both report a [`super::decode_canonical`] failure
/// through this type.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StrictDecodeError(pub DecodeError);

impl From<DecodeError> for StrictDecodeError {
    fn from(error: DecodeError) -> Self {
        Self(error)
    }
}

impl core::fmt::Display for StrictDecodeError {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        let error = self.0;
        match error.class() {
            DecodeErrorClass::Malformed => write!(formatter, "malformed packed Preserves input: {error}"),
            DecodeErrorClass::NonCanonical => write!(
                formatter,
                "strict canonical Preserves decode failed: input bytes differ from canonical re-encoding: {error}"
            ),
            DecodeErrorClass::Limit => write!(formatter, "strict canonical Preserves decode failed: {error}"),
        }
    }
}

impl core::error::Error for StrictDecodeError {}

impl crate::fault::Classified for StrictDecodeError {
    fn failure_kind(&self) -> crate::fault::FailureKind {
        match self.0.class() {
            DecodeErrorClass::Malformed => crate::fault::FailureKind::Preserves,
            DecodeErrorClass::NonCanonical | DecodeErrorClass::Limit => crate::fault::FailureKind::InvalidHarness,
        }
    }
}
