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
    let observed = inspect_component_surface(profile, component_bytes)?;
    molten_wasm_policy_core::fabric::capabilities::validate_imports(&observed.imports)?;
    validate_exports(&observed.exports)?;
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
    let BundleCheckInput {
        profile,
        expected_profile_ref,
        bundle,
        envelope,
        component_bytes,
        wit_bytes,
    } = input;
    let component_len_bytes = u64::try_from(component_bytes.len()).map_err(|_| {
        molten_wasm_policy_core::fabric::Denial::new(
            molten_wasm_policy_core::fabric::DenialClass::InvalidBudget,
            "component byte length overflow",
        )
    })?;
    let wit_len_bytes = u64::try_from(wit_bytes.len()).map_err(|_| {
        molten_wasm_policy_core::fabric::Denial::new(
            molten_wasm_policy_core::fabric::DenialClass::InvalidBudget,
            "WIT byte length overflow",
        )
    })?;
    if component_len_bytes > profile.base_resources.max_component_bytes
        || wit_len_bytes > profile.base_resources.max_wit_bytes
    {
        return Err(molten_wasm_policy_core::fabric::Denial::new(
            molten_wasm_policy_core::fabric::DenialClass::InvalidBudget,
            "component or WIT bytes exceed admitted fabric profile ceiling",
        ));
    }
    let measured_component_ref = molten_preserves_core::identity::ContentRef::of_bytes(component_bytes).into_string();
    let measured_wit_ref = molten_preserves_core::identity::ContentRef::of_bytes(wit_bytes).into_string();
    let is_bundle_valid = bundle.schema_id == super::super::evidence::MANTLE_COMPONENT_BUNDLE_SCHEMA
        && bundle.bundle_ref == super::super::evidence::mantle_bundle_ref(bundle)
        && bundle.artifact_kind == super::super::model::ArtifactKind::Component
        && bundle.expected_profile_id == molten_wasm_policy_core::fabric::PROFILE_ID
        && bundle.expected_cohort_ref == expected_profile_ref
        && bundle.component.content_ref == measured_component_ref
        && bundle.component.byte_length == component_len_bytes
        && bundle.wit.content_ref == measured_wit_ref
        && bundle.wit.byte_length == wit_len_bytes
        && measured_wit_ref == molten_wasm_policy_core::fabric::WIT_SOURCE_REF
        && bundle.has_portable_bytes
        && !bundle.has_precompiled_bytes
        && bundle.embedded_admission_refs.is_empty();
    let is_envelope_valid = envelope.schema_id == super::super::evidence::COMPONENT_ADMISSION_ENVELOPE_SCHEMA
        && envelope.bundle_ref == bundle.bundle_ref
        && molten_wasm_policy_core::refs::valid_content_ref(&bundle.build_cohort_ref)
        && molten_wasm_policy_core::refs::valid_content_ref(&bundle.octet_report_ref)
        && !envelope.policy_refs.is_empty()
        && !envelope.authority_refs.is_empty()
        && !envelope.resource_refs.is_empty()
        && envelope.policy_refs.iter().all(|item| molten_wasm_policy_core::refs::valid_content_ref(item))
        && envelope.authority_refs.iter().all(|item| molten_wasm_policy_core::refs::valid_content_ref(item))
        && envelope.resource_refs.iter().all(|item| molten_wasm_policy_core::refs::valid_content_ref(item));
    if !is_bundle_valid || !is_envelope_valid {
        return Err(molten_wasm_policy_core::fabric::Denial::new(
            molten_wasm_policy_core::fabric::DenialClass::InvalidEvidenceRef,
            "Mantle materialization bundle or admission envelope failed verification",
        ));
    }
    Ok((measured_component_ref, measured_wit_ref))
}

struct ObservedSurface {
    imports: Vec<String>,
    exports: Vec<String>,
    memory_bytes: u64,
}

fn inspect_component_surface(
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
            wasmparser::Payload::Version { .. } => {
                depth_count = depth_count.checked_add(1).ok_or_else(depth_denial)?;
            }
            wasmparser::Payload::End(_) => {
                depth_count = depth_count.checked_sub(1).ok_or_else(depth_denial)?;
            }
            wasmparser::Payload::ComponentImportSection(section) if depth_count == 1 => {
                for entry in section {
                    let import = entry.map_err(parse_denial)?;
                    push_bounded(&mut imports, import.name.0)?;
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
                    let mem = memory.map_err(parse_denial)?;
                    let bytes = verify_fixed_memory(mem)?;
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
    memory.initial.checked_mul(WASM_PAGE_BYTES).ok_or_else(|| {
        molten_wasm_policy_core::fabric::Denial::new(
            molten_wasm_policy_core::fabric::DenialClass::MemoryBudgetExceeded,
            "component linear memory byte bound overflowed",
        )
    })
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
