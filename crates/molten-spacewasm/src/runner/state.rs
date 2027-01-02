/// Selected final-state projection: actual guest memory bytes and typed global bits.
/// It is captured before cleanup, never reconstructed from a receipt or zero-filled.
pub(super) fn identity(store: &mut ::spacewasm::Store) -> Result<String, super::super::continuation::Failure> {
    if store.modules().len() != 1 {
        return Err(super::super::continuation::Failure::Proof("terminal-module-state-unavailable".into()));
    }
    let memory = store.get_memory(::spacewasm::ModuleRef(0));
    let byte_len = usize::try_from(memory.size())
        .ok()
        .and_then(|pages| pages.checked_mul(65536))
        .ok_or_else(|| super::super::continuation::Failure::Proof("terminal-memory-state-unavailable".into()))?;
    let bytes = memory
        .load(0, byte_len)
        .map_err(|_| super::super::continuation::Failure::Proof("terminal-memory-state-unavailable".into()))?;
    debug_assert_eq!(bytes.len(), byte_len);
    let memory_ref = molten_preserves_shell::content_ref_from_bytes(bytes);
    let globals = store.modules()[0]
        .globals
        .iter()
        .map(|global| {
            let (kind, bits) = match global.type_.ty {
                ::spacewasm::ValType::I32 => ("i32", u64::from(global.value.read_32())),
                ::spacewasm::ValType::I64 => ("i64", global.value.read_64()),
                ::spacewasm::ValType::F32 => ("f32", u64::from(global.value.read_32())),
                ::spacewasm::ValType::F64 => ("f64", global.value.read_64()),
            };
            molten_preserves_shell::record("global", vec![
                molten_preserves_shell::string(kind),
                molten_preserves_shell::bool_value(molten_preserves_shell::BooleanAtom::from(global.type_.mutable)),
                molten_preserves_shell::u64_value(bits),
            ])
        })
        .collect();
    let value = molten_preserves_shell::record("spacewasm-final-state-v1", vec![
        molten_preserves_shell::string(memory_ref),
        molten_preserves_shell::sequence(globals),
    ]);
    debug_assert_eq!(store.modules().len(), 1);
    molten_preserves_shell::canonical_hash(&value)
        .map_err(|_| super::super::continuation::Failure::Proof("terminal-state-identity".into()))
}
