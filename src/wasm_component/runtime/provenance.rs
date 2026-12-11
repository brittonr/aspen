//! Execution identity binds admission to the shared runtime source cohort, not just its inputs.

/// Canonical source identity of the compiled shared runtime dependency cohort.
/// This is linkage evidence, not execution, authority, or release approval.
// r[impl molten.wasm_component_adoption.consumers]
pub fn source_cohort() -> preserves::IOValue {
    crate::codec::record("hardened-wasmtime-runtime-source-v1", vec![
        crate::codec::string("hardened-wasmtime-shell.component"),
        crate::codec::string("rad://z3hRCegTsS8jpJVgxYfb9psEzxHpG/z6MksnXbFoE8zkCkGWhHc8zuxpnEUhrJHv2KECRV4GSv9gkx"),
        crate::codec::string("57c834dfd0da2f092e2cbbd0e48bb60b61e2d06e"),
        crate::codec::sequence(vec![
            crate::codec::string("hardened-wasmtime-runtime@0.1.0"),
            crate::codec::string("hardened-wasmtime-shell@0.1.0"),
        ]),
    ])
}

// r[impl molten.wasm_component_adoption.consumers]
pub(super) fn bind_configuration_ref(admission_ref: &str) -> super::super::model::Result<String> {
    let value = crate::codec::record("wasm-component-runtime-configuration-v2", vec![
        crate::codec::string(admission_ref),
        source_cohort(),
    ]);
    crate::codec::canonical_hash(&value)
        .map_err(|error| super::super::model::Denial::new(format!("runtime source binding failed: {error}")))
}
