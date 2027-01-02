//! Reviewed component runtime cohort: constants, profile identity, and fail-closed validation.
//!
//! The reviewed profile data arrives as a decoded [`ProfileExport`]; the shell embeds and decodes
//! the generated Nickel exports under `config/wasm-component-runtime/generated/`.

mod bounds;
mod checks;
mod cohort;
mod effects;
mod surface;

pub use checks::validate_runtime;

pub use self::bounds::*;
pub use self::cohort::*;
pub use self::effects::*;
pub use self::surface::*;

/// Admits one decoded profile export: schema header first, then the full runtime cohort.
// r[impl molten.wasm_component_adoption.patched_engine]
pub fn admit_export(exported: super::model::ProfileExport) -> super::model::Result<super::model::RuntimeProfile> {
    checks::validate_export(&exported)?;
    Ok(exported.profile)
}

/// Encodes `profile` into its canonical packed Preserves value without consulting `Debug` output.
// r[impl molten.evidence_gates.canonical_wasm_ref_and_tracey_sync]
pub fn canonical_value(profile: &super::model::RuntimeProfile) -> molten_preserves_core::model::PackedValue {
    let super::model::RuntimeProfile {
        profile_id,
        evidence_scope,
        runtime_strategy,
        toolchain,
        wit,
        features,
        determinism,
        resources,
        slicing,
        allowed_imports,
        allowed_wasi_interfaces,
        non_claims,
    } = profile;
    let mut imports = allowed_imports.clone();
    imports.sort();
    let mut wasi = allowed_wasi_interfaces.clone();
    wasi.sort();
    debug_assert_eq!(imports.len(), allowed_imports.len());
    debug_assert_eq!(wasi.len(), allowed_wasi_interfaces.len());
    molten_preserves_core::build::record(COMPONENT_PROFILE_RECORD_LABEL, alloc::vec![
        molten_preserves_core::build::record("profile-id", alloc::vec![molten_preserves_core::build::string(
            profile_id
        )]),
        molten_preserves_core::build::record("evidence-scope", alloc::vec![molten_preserves_core::build::string(
            evidence_scope.as_str()
        )]),
        molten_preserves_core::build::record("runtime-strategy", alloc::vec![molten_preserves_core::build::string(
            runtime_strategy
        )]),
        toolchain_value(toolchain),
        wit_value(wit),
        features_value(features),
        determinism_value(determinism),
        resources_value(resources),
        slicing_value(*slicing),
        molten_preserves_core::build::record("allowed-imports", alloc::vec![
            molten_preserves_core::build::refs_sequence(&imports)
        ]),
        molten_preserves_core::build::record("allowed-wasi-interfaces", alloc::vec![
            molten_preserves_core::build::refs_sequence(&wasi)
        ]),
        molten_preserves_core::build::record("non-claims", alloc::vec![molten_preserves_core::build::refs_sequence(
            non_claims
        )]),
    ])
}

/// Computes the domain-separated BLAKE3 identity over canonical packed Preserves bytes of
/// `profile`.
// r[impl molten.evidence_gates.canonical_wasm_ref_and_tracey_sync]
pub fn r#ref(profile: &super::model::RuntimeProfile) -> alloc::string::String {
    let value = canonical_value(profile);
    molten_preserves_core::identity::domain_value_ref(COMPONENT_PROFILE_REF_DOMAIN, &value).into_string()
}

fn toolchain_value(toolchain: &super::model::ToolchainCohort) -> molten_preserves_core::model::PackedValue {
    molten_preserves_core::build::record("toolchain", alloc::vec![
        molten_preserves_core::build::record("wasmtime", alloc::vec![molten_preserves_core::build::string(
            &toolchain.wasmtime
        )]),
        molten_preserves_core::build::record("wasm-tools", alloc::vec![molten_preserves_core::build::string(
            &toolchain.wasm_tools
        )]),
        molten_preserves_core::build::record("wasmparser", alloc::vec![molten_preserves_core::build::string(
            &toolchain.wasmparser
        )]),
        molten_preserves_core::build::record("wit-bindgen", alloc::vec![molten_preserves_core::build::string(
            &toolchain.wit_bindgen
        )]),
        molten_preserves_core::build::record("wasmtime-wasi", alloc::vec![molten_preserves_core::build::string(
            &toolchain.wasmtime_wasi
        )]),
        molten_preserves_core::build::record("wasi-package", alloc::vec![molten_preserves_core::build::string(
            &toolchain.wasi_package
        )]),
    ])
}

fn wit_value(wit: &super::model::WitCohort) -> molten_preserves_core::model::PackedValue {
    let super::model::WitCohort {
        package,
        world,
        source_ref,
    } = wit;
    molten_preserves_core::build::record("wit", alloc::vec![
        molten_preserves_core::build::record("package", alloc::vec![molten_preserves_core::build::string(package)]),
        molten_preserves_core::build::record("world", alloc::vec![molten_preserves_core::build::string(world)]),
        molten_preserves_core::build::record("source-ref", alloc::vec![molten_preserves_core::build::string(
            source_ref
        )]),
    ])
}

fn features_value(features: &super::model::FeatureCohort) -> molten_preserves_core::model::PackedValue {
    molten_preserves_core::build::record("features", alloc::vec![
        bool_field("component-model", features.component_model),
        bool_field("multi-value", features.multi_value),
        bool_field("bulk-memory", features.bulk_memory),
        bool_field("reference-types", features.reference_types),
        bool_field("simd", features.simd),
        bool_field("relaxed-simd", features.relaxed_simd),
        bool_field("threads", features.threads),
        bool_field("tail-call", features.tail_call),
        bool_field("multi-memory", features.multi_memory),
        bool_field("exceptions", features.exceptions),
        bool_field("gc", features.gc),
        bool_field("memory64", features.memory64),
        bool_field("extended-const", features.extended_const),
        bool_field("function-references", features.function_references),
        bool_field("custom-page-sizes", features.custom_page_sizes),
        bool_field("wide-arithmetic", features.wide_arithmetic),
        bool_field("component-async", features.component_async),
    ])
}

fn determinism_value(determinism: &super::model::DeterminismProfile) -> molten_preserves_core::model::PackedValue {
    molten_preserves_core::build::record("determinism", alloc::vec![
        bool_field("fuel-interruption", determinism.fuel_interruption),
        bool_field("nan-canonicalization", determinism.nan_canonicalization),
        bool_field("relaxed-simd-deterministic", determinism.relaxed_simd_deterministic),
        molten_preserves_core::build::record("memory-growth", alloc::vec![molten_preserves_core::build::string(
            &determinism.memory_growth
        )]),
        molten_preserves_core::build::record("table-growth", alloc::vec![molten_preserves_core::build::string(
            &determinism.table_growth
        )]),
        molten_preserves_core::build::record("host-inputs", alloc::vec![molten_preserves_core::build::string(
            &determinism.host_inputs
        )]),
    ])
}

fn resources_value(resources: &super::model::ResourceLimits) -> molten_preserves_core::model::PackedValue {
    molten_preserves_core::build::record("resources", alloc::vec![
        u64_field("fuel", resources.fuel),
        u64_field("max-component-bytes", resources.max_component_bytes),
        u64_field("max-wit-bytes", resources.max_wit_bytes),
        u64_field("max-memory-bytes", resources.max_memory_bytes),
        u64_field("max-table-elements", resources.max_table_elements),
        u64_field("max-instances", resources.max_instances),
        u64_field("max-memories", resources.max_memories),
        u64_field("max-tables", resources.max_tables),
        u64_field("max-stack-bytes", resources.max_stack_bytes),
        u64_field("max-hostcall-bytes", resources.max_hostcall_bytes),
        u64_field("max-result-bytes", resources.max_result_bytes),
        u64_field("max-concurrency", resources.max_concurrency),
        u64_field("max-imports", resources.max_imports),
        u64_field("max-exports", resources.max_exports),
    ])
}

fn slicing_value(slicing: Option<super::model::SlicingProfile>) -> molten_preserves_core::model::PackedValue {
    let inner = match slicing {
        None => {
            molten_preserves_core::build::record(molten_preserves_core::identity::NONE_LABEL, alloc::vec::Vec::new())
        }
        Some(super::model::SlicingProfile {
            quantum_fuel,
            total_budget_fuel,
        }) => molten_preserves_core::build::record(molten_preserves_core::identity::SOME_LABEL, alloc::vec![
            molten_preserves_core::build::record("slicing-profile", alloc::vec![
                u64_field("quantum-fuel", quantum_fuel),
                u64_field("total-budget-fuel", total_budget_fuel),
            ]),
        ]),
    };
    molten_preserves_core::build::record("slicing", alloc::vec![inner])
}

fn bool_field(label: &str, value: bool) -> molten_preserves_core::model::PackedValue {
    molten_preserves_core::build::record(label, alloc::vec![molten_preserves_core::build::bool_value(
        molten_preserves_core::build::BooleanAtom::from(value)
    )])
}

fn u64_field(label: &str, value: u64) -> molten_preserves_core::model::PackedValue {
    molten_preserves_core::build::record(label, alloc::vec![molten_preserves_core::build::u64_value(value)])
}
