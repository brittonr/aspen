//! Reviewed component runtime cohort: constants, profile identity, and fail-closed validation.
//!
//! The reviewed profile data arrives as a decoded [`ProfileExport`]; the shell embeds and decodes
//! the generated Nickel exports under `config/wasm-component-runtime/generated/`.

use alloc::string::ToString;

pub const COMPONENT_PROFILE_SCHEMA: &str = "molten.wasm-component-profile.v1";
pub const COMPONENT_PROFILE_SCHEMA_VERSION: u32 = 1;
pub const COMPONENT_PROFILE_SOURCE_LANGUAGE: &str = "nickel";
pub const COMPONENT_PROFILE_ID: &str = "molten.wasm.component.v1";
pub const TIME_SLICED_PROFILE_ID: &str = "molten.wasm.component.time-sliced.v1";
pub const COMPONENT_RUNTIME_STRATEGY: &str = "portable-component";
pub const COMPONENT_WASMTIME_VERSION: &str = "49.0.5";
pub const COMPONENT_WASM_TOOLS_VERSION: &str = "1.240.0";
pub const COMPONENT_WASMPARSER_VERSION: &str = "0.240.0";
pub const COMPONENT_WIT_BINDGEN_VERSION: &str = "0.46.0";
pub const COMPONENT_WASMTIME_WASI_VERSION: &str = "49.0.5";
pub const COMPONENT_WASI_PACKAGE_VERSION: &str = "0.2.6";
pub const COMPONENT_WIT_PACKAGE: &str = "molten:component-runtime@1.0.0";
pub const COMPONENT_WIT_WORLD: &str = "actor";
pub const COMPONENT_WIT_SOURCE_REF: &str = "blake3:83be349bb27975ada30dbe60817c5404df7862babdf02ae229b399886e76d5e8";
pub const COMPONENT_FUEL_LIMIT: u64 = 100_000;
pub const COMPONENT_MAX_BYTES: u64 = 4_194_304;
pub const COMPONENT_MAX_WIT_BYTES: u64 = 65_536;
pub const COMPONENT_MAX_MEMORY_BYTES: u64 = 16_777_216;
pub const COMPONENT_MAX_TABLE_ELEMENTS: u64 = 1_024;
pub const COMPONENT_MAX_INSTANCES: u64 = 16;
pub const COMPONENT_MAX_MEMORIES: u64 = 4;
pub const COMPONENT_MAX_TABLES: u64 = 4;
pub const COMPONENT_MAX_STACK_BYTES: u64 = 524_288;
pub const COMPONENT_MAX_HOSTCALL_BYTES: u64 = 65_536;
pub const COMPONENT_MAX_RESULT_BYTES: u64 = 65_536;
pub const COMPONENT_MAX_CONCURRENCY: u64 = 1;
pub const COMPONENT_MAX_IMPORTS: u64 = 128;
pub const COMPONENT_MAX_EXPORTS: u64 = 128;
pub const COMPONENT_FIXED_GROWTH: &str = "fixed";
pub const COMPONENT_RECORDED_HOST_INPUTS: &str = "recorded-effects-only";

/// The closed no-WASI effect-request cohort; the carrier codec and host stay in the shell.
pub const HOST_PROFILE_ID: &str = "molten.wasm.component.effects.v1";
pub const HOST_WIT_PACKAGE: &str = "molten:component-effects@1.0.0";
pub const HOST_WIT_WORLD: &str = "actor-effects";
pub const HOST_WIT_SOURCE_REF: &str = "blake3:9478f7ddd9380bcbe898f2101d615674067e0f167ddc6f0fc345553751b5eaa2";
pub const HOST_REQUEST_IMPORT: &str = "effect-request";

pub const COMPONENT_NON_CLAIMS: &[&str] = &[
    "not-behavioral-correctness",
    "not-semantic-equivalence",
    "not-authority",
    "not-release-eligibility",
    "not-whole-system-safety",
    "not-build-trust-transfer",
];

pub const COMPONENT_PROFILE_REF_DOMAIN: &str = "molten.wasm-component-profile-ref.v2";
pub const COMPONENT_PROFILE_RECORD_LABEL: &str = "wasm-component-runtime-profile-v2";

/// Admits one decoded profile export: schema header first, then the full runtime cohort.
// r[impl molten.wasm_component_adoption.patched_engine]
pub fn admit_export(exported: super::model::ProfileExport) -> super::model::Result<super::model::RuntimeProfile> {
    validate_export(&exported)?;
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
    molten_preserves_core::build::record(label, alloc::vec![molten_preserves_core::build::bool_value(value)])
}

fn u64_field(label: &str, value: u64) -> molten_preserves_core::model::PackedValue {
    molten_preserves_core::build::record(label, alloc::vec![molten_preserves_core::build::u64_value(value)])
}

pub fn validate_runtime(profile: &super::model::RuntimeProfile) -> super::model::Result<()> {
    let mut blockers = alloc::vec::Vec::new();
    let is_base_profile = profile.profile_id == COMPONENT_PROFILE_ID;
    let is_time_sliced_profile = profile.profile_id == TIME_SLICED_PROFILE_ID;
    let is_effect_profile = profile.profile_id == HOST_PROFILE_ID;
    if let Err(denial) = super::retired::reject_rpc_profile(&profile.profile_id) {
        blockers.extend(denial.blockers);
    } else if !is_base_profile && !is_time_sliced_profile && !is_effect_profile {
        blockers.push(alloc::format!("component profile id {} is not admitted", profile.profile_id));
    }
    validate_slicing(profile, is_time_sliced_profile, &mut blockers);
    if profile.evidence_scope != super::model::EvidenceScope::Production {
        blockers.push("component profile evidence scope must be production".to_string());
    }
    require_equal(&mut blockers, "runtime strategy", &profile.runtime_strategy, COMPONENT_RUNTIME_STRATEGY);
    validate_toolchain(profile, &mut blockers);
    validate_wit(profile, &mut blockers);
    validate_features(profile, &mut blockers);
    validate_determinism(profile, &mut blockers);
    validate_resources(profile, &mut blockers);
    let is_imports_admitted = if is_effect_profile {
        profile.allowed_imports == [HOST_REQUEST_IMPORT]
    } else {
        profile.allowed_imports.is_empty()
    };
    if !is_imports_admitted || !profile.allowed_wasi_interfaces.is_empty() {
        blockers.push("component cohort differs from its closed no-WASI import set".to_string());
    }
    let expected_non_claims =
        COMPONENT_NON_CLAIMS.iter().map(|value| (*value).to_string()).collect::<alloc::vec::Vec<_>>();
    if profile.non_claims != expected_non_claims {
        blockers.push("component profile non-claims do not match the reviewed set".to_string());
    }
    if blockers.is_empty() {
        Ok(())
    } else {
        Err(super::model::Denial::from_blockers(blockers))
    }
}

// r[impl molten.wasm_component.execution_quantum]
fn validate_slicing(
    profile: &super::model::RuntimeProfile,
    is_time_sliced: bool,
    blockers: &mut impl crate::refs::VecSink<alloc::string::String>,
) {
    match (is_time_sliced, profile.slicing) {
        (true, Some(slicing)) => {
            if slicing.quantum_fuel == 0 {
                blockers.push("the time-sliced profile must bind a positive scheduling quantum".to_string());
            }
            if slicing.total_budget_fuel == 0 {
                blockers.push("the time-sliced profile must bind a positive total execution budget".to_string());
            }
            if slicing.quantum_fuel > 0
                && slicing.total_budget_fuel > 0
                && slicing.total_budget_fuel < slicing.quantum_fuel
            {
                blockers.push("the time-sliced total execution budget must cover at least one quantum".to_string());
            }
        }
        (true, None) => {
            blockers.push(
                "the time-sliced profile must bind a scheduling quantum and a total execution budget".to_string(),
            );
        }
        (false, Some(_)) => {
            blockers.push("the synchronous component profile must not bind a slicing profile".to_string());
        }
        (false, None) => {}
    }
}

fn validate_export(exported: &super::model::ProfileExport) -> super::model::Result<()> {
    let mut blockers = alloc::vec::Vec::new();
    require_equal(&mut blockers, "schema id", &exported.schema_id, COMPONENT_PROFILE_SCHEMA);
    if exported.schema_version != COMPONENT_PROFILE_SCHEMA_VERSION {
        blockers.push("component profile schema version is unsupported".to_string());
    }
    require_equal(&mut blockers, "source language", &exported.source_language, COMPONENT_PROFILE_SOURCE_LANGUAGE);
    if !blockers.is_empty() {
        return Err(super::model::Denial::from_blockers(blockers));
    }
    validate_runtime(&exported.profile)
}

fn validate_toolchain(
    profile: &super::model::RuntimeProfile,
    blockers: &mut impl crate::refs::VecSink<alloc::string::String>,
) {
    for (label, actual, expected) in [
        ("wasmtime", profile.toolchain.wasmtime.as_str(), COMPONENT_WASMTIME_VERSION),
        ("wasm-tools", profile.toolchain.wasm_tools.as_str(), COMPONENT_WASM_TOOLS_VERSION),
        ("wasmparser", profile.toolchain.wasmparser.as_str(), COMPONENT_WASMPARSER_VERSION),
        ("wit-bindgen", profile.toolchain.wit_bindgen.as_str(), COMPONENT_WIT_BINDGEN_VERSION),
        ("wasmtime-wasi", profile.toolchain.wasmtime_wasi.as_str(), COMPONENT_WASMTIME_WASI_VERSION),
        ("WASI package", profile.toolchain.wasi_package.as_str(), COMPONENT_WASI_PACKAGE_VERSION),
    ] {
        require_equal(blockers, label, actual, expected);
    }
}

fn validate_wit(
    profile: &super::model::RuntimeProfile,
    blockers: &mut impl crate::refs::VecSink<alloc::string::String>,
) {
    let (package, world, reference) = if profile.profile_id == HOST_PROFILE_ID {
        (HOST_WIT_PACKAGE, HOST_WIT_WORLD, HOST_WIT_SOURCE_REF)
    } else {
        (COMPONENT_WIT_PACKAGE, COMPONENT_WIT_WORLD, COMPONENT_WIT_SOURCE_REF)
    };
    require_equal(blockers, "WIT package", &profile.wit.package, package);
    require_equal(blockers, "WIT world", &profile.wit.world, world);
    require_equal(blockers, "WIT source ref", &profile.wit.source_ref, reference);
}

fn validate_features(
    profile: &super::model::RuntimeProfile,
    blockers: &mut impl crate::refs::VecSink<alloc::string::String>,
) {
    let features = &profile.features;
    if !(features.component_model
        && features.multi_value
        && features.bulk_memory
        && features.reference_types
        && features.simd)
    {
        blockers.push("component profile omits a required Wasm feature".to_string());
    }
    let unsupported = [
        features.relaxed_simd,
        features.threads,
        features.tail_call,
        features.multi_memory,
        features.exceptions,
        features.gc,
        features.memory64,
        features.extended_const,
        features.function_references,
        features.custom_page_sizes,
        features.wide_arithmetic,
        features.component_async,
    ];
    if unsupported.into_iter().any(|enabled| enabled) {
        blockers.push("component profile enables an unsupported Wasm feature".to_string());
    }
}

fn validate_determinism(
    profile: &super::model::RuntimeProfile,
    blockers: &mut impl crate::refs::VecSink<alloc::string::String>,
) {
    let determinism = &profile.determinism;
    if !(determinism.fuel_interruption && determinism.nan_canonicalization && determinism.relaxed_simd_deterministic) {
        blockers.push("component deterministic runtime controls are incomplete".to_string());
    }
    require_equal(blockers, "memory growth", &determinism.memory_growth, COMPONENT_FIXED_GROWTH);
    require_equal(blockers, "table growth", &determinism.table_growth, COMPONENT_FIXED_GROWTH);
    require_equal(blockers, "host inputs", &determinism.host_inputs, COMPONENT_RECORDED_HOST_INPUTS);
}

fn validate_resources(
    profile: &super::model::RuntimeProfile,
    blockers: &mut impl crate::refs::VecSink<alloc::string::String>,
) {
    let actual = &profile.resources;
    let expected = [
        ("fuel", actual.fuel, COMPONENT_FUEL_LIMIT),
        ("component bytes", actual.max_component_bytes, COMPONENT_MAX_BYTES),
        ("WIT bytes", actual.max_wit_bytes, COMPONENT_MAX_WIT_BYTES),
        ("memory bytes", actual.max_memory_bytes, COMPONENT_MAX_MEMORY_BYTES),
        ("table elements", actual.max_table_elements, COMPONENT_MAX_TABLE_ELEMENTS),
        ("instances", actual.max_instances, COMPONENT_MAX_INSTANCES),
        ("memories", actual.max_memories, COMPONENT_MAX_MEMORIES),
        ("tables", actual.max_tables, COMPONENT_MAX_TABLES),
        ("stack bytes", actual.max_stack_bytes, COMPONENT_MAX_STACK_BYTES),
        ("hostcall bytes", actual.max_hostcall_bytes, COMPONENT_MAX_HOSTCALL_BYTES),
        ("result bytes", actual.max_result_bytes, COMPONENT_MAX_RESULT_BYTES),
        ("concurrency", actual.max_concurrency, COMPONENT_MAX_CONCURRENCY),
        ("imports", actual.max_imports, COMPONENT_MAX_IMPORTS),
        ("exports", actual.max_exports, COMPONENT_MAX_EXPORTS),
    ];
    for (label, actual, expected) in expected {
        if actual != expected {
            blockers.push(alloc::format!("component profile {label} limit is unsupported"));
        }
    }
}

fn require_equal(
    blockers: &mut impl crate::refs::VecSink<alloc::string::String>,
    label: &str,
    actual: &str,
    expected: &str,
) {
    if actual != expected {
        blockers.push(alloc::format!("component profile {label} must be {expected}, got {actual}"));
    }
}
