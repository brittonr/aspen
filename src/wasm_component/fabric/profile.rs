//! Embedded Nickel profile decoding, inactive `effects.v1` contract verification, and hardened
//! Wasmtime 49 engine construction for `molten.wasm.component.fabric.v1`.
// r[impl molten.wasm_component.admitted_fabric_effect_world]
// r[impl molten.system_extension.fabric_component_execution]

const FABRIC_PROFILE_EXPORT_JSON: &str =
    include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/config/wasm-component-runtime/generated/fabric-profile.json"));

const EFFECTS_V1_CONTRACT_JSON: &str =
    include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/config/wasm-component-runtime/generated/effect-contract.json"));

/// Decodes and validates the reviewed `molten.wasm.component.fabric.v1` Nickel profile export.
pub fn supported() -> molten_wasm_policy_core::fabric::Result<molten_wasm_policy_core::fabric::profile::Runtime> {
    let exported: molten_wasm_policy_core::fabric::profile::Export = serde_json::from_str(FABRIC_PROFILE_EXPORT_JSON)
        .map_err(|error| {
        molten_wasm_policy_core::fabric::Denial::new(
            molten_wasm_policy_core::fabric::DenialClass::InvalidProfile,
            format!("fabric profile JSON decode failed: {error}"),
        )
    })?;
    molten_wasm_policy_core::fabric::profile::validate_export(&exported)?;
    Ok(exported.profile)
}

/// Verifies that `molten.wasm.component.effects.v1` remains contract-only
/// (`execution_admitted = false`) and WASI-free.
pub fn verify_effects_v1_inactive() -> molten_wasm_policy_core::fabric::Result<()> {
    let snapshot: molten_wasm_policy_core::fabric::profile::EffectsV1Snapshot =
        serde_json::from_str(EFFECTS_V1_CONTRACT_JSON).map_err(|error| {
            molten_wasm_policy_core::fabric::Denial::new(
                molten_wasm_policy_core::fabric::DenialClass::InvalidProfile,
                format!("effects.v1 contract snapshot decode failed: {error}"),
            )
        })?;
    molten_wasm_policy_core::fabric::profile::validate_effects_v1_inactive(&snapshot)
}

/// Returns the reviewed measured execution limits for a `molten.wasm.component.fabric.v1` tier.
pub const fn tier_limits(
    tier: molten_wasm_policy_core::fabric::budget::Tier,
) -> molten_wasm_policy_core::fabric::budget::Limits {
    tier.limits()
}

/// Computes the deterministic canonical BLAKE3 profile identity for a validated Fabric profile.
pub fn r#ref(
    profile: &molten_wasm_policy_core::fabric::profile::Runtime,
) -> molten_wasm_policy_core::fabric::Result<String> {
    molten_wasm_policy_core::fabric::profile::validate_runtime(profile)?;
    let bytes = serde_json::to_vec(profile).map_err(|error| {
        molten_wasm_policy_core::fabric::Denial::new(
            molten_wasm_policy_core::fabric::DenialClass::InvalidProfile,
            format!("fabric profile serialization failed: {error}"),
        )
    })?;
    Ok(molten_preserves_core::identity::ContentRef::of_bytes(&bytes).into_string())
}

/// Builds a hardened Wasmtime 49 engine admitted strictly against the reviewed feature cohort and
/// determinism policy for `molten.wasm.component.fabric.v1`.
pub fn build_wasmtime_engine(
    profile: &molten_wasm_policy_core::fabric::profile::Runtime,
) -> molten_wasm_policy_core::fabric::Result<wasmtime::Engine> {
    molten_wasm_policy_core::fabric::profile::validate_runtime(profile)?;
    admit_feature_cohort(profile)?;
    let config = build_config(profile)?;
    wasmtime::Engine::new(&config).map_err(|error| {
        molten_wasm_policy_core::fabric::Denial::new(
            molten_wasm_policy_core::fabric::DenialClass::InvalidProfile,
            format!("wasmtime 49 engine construction failed: {error}"),
        )
    })
}

fn admit_feature_cohort(
    profile: &molten_wasm_policy_core::fabric::profile::Runtime,
) -> molten_wasm_policy_core::fabric::Result<()> {
    let features = &profile.features;
    let determinism = &profile.determinism;
    let _admitted = hardened_wasmtime_runtime::feature::policy::admit(
        hardened_wasmtime_runtime::feature::policy::WasmtimeFeatures {
            bulk_memory: features.bulk_memory,
            component_model: features.component_model,
            multi_value: features.multi_value,
            reference_types: features.reference_types,
            simd: features.simd,
            tail_call: features.tail_call,
            wide_arithmetic: features.wide_arithmetic,
            memory64: features.memory64,
            multi_memory: features.multi_memory,
            threads: features.threads,
            gc: features.gc,
            exceptions: features.exceptions,
            relaxed_simd: features.relaxed_simd,
            custom_page_sizes: features.custom_page_sizes,
            extended_const: features.extended_const,
            function_references: features.function_references,
            component_async: features.component_async,
        },
        hardened_wasmtime_runtime::feature::policy::Determinism {
            fuel_interruption: determinism.fuel_interruption,
            nan_canonicalization: determinism.nan_canonicalization,
            relaxed_simd_deterministic: determinism.relaxed_simd_deterministic,
            memory_growth_fixed: determinism.memory_growth == "fixed",
            table_growth_fixed: determinism.table_growth == "fixed",
        },
    )
    .map_err(|error| {
        molten_wasm_policy_core::fabric::Denial::new(
            molten_wasm_policy_core::fabric::DenialClass::InvalidProfile,
            format!("hardened Wasmtime feature admission denied: {error:?}"),
        )
    })?;
    debug_assert!(features.component_model);
    debug_assert!(determinism.fuel_interruption);
    Ok(())
}

fn build_config(
    profile: &molten_wasm_policy_core::fabric::profile::Runtime,
) -> molten_wasm_policy_core::fabric::Result<wasmtime::Config> {
    let features = &profile.features;
    let mut config = wasmtime::Config::new();
    config.strategy(wasmtime::Strategy::Cranelift);
    config.consume_fuel(true);
    config.epoch_interruption(true);
    config.cranelift_nan_canonicalization(profile.determinism.nan_canonicalization);
    config.wasm_component_model(features.component_model);
    config.wasm_component_model_async(features.component_async);
    config.wasm_bulk_memory(features.bulk_memory);
    config.wasm_multi_value(features.multi_value);
    config.wasm_reference_types(features.reference_types);
    config.wasm_simd(features.simd);
    config.wasm_tail_call(features.tail_call);
    config.wasm_wide_arithmetic(features.wide_arithmetic);
    config.wasm_memory64(features.memory64);
    config.wasm_multi_memory(features.multi_memory);
    config.wasm_threads(features.threads);
    config.wasm_gc(features.gc);
    config.wasm_exceptions(features.exceptions);
    config.wasm_relaxed_simd(features.relaxed_simd);
    config.wasm_custom_page_sizes(features.custom_page_sizes);
    config.wasm_extended_const(features.extended_const);
    config.wasm_function_references(features.function_references);
    let stack_bytes = usize::try_from(profile.base_resources.max_stack_bytes).map_err(|_| {
        molten_wasm_policy_core::fabric::Denial::new(
            molten_wasm_policy_core::fabric::DenialClass::InvalidBudget,
            "max_stack_bytes exceeds host stack bound",
        )
    })?;
    config.max_wasm_stack(stack_bytes);
    debug_assert!(stack_bytes > 0);
    debug_assert!(features.component_model);
    Ok(config)
}
