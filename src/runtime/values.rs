//! The `IOValue` bridge for kernel runtime values: shells that hold `preserves::IOValue` build and
//! read `RuntimeValue`s through these two conversions.

type IoValue = preserves::IOValue;
type Result<T> = crate::error::Result<T>;
type RuntimeValue = molten_dataspace_core::value::RuntimeValue;

/// The runtime value of an `IOValue`, without annotations: its canonical bytes and ref are the
/// ones the rail computes for the same value.
pub fn runtime_value(value: &IoValue) -> Result<RuntimeValue> {
    Ok(RuntimeValue::new(crate::preserves_rail::packed_from_iovalue(value)?))
}

/// The `IOValue` of a runtime value.
pub fn runtime_value_iovalue(value: &RuntimeValue) -> Result<IoValue> {
    crate::preserves_rail::iovalue_from_packed(value.as_packed())
}

#[cfg(test)]
mod tests {
    // r[verify molten.runtime_spine.no_std_dataspace_and_service_fsm_kernels]
    #[test]
    fn the_iovalue_bridge_keeps_the_rail_identity() {
        let source = crate::preserves_rail::record("demo", vec![
            crate::preserves_rail::string("text"),
            crate::preserves_rail::u64_value(7),
            crate::preserves_rail::sequence(vec![crate::preserves_rail::bool_value(true)]),
        ]);
        let value = super::runtime_value(&source).expect("runtime value");
        let rail_bytes = crate::preserves_rail::canonical_bytes(&source).expect("rail bytes");
        assert_eq!(value.canonical_bytes(), rail_bytes.as_slice());
        assert_eq!(value.value_ref(), crate::preserves_rail::canonical_hash(&source).expect("rail ref"));
        assert_eq!(super::runtime_value_iovalue(&value).expect("iovalue"), source);
        let other = super::runtime_value(&crate::preserves_rail::string("text")).expect("other");
        assert_ne!(other, value);
    }
}
