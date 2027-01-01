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
    let super::model::ToolchainCohort {
        wasmtime,
        wasm_tools,
        wasmparser,
        wit_bindgen,
        wasmtime_wasi,
        wasi_package,
    } = toolchain;
    molten_preserves_core::build::record("toolchain", alloc::vec![
        molten_preserves_core::build::record("wasmtime", alloc::vec![molten_preserves_core::build::string(wasmtime)]),
        molten_preserves_core::build::record("wasm-tools", alloc::vec![molten_preserves_core::build::string(
            wasm_tools
        )]),
        molten_preserves_core::build::record("wasmparser", alloc::vec![molten_preserves_core::build::string(
            wasmparser
        )]),
        molten_preserves_core::build::record("wit-bindgen", alloc::vec![molten_preserves_core::build::string(
            wit_bindgen
        )]),
        molten_preserves_core::build::record("wasmtime-wasi", alloc::vec![molten_preserves_core::build::string(
            wasmtime_wasi
        )]),
        molten_preserves_core::build::record("wasi-package", alloc::vec![molten_preserves_core::build::string(
            wasi_package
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
    let super::model::FeatureCohort {
        component_model,
        multi_value,
        bulk_memory,
        reference_types,
        simd,
        relaxed_simd,
        threads,
        tail_call,
        multi_memory,
        exceptions,
        gc,
        memory64,
        extended_const,
        function_references,
        custom_page_sizes,
        wide_arithmetic,
        component_async,
    } = *features;
    molten_preserves_core::build::record("features", alloc::vec![
        bool_field("component-model", component_model),
        bool_field("multi-value", multi_value),
        bool_field("bulk-memory", bulk_memory),
        bool_field("reference-types", reference_types),
        bool_field("simd", simd),
        bool_field("relaxed-simd", relaxed_simd),
        bool_field("threads", threads),
        bool_field("tail-call", tail_call),
        bool_field("multi-memory", multi_memory),
        bool_field("exceptions", exceptions),
        bool_field("gc", gc),
        bool_field("memory64", memory64),
        bool_field("extended-const", extended_const),
        bool_field("function-references", function_references),
        bool_field("custom-page-sizes", custom_page_sizes),
        bool_field("wide-arithmetic", wide_arithmetic),
        bool_field("component-async", component_async),
    ])
}

fn determinism_value(determinism: &super::model::DeterminismProfile) -> molten_preserves_core::model::PackedValue {
    let super::model::DeterminismProfile {
        fuel_interruption,
        nan_canonicalization,
        relaxed_simd_deterministic,
        memory_growth,
        table_growth,
        host_inputs,
    } = determinism;
    molten_preserves_core::build::record("determinism", alloc::vec![
        bool_field("fuel-interruption", *fuel_interruption),
        bool_field("nan-canonicalization", *nan_canonicalization),
        bool_field("relaxed-simd-deterministic", *relaxed_simd_deterministic),
        molten_preserves_core::build::record("memory-growth", alloc::vec![molten_preserves_core::build::string(
            memory_growth
        )]),
        molten_preserves_core::build::record("table-growth", alloc::vec![molten_preserves_core::build::string(
            table_growth
        )]),
        molten_preserves_core::build::record("host-inputs", alloc::vec![molten_preserves_core::build::string(
            host_inputs
        )]),
    ])
}

fn resources_value(resources: &super::model::ResourceLimits) -> molten_preserves_core::model::PackedValue {
    let super::model::ResourceLimits {
        fuel,
        max_component_bytes,
        max_wit_bytes,
        max_memory_bytes,
        max_table_elements,
        max_instances,
        max_memories,
        max_tables,
        max_stack_bytes,
        max_hostcall_bytes,
        max_result_bytes,
        max_concurrency,
        max_imports,
        max_exports,
    } = *resources;
    molten_preserves_core::build::record("resources", alloc::vec![
        u64_field("fuel", fuel),
        u64_field("max-component-bytes", max_component_bytes),
        u64_field("max-wit-bytes", max_wit_bytes),
        u64_field("max-memory-bytes", max_memory_bytes),
        u64_field("max-table-elements", max_table_elements),
        u64_field("max-instances", max_instances),
        u64_field("max-memories", max_memories),
        u64_field("max-tables", max_tables),
        u64_field("max-stack-bytes", max_stack_bytes),
        u64_field("max-hostcall-bytes", max_hostcall_bytes),
        u64_field("max-result-bytes", max_result_bytes),
        u64_field("max-concurrency", max_concurrency),
        u64_field("max-imports", max_imports),
        u64_field("max-exports", max_exports),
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
