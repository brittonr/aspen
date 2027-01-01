//! Canonical [`super::PreservesCodec`] implementations for primitive and standard container types.

use super::PreservesCodec;

macro_rules! impl_preserves_codec_wire_methods {
    () => {
        fn to_canonical_bytes(&self) -> alloc::vec::Vec<u8> {
            super::encode_canonical_bytes(&self.encode_preserves())
        }

        fn from_canonical_bytes(bytes: &[u8]) -> Result<Self, super::CodecError> {
            Self::from_canonical_bytes_with_limits(bytes, &super::DEFAULT_DECODE_LIMITS)
        }

        fn from_canonical_bytes_with_limits(
            bytes: &[u8],
            limits: &molten_preserves_core::reader::DecodeLimits,
        ) -> Result<Self, super::CodecError> {
            let value = super::decode_canonical_bytes(bytes, limits)?;
            Self::decode_preserves(&value)
        }

        fn content_ref(&self) -> molten_preserves_core::identity::ContentRef {
            super::canonical_content_ref(&self.to_canonical_bytes())
        }
    };
}

impl PreservesCodec for molten_preserves_core::model::PackedValue {
    fn encode_preserves(&self) -> Self {
        self.clone()
    }

    fn decode_preserves(value: &Self) -> Result<Self, super::CodecError> {
        Ok(value.clone())
    }

    impl_preserves_codec_wire_methods!();
}

impl PreservesCodec for () {
    fn encode_preserves(&self) -> molten_preserves_core::model::PackedValue {
        molten_preserves_core::model::PackedValue::symbol_record("unit", alloc::vec::Vec::new())
    }

    fn decode_preserves(value: &molten_preserves_core::model::PackedValue) -> Result<Self, super::CodecError> {
        value
            .symbol_record_fields("unit", 0)
            .map(|_| ())
            .ok_or(super::CodecError::InvalidRecord { label: "unit" })
    }

    impl_preserves_codec_wire_methods!();
}

impl PreservesCodec for bool {
    fn encode_preserves(&self) -> molten_preserves_core::model::PackedValue {
        molten_preserves_core::model::PackedValue::Boolean(*self)
    }

    fn decode_preserves(value: &molten_preserves_core::model::PackedValue) -> Result<Self, super::CodecError> {
        match value {
            molten_preserves_core::model::PackedValue::Boolean(flag) => Ok(*flag),
            molten_preserves_core::model::PackedValue::Double(_)
            | molten_preserves_core::model::PackedValue::SignedInteger(_)
            | molten_preserves_core::model::PackedValue::String(_)
            | molten_preserves_core::model::PackedValue::ByteString(_)
            | molten_preserves_core::model::PackedValue::Symbol(_)
            | molten_preserves_core::model::PackedValue::Record(_)
            | molten_preserves_core::model::PackedValue::Sequence(_)
            | molten_preserves_core::model::PackedValue::Set(_)
            | molten_preserves_core::model::PackedValue::Dictionary(_)
            | molten_preserves_core::model::PackedValue::Embedded(_) => {
                Err(super::CodecError::TypeMismatch { expected: "boolean" })
            }
        }
    }

    impl_preserves_codec_wire_methods!();
}

impl PreservesCodec for u64 {
    fn encode_preserves(&self) -> molten_preserves_core::model::PackedValue {
        molten_preserves_core::model::PackedValue::from(*self)
    }

    fn decode_preserves(value: &molten_preserves_core::model::PackedValue) -> Result<Self, super::CodecError> {
        let molten_preserves_core::model::PackedValue::SignedInteger(integer) = value else {
            return Err(super::CodecError::TypeMismatch { expected: "u64" });
        };
        integer.to_u64().ok_or(super::CodecError::IntegerOutOfRange)
    }

    impl_preserves_codec_wire_methods!();
}

impl PreservesCodec for u32 {
    fn encode_preserves(&self) -> molten_preserves_core::model::PackedValue {
        molten_preserves_core::model::PackedValue::from(u64::from(*self))
    }

    fn decode_preserves(value: &molten_preserves_core::model::PackedValue) -> Result<Self, super::CodecError> {
        let wide = u64::decode_preserves(value)?;
        Self::try_from(wide).map_err(|_| super::CodecError::IntegerOutOfRange)
    }

    impl_preserves_codec_wire_methods!();
}

impl PreservesCodec for i64 {
    fn encode_preserves(&self) -> molten_preserves_core::model::PackedValue {
        molten_preserves_core::model::PackedValue::from(*self)
    }

    fn decode_preserves(value: &molten_preserves_core::model::PackedValue) -> Result<Self, super::CodecError> {
        let molten_preserves_core::model::PackedValue::SignedInteger(integer) = value else {
            return Err(super::CodecError::TypeMismatch { expected: "i64" });
        };
        integer
            .to_i128()
            .and_then(|val| Self::try_from(val).ok())
            .ok_or(super::CodecError::IntegerOutOfRange)
    }

    impl_preserves_codec_wire_methods!();
}

impl PreservesCodec for alloc::string::String {
    fn encode_preserves(&self) -> molten_preserves_core::model::PackedValue {
        molten_preserves_core::model::PackedValue::String(self.clone())
    }

    fn decode_preserves(value: &molten_preserves_core::model::PackedValue) -> Result<Self, super::CodecError> {
        value.as_str().map(Self::from).ok_or(super::CodecError::TypeMismatch { expected: "string" })
    }

    impl_preserves_codec_wire_methods!();
}

impl PreservesCodec for alloc::vec::Vec<u8> {
    fn encode_preserves(&self) -> molten_preserves_core::model::PackedValue {
        molten_preserves_core::model::PackedValue::ByteString(self.clone())
    }

    fn decode_preserves(value: &molten_preserves_core::model::PackedValue) -> Result<Self, super::CodecError> {
        match value {
            molten_preserves_core::model::PackedValue::ByteString(bytes) => Ok(bytes.clone()),
            molten_preserves_core::model::PackedValue::Boolean(_)
            | molten_preserves_core::model::PackedValue::Double(_)
            | molten_preserves_core::model::PackedValue::SignedInteger(_)
            | molten_preserves_core::model::PackedValue::String(_)
            | molten_preserves_core::model::PackedValue::Symbol(_)
            | molten_preserves_core::model::PackedValue::Record(_)
            | molten_preserves_core::model::PackedValue::Sequence(_)
            | molten_preserves_core::model::PackedValue::Set(_)
            | molten_preserves_core::model::PackedValue::Dictionary(_)
            | molten_preserves_core::model::PackedValue::Embedded(_) => Err(super::CodecError::TypeMismatch {
                expected: "byte-string",
            }),
        }
    }

    impl_preserves_codec_wire_methods!();
}

impl PreservesCodec for molten_preserves_core::identity::ContentRef {
    fn encode_preserves(&self) -> molten_preserves_core::model::PackedValue {
        molten_preserves_core::model::PackedValue::string(self.as_str())
    }

    fn decode_preserves(value: &molten_preserves_core::model::PackedValue) -> Result<Self, super::CodecError> {
        let text = value.as_str().ok_or(super::CodecError::TypeMismatch {
            expected: "content-ref string",
        })?;
        Self::parse(text).map_err(super::CodecError::InvalidRef)
    }

    impl_preserves_codec_wire_methods!();
}

impl<T: PreservesCodec> PreservesCodec for Option<T> {
    fn encode_preserves(&self) -> molten_preserves_core::model::PackedValue {
        match self {
            None => molten_preserves_core::model::PackedValue::symbol_record("none", alloc::vec::Vec::new()),
            Some(inner) => {
                molten_preserves_core::model::PackedValue::symbol_record("some", alloc::vec![inner.encode_preserves()])
            }
        }
    }

    fn decode_preserves(value: &molten_preserves_core::model::PackedValue) -> Result<Self, super::CodecError> {
        if value.symbol_record_fields("none", 0).is_some() {
            return Ok(None);
        }
        let Some([inner]) = value.symbol_record_fields("some", 1) else {
            return Err(super::CodecError::InvalidRecord { label: "some|none" });
        };
        T::decode_preserves(inner).map(Some)
    }

    impl_preserves_codec_wire_methods!();
}

impl<T: PreservesCodec> PreservesCodec for alloc::vec::Vec<T> {
    fn encode_preserves(&self) -> molten_preserves_core::model::PackedValue {
        let mut items = alloc::vec::Vec::with_capacity(self.len());
        for entry in self {
            items.push(entry.encode_preserves());
        }
        molten_preserves_core::model::PackedValue::Sequence(items)
    }

    fn decode_preserves(value: &molten_preserves_core::model::PackedValue) -> Result<Self, super::CodecError> {
        let molten_preserves_core::model::PackedValue::Sequence(items) = value else {
            return Err(super::CodecError::TypeMismatch { expected: "sequence" });
        };
        let mut decoded = alloc::vec::Vec::with_capacity(items.len());
        for item in items {
            decoded.push(T::decode_preserves(item)?);
        }
        Ok(decoded)
    }

    impl_preserves_codec_wire_methods!();
}
