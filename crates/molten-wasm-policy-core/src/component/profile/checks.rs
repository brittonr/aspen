//! Fail-closed validation of reviewed component runtime profiles and schema exports.

use alloc::string::ToString;

pub fn validate_runtime(profile: &crate::component::model::RuntimeProfile) -> crate::component::model::Result<()> {
    let mut blockers = alloc::vec::Vec::new();
    let is_base_profile = profile.profile_id == super::COMPONENT_PROFILE_ID;
    let is_time_sliced_profile = profile.profile_id == super::TIME_SLICED_PROFILE_ID;
    let is_effect_profile = profile.profile_id == super::HOST_PROFILE_ID;
    if let Err(denial) = crate::component::retired::reject_rpc_profile(&profile.profile_id) {
        blockers.extend(denial.blockers);
    } else if !is_base_profile && !is_time_sliced_profile && !is_effect_profile {
        blockers.push(alloc::format!("component profile id {} is not admitted", profile.profile_id));
    }
    blockers.extend(validate_slicing(profile, is_time_sliced_profile));
    if profile.evidence_scope != crate::component::model::EvidenceScope::Production {
        blockers.push("component profile evidence scope must be production".to_string());
    }
    blockers.extend(check_equal(FieldExpectation {
        label: "runtime strategy",
        actual: &profile.runtime_strategy,
        expected: super::COMPONENT_RUNTIME_STRATEGY,
    }));
    blockers.extend(validate_toolchain(profile));
    blockers.extend(validate_wit(profile));
    blockers.extend(validate_features(profile));
    blockers.extend(validate_determinism(profile));
    blockers.extend(validate_resources(profile));
    let is_imports_admitted = if is_effect_profile {
        profile.allowed_imports == [super::HOST_REQUEST_IMPORT]
    } else {
        profile.allowed_imports.is_empty()
    };
    if !is_imports_admitted || !profile.allowed_wasi_interfaces.is_empty() {
        blockers.push("component cohort differs from its closed no-WASI import set".to_string());
    }
    let expected_non_claims =
        super::COMPONENT_NON_CLAIMS.iter().map(|value| (*value).to_string()).collect::<alloc::vec::Vec<_>>();
    if profile.non_claims != expected_non_claims {
        blockers.push("component profile non-claims do not match the reviewed set".to_string());
    }
    if blockers.is_empty() {
        debug_assert!(is_imports_admitted);
        debug_assert!(profile.allowed_wasi_interfaces.is_empty());
        Ok(())
    } else {
        Err(crate::component::model::Denial::from_blockers(blockers))
    }
}

pub(super) fn validate_export(
    exported: &crate::component::model::ProfileExport,
) -> crate::component::model::Result<()> {
    let mut blockers = alloc::vec::Vec::new();
    blockers.extend(check_equal(FieldExpectation {
        label: "schema id",
        actual: &exported.schema_id,
        expected: super::COMPONENT_PROFILE_SCHEMA,
    }));
    if exported.schema_version != super::COMPONENT_PROFILE_SCHEMA_VERSION {
        blockers.push("component profile schema version is unsupported".to_string());
    }
    blockers.extend(check_equal(FieldExpectation {
        label: "source language",
        actual: &exported.source_language,
        expected: super::COMPONENT_PROFILE_SOURCE_LANGUAGE,
    }));
    if !blockers.is_empty() {
        return Err(crate::component::model::Denial::from_blockers(blockers));
    }
    debug_assert_eq!(exported.schema_id, super::COMPONENT_PROFILE_SCHEMA);
    debug_assert_eq!(exported.schema_version, super::COMPONENT_PROFILE_SCHEMA_VERSION);
    validate_runtime(&exported.profile)
}

// r[impl molten.wasm_component.execution_quantum]
fn validate_slicing(
    profile: &crate::component::model::RuntimeProfile,
    is_time_sliced: bool,
) -> alloc::vec::Vec<alloc::string::String> {
    let mut blockers = alloc::vec::Vec::new();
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
    if blockers.is_empty() {
        debug_assert_eq!(is_time_sliced, profile.slicing.is_some());
        if let Some(slicing) = profile.slicing {
            debug_assert!(slicing.total_budget_fuel >= slicing.quantum_fuel);
        }
    }
    blockers
}

fn validate_toolchain(profile: &crate::component::model::RuntimeProfile) -> alloc::vec::Vec<alloc::string::String> {
    [
        ("wasmtime", profile.toolchain.wasmtime.as_str(), super::COMPONENT_WASMTIME_VERSION),
        ("wasm-tools", profile.toolchain.wasm_tools.as_str(), super::COMPONENT_WASM_TOOLS_VERSION),
        ("wasmparser", profile.toolchain.wasmparser.as_str(), super::COMPONENT_WASMPARSER_VERSION),
        ("wit-bindgen", profile.toolchain.wit_bindgen.as_str(), super::COMPONENT_WIT_BINDGEN_VERSION),
        ("wasmtime-wasi", profile.toolchain.wasmtime_wasi.as_str(), super::COMPONENT_WASMTIME_WASI_VERSION),
        ("WASI package", profile.toolchain.wasi_package.as_str(), super::COMPONENT_WASI_PACKAGE_VERSION),
    ]
    .into_iter()
    .filter_map(|(label, actual, expected)| {
        check_equal(FieldExpectation {
            label,
            actual,
            expected,
        })
    })
    .collect()
}

fn validate_wit(profile: &crate::component::model::RuntimeProfile) -> alloc::vec::Vec<alloc::string::String> {
    let (package, world, reference) = if profile.profile_id == super::HOST_PROFILE_ID {
        (super::HOST_WIT_PACKAGE, super::HOST_WIT_WORLD, super::HOST_WIT_SOURCE_REF)
    } else {
        (super::COMPONENT_WIT_PACKAGE, super::COMPONENT_WIT_WORLD, super::COMPONENT_WIT_SOURCE_REF)
    };
    debug_assert!(!package.is_empty());
    debug_assert!(!world.is_empty());
    [
        ("WIT package", profile.wit.package.as_str(), package),
        ("WIT world", profile.wit.world.as_str(), world),
        ("WIT source ref", profile.wit.source_ref.as_str(), reference),
    ]
    .into_iter()
    .filter_map(|(label, actual, expected)| {
        check_equal(FieldExpectation {
            label,
            actual,
            expected,
        })
    })
    .collect()
}

fn validate_features(profile: &crate::component::model::RuntimeProfile) -> alloc::vec::Vec<alloc::string::String> {
    let mut blockers = alloc::vec::Vec::new();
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
    debug_assert_eq!(unsupported.len(), 12);
    debug_assert!(blockers.len() <= 2);
    blockers
}

fn validate_determinism(profile: &crate::component::model::RuntimeProfile) -> alloc::vec::Vec<alloc::string::String> {
    let mut blockers = alloc::vec::Vec::with_capacity(4);
    let determinism = &profile.determinism;
    if !(determinism.fuel_interruption && determinism.nan_canonicalization && determinism.relaxed_simd_deterministic) {
        blockers.push("component deterministic runtime controls are incomplete".to_string());
    }
    for (label, actual, expected) in [
        ("memory growth", determinism.memory_growth.as_str(), super::COMPONENT_FIXED_GROWTH),
        ("table growth", determinism.table_growth.as_str(), super::COMPONENT_FIXED_GROWTH),
        ("host inputs", determinism.host_inputs.as_str(), super::COMPONENT_RECORDED_HOST_INPUTS),
    ] {
        blockers.extend(check_equal(FieldExpectation {
            label,
            actual,
            expected,
        }));
    }
    blockers
}

fn validate_resources(profile: &crate::component::model::RuntimeProfile) -> alloc::vec::Vec<alloc::string::String> {
    [
        ("fuel", profile.resources.fuel, super::COMPONENT_FUEL_LIMIT),
        ("component bytes", profile.resources.max_component_bytes, super::COMPONENT_MAX_BYTES),
        ("WIT bytes", profile.resources.max_wit_bytes, super::COMPONENT_MAX_WIT_BYTES),
        ("memory bytes", profile.resources.max_memory_bytes, super::COMPONENT_MAX_MEMORY_BYTES),
        ("table elements", profile.resources.max_table_elements, super::COMPONENT_MAX_TABLE_ELEMENTS),
        ("instances", profile.resources.max_instances, super::COMPONENT_MAX_INSTANCES),
        ("memories", profile.resources.max_memories, super::COMPONENT_MAX_MEMORIES),
        ("tables", profile.resources.max_tables, super::COMPONENT_MAX_TABLES),
        ("stack bytes", profile.resources.max_stack_bytes, super::COMPONENT_MAX_STACK_BYTES),
        ("hostcall bytes", profile.resources.max_hostcall_bytes, super::COMPONENT_MAX_HOSTCALL_BYTES),
        ("result bytes", profile.resources.max_result_bytes, super::COMPONENT_MAX_RESULT_BYTES),
        ("concurrency", profile.resources.max_concurrency, super::COMPONENT_MAX_CONCURRENCY),
        ("imports", profile.resources.max_imports, super::COMPONENT_MAX_IMPORTS),
        ("exports", profile.resources.max_exports, super::COMPONENT_MAX_EXPORTS),
    ]
    .into_iter()
    .filter(|(_, actual, expected)| actual != expected)
    .map(|(label, _, _)| alloc::format!("component profile {label} limit is unsupported"))
    .collect()
}

struct FieldExpectation<'a> {
    label: &'a str,
    actual: &'a str,
    expected: &'a str,
}

fn check_equal(check: FieldExpectation<'_>) -> Option<alloc::string::String> {
    (check.actual != check.expected)
        .then(|| alloc::format!("component profile {} must be {}, got {}", check.label, check.expected, check.actual))
}
