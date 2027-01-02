//! Fail-closed Mantle bundle and no-WASI import surface admission for
//! `molten.wasm.component.fabric.v1` components.
// r[impl molten.wasm_component.admitted_fabric_effect_world]
// r[impl molten.system_extension.fabric_component_execution]

const WASM_PAGE_BYTES: u64 = 65_536;
const MAX_SURFACE_ITEMS: usize = 128;

/// Artifact input presented to `molten.wasm.component.fabric.v1` admission.
/// Loose non-Mantle bytes are always denied fail-closed.
#[derive(Clone, Copy, Debug)]
#[octet::sealed_enum]
pub enum ArtifactSource<'a> {
    Mantle {
        bundle: &'a super::super::evidence::MantleBundle,
        envelope: &'a super::super::evidence::AdmissionEnvelope,
        component_bytes: &'a [u8],
        wit_bytes: &'a [u8],
    },
    LooseBytes {
        component_bytes: &'a [u8],
    },
}

/// Verified Fabric component admission proof ready for Wasmtime 49 instantiation.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AdmittedArtifact {
    pub component_ref: String,
    pub wit_ref: String,
    pub bundle_ref: String,
    pub imports: Vec<String>,
    pub exports: Vec<String>,
    pub memory_bytes: u64,
}

/// Admits a Mantle-materialized `aspen:fabric@1.0.0` component before compilation or
/// instantiation, denying loose bytes, ambient WASI imports, and undeclared imports fail-closed.
pub fn admit_artifact(
    profile: &molten_wasm_policy_core::fabric::profile::Runtime,
    source: ArtifactSource<'_>,
) -> molten_wasm_policy_core::fabric::Result<AdmittedArtifact> {
    molten_wasm_policy_core::fabric::profile::validate_runtime(profile)?;
    let (bundle, envelope, component_bytes, wit_bytes) = match source {
        ArtifactSource::Mantle {
            bundle,
            envelope,
            component_bytes,
            wit_bytes,
        } => (bundle, envelope, component_bytes, wit_bytes),
        ArtifactSource::LooseBytes { component_bytes: _ } => {
            return Err(molten_wasm_policy_core::fabric::Denial::new(
                molten_wasm_policy_core::fabric::DenialClass::InvalidEvidenceRef,
                "loose non-Mantle component bytes are denied for molten.wasm.component.fabric.v1",
            ));
        }
    };
    let expected_profile_ref = super::profile::r#ref(profile)?;
    let (component_ref, wit_ref) = verify_mantle_bundle(BundleCheckInput {
        profile,
        expected_profile_ref: &expected_profile_ref,
        bundle,
        envelope,
        component_bytes,
        wit_bytes,
    })?;
    let observed = inspect_module_surface(profile, component_bytes)?;
    molten_wasm_policy_core::fabric::capabilities::validate_imports(&observed.imports)?;
    validate_exports(&observed.exports)?;
    debug_assert!(!component_ref.is_empty());
    debug_assert!(!wit_ref.is_empty());
    Ok(AdmittedArtifact {
        component_ref,
        wit_ref,
        bundle_ref: bundle.bundle_ref.clone(),
        imports: observed.imports,
        exports: observed.exports,
        memory_bytes: observed.memory_bytes,
    })
}

struct BundleCheckInput<'a> {
    profile: &'a molten_wasm_policy_core::fabric::profile::Runtime,
    expected_profile_ref: &'a str,
    bundle: &'a super::super::evidence::MantleBundle,
    envelope: &'a super::super::evidence::AdmissionEnvelope,
    component_bytes: &'a [u8],
    wit_bytes: &'a [u8],
}

fn verify_mantle_bundle(input: BundleCheckInput<'_>) -> molten_wasm_policy_core::fabric::Result<(String, String)> {
    let component_len_bytes = u64::try_from(input.component_bytes.len()).map_err(|_| {
        molten_wasm_policy_core::fabric::Denial::new(
            molten_wasm_policy_core::fabric::DenialClass::InvalidBudget,
            "component byte length overflow",
        )
    })?;
    let wit_len_bytes = u64::try_from(input.wit_bytes.len()).map_err(|_| {
        molten_wasm_policy_core::fabric::Denial::new(
            molten_wasm_policy_core::fabric::DenialClass::InvalidBudget,
            "WIT byte length overflow",
        )
    })?;
    if component_len_bytes > input.profile.base_resources.max_component_bytes
        || wit_len_bytes > input.profile.base_resources.max_wit_bytes
    {
        return Err(molten_wasm_policy_core::fabric::Denial::new(
            molten_wasm_policy_core::fabric::DenialClass::InvalidBudget,
            "component or WIT bytes exceed admitted fabric profile ceiling",
        ));
    }
    let measured_component_ref =
        molten_preserves_core::identity::ContentRef::of_bytes(input.component_bytes).into_string();
    let measured_wit_ref = molten_preserves_core::identity::ContentRef::of_bytes(input.wit_bytes).into_string();
    let is_bundle_valid = input.bundle.schema_id == super::super::evidence::MANTLE_COMPONENT_BUNDLE_SCHEMA
        && input.bundle.bundle_ref == super::super::evidence::mantle_bundle_ref(input.bundle)
        && input.bundle.artifact_kind == super::super::model::ArtifactKind::Component
        && input.bundle.expected_profile_id == molten_wasm_policy_core::fabric::PROFILE_ID
        && input.bundle.expected_cohort_ref == input.expected_profile_ref
        && input.bundle.component.content_ref == measured_component_ref
        && input.bundle.component.size_bytes == component_len_bytes
        && input.bundle.wit.content_ref == measured_wit_ref
        && input.bundle.wit.size_bytes == wit_len_bytes
        && measured_wit_ref == molten_wasm_policy_core::fabric::WIT_SOURCE_REF
        && input.bundle.has_portable_bytes
        && !input.bundle.has_precompiled_bytes
        && input.bundle.embedded_admission_refs.is_empty();
    let is_envelope_valid = input.envelope.schema_id == super::super::evidence::COMPONENT_ADMISSION_ENVELOPE_SCHEMA
        && input.envelope.bundle_ref == input.bundle.bundle_ref
        && molten_wasm_policy_core::refs::valid_content_ref(&input.bundle.build_cohort_ref)
        && molten_wasm_policy_core::refs::valid_content_ref(&input.bundle.octet_report_ref)
        && !input.envelope.policy_refs.is_empty()
        && !input.envelope.authority_refs.is_empty()
        && !input.envelope.resource_refs.is_empty()
        && input.envelope.policy_refs.iter().all(|item| molten_wasm_policy_core::refs::valid_content_ref(item))
        && input
            .envelope
            .authority_refs
            .iter()
            .all(|item| molten_wasm_policy_core::refs::valid_content_ref(item))
        && input
            .envelope
            .resource_refs
            .iter()
            .all(|item| molten_wasm_policy_core::refs::valid_content_ref(item));
    if !is_bundle_valid || !is_envelope_valid {
        return Err(molten_wasm_policy_core::fabric::Denial::new(
            molten_wasm_policy_core::fabric::DenialClass::InvalidEvidenceRef,
            "Mantle materialization bundle or admission envelope failed verification",
        ));
    }
    debug_assert_eq!(input.bundle.component.content_ref, measured_component_ref);
    debug_assert_eq!(input.bundle.wit.content_ref, measured_wit_ref);
    Ok((measured_component_ref, measured_wit_ref))
}

struct ObservedSurface {
    imports: Vec<String>,
    exports: Vec<String>,
    memory_bytes: u64,
}

fn inspect_module_surface(
    profile: &molten_wasm_policy_core::fabric::profile::Runtime,
    component_bytes: &[u8],
) -> molten_wasm_policy_core::fabric::Result<ObservedSurface> {
    let features = wasmparser::WasmFeatures::WASM1
        | wasmparser::WasmFeatures::REFERENCE_TYPES
        | wasmparser::WasmFeatures::MULTI_VALUE
        | wasmparser::WasmFeatures::BULK_MEMORY
        | wasmparser::WasmFeatures::SIMD
        | wasmparser::WasmFeatures::COMPONENT_MODEL;
    wasmparser::Validator::new_with_features(features).validate_all(component_bytes).map_err(|error| {
        molten_wasm_policy_core::fabric::Denial::new(
            molten_wasm_policy_core::fabric::DenialClass::InvalidImportSurface,
            format!("component feature-cohort validation failed: {error}"),
        )
    })?;
    let mut depth_count: u32 = 0;
    let mut imports = Vec::new();
    let mut exports = Vec::new();
    let mut memory_bytes: u64 = 0;
    for payload in wasmparser::Parser::new(0).parse_all(component_bytes) {
        match payload.map_err(parse_denial)? {
            wasmparser::Payload::Version { .. } => depth_count = depth_count.checked_add(1).ok_or_else(depth_denial)?,
            wasmparser::Payload::End(_) => depth_count = depth_count.checked_sub(1).ok_or_else(depth_denial)?,
            wasmparser::Payload::ComponentImportSection(section) if depth_count == 1 => {
                for entry in section {
                    push_bounded(&mut imports, entry.map_err(parse_denial)?.name.0)?;
                }
            }
            wasmparser::Payload::ComponentExportSection(section) if depth_count == 1 => {
                for entry in section {
                    let export = entry.map_err(parse_denial)?;
                    if export.kind != wasmparser::ComponentExternalKind::Func {
                        return Err(molten_wasm_policy_core::fabric::Denial::new(
                            molten_wasm_policy_core::fabric::DenialClass::InvalidImportSurface,
                            "fabric component exports a non-function root item",
                        ));
                    }
                    push_bounded(&mut exports, export.name.0)?;
                }
            }
            wasmparser::Payload::MemorySection(section) => {
                for memory in section {
                    let bytes = verify_fixed_memory(memory.map_err(parse_denial)?)?;
                    memory_bytes = memory_bytes.checked_add(bytes).ok_or_else(|| {
                        molten_wasm_policy_core::fabric::Denial::new(
                            molten_wasm_policy_core::fabric::DenialClass::MemoryBudgetExceeded,
                            "component memory byte sum overflowed",
                        )
                    })?;
                }
            }
            other => drop(other),
        }
    }
    if memory_bytes > profile.budget_tiers.service_handler.max_memory_bytes {
        return Err(molten_wasm_policy_core::fabric::Denial::new(
            molten_wasm_policy_core::fabric::DenialClass::MemoryBudgetExceeded,
            "component static memory exceeds maximum fabric profile memory ceiling",
        ));
    }
    debug_assert_eq!(depth_count, 0);
    debug_assert!(memory_bytes <= profile.budget_tiers.service_handler.max_memory_bytes);
    Ok(ObservedSurface {
        imports: molten_wasm_policy_core::refs::sorted_unique(&imports),
        exports: molten_wasm_policy_core::refs::sorted_unique(&exports),
        memory_bytes,
    })
}

fn verify_fixed_memory(memory: wasmparser::MemoryType) -> molten_wasm_policy_core::fabric::Result<u64> {
    if memory.memory64 || memory.shared || memory.page_size_log2.is_some() {
        return Err(molten_wasm_policy_core::fabric::Denial::new(
            molten_wasm_policy_core::fabric::DenialClass::InvalidImportSurface,
            "fabric component uses disabled memory64, shared memory, or custom page size",
        ));
    }
    if memory.maximum != Some(memory.initial) {
        return Err(molten_wasm_policy_core::fabric::Denial::new(
            molten_wasm_policy_core::fabric::DenialClass::MemoryBudgetExceeded,
            "fabric component linear memory must declare fixed growth (maximum == initial)",
        ));
    }
    let bytes = memory.initial.checked_mul(WASM_PAGE_BYTES).ok_or_else(|| {
        molten_wasm_policy_core::fabric::Denial::new(
            molten_wasm_policy_core::fabric::DenialClass::MemoryBudgetExceeded,
            "component linear memory byte bound overflowed",
        )
    })?;
    debug_assert_eq!(memory.maximum, Some(memory.initial));
    debug_assert_eq!(bytes % WASM_PAGE_BYTES, 0);
    Ok(bytes)
}

fn validate_exports(exports: &[String]) -> molten_wasm_policy_core::fabric::Result<()> {
    let is_exact = exports.len() == molten_wasm_policy_core::fabric::ALLOWED_EXPORTS.len()
        && exports
            .iter()
            .zip(molten_wasm_policy_core::fabric::ALLOWED_EXPORTS.iter())
            .all(|(actual, expected)| actual == expected);
    if !is_exact {
        return Err(molten_wasm_policy_core::fabric::Denial::new(
            molten_wasm_policy_core::fabric::DenialClass::InvalidImportSurface,
            "fabric component exports must equal the closed [invoke] surface",
        ));
    }
    Ok(())
}

fn push_bounded(
    items: &mut impl crate::bounded::VecSink<String>,
    name: &str,
) -> molten_wasm_policy_core::fabric::Result<()> {
    if items.item_count() >= MAX_SURFACE_ITEMS {
        return Err(molten_wasm_policy_core::fabric::Denial::new(
            molten_wasm_policy_core::fabric::DenialClass::InvalidImportSurface,
            "component import/export surface exceeds bounded entry limit",
        ));
    }
    items.push_item(name.to_string());
    Ok(())
}

fn depth_denial() -> molten_wasm_policy_core::fabric::Denial {
    molten_wasm_policy_core::fabric::Denial::new(
        molten_wasm_policy_core::fabric::DenialClass::InvalidImportSurface,
        "component nesting depth is malformed",
    )
}

fn parse_denial(error: wasmparser::BinaryReaderError) -> molten_wasm_policy_core::fabric::Denial {
    molten_wasm_policy_core::fabric::Denial::new(
        molten_wasm_policy_core::fabric::DenialClass::InvalidImportSurface,
        format!("component binary surface inspection failed: {error}"),
    )
}
