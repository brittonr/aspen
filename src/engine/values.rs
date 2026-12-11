//! The `IOValue` bridge for kernel runtime values: shells that hold `preserves::IOValue` build and
//! read `RuntimeValue`s through these two conversions.

type IoValue = preserves::IOValue;
type Result<T> = crate::failures::Result<T>;
type RuntimeValue = molten_dataspace_core::datum::RuntimeValue;

/// The runtime value of an `IOValue`, without annotations: its canonical bytes and ref are the
/// ones the rail computes for the same value.
pub fn runtime_value(value: &IoValue) -> Result<RuntimeValue> {
    Ok(RuntimeValue::new(crate::codec::packed_from_iovalue(value)?))
}

/// The `IOValue` of a runtime value.
pub fn runtime_value_iovalue(value: &RuntimeValue) -> Result<IoValue> {
    crate::codec::iovalue_from_packed(value.as_packed())
}

#[cfg(test)]
mod tests {
    // r[verify molten.runtime_spine.no_std_dataspace_and_service_fsm_kernels]
    #[test]
    fn the_iovalue_bridge_keeps_the_rail_identity() {
        let source = crate::codec::record("demo", vec![
            crate::codec::string("text"),
            crate::codec::u64_value(7),
            crate::codec::sequence(vec![crate::codec::bool_value(true)]),
        ]);
        let value = super::runtime_value(&source).expect("runtime value");
        let rail_bytes = crate::codec::canonical_bytes(&source).expect("rail bytes");
        assert_eq!(value.canonical_bytes(), rail_bytes.as_slice());
        assert_eq!(value.value_ref(), crate::codec::canonical_hash(&source).expect("rail ref"));
        assert_eq!(super::runtime_value_iovalue(&value).expect("iovalue"), source);
        let other = super::runtime_value(&crate::codec::string("text")).expect("other");
        assert_ne!(other, value);
    }
}
