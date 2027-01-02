pub const PERFORMANCE_MANTLE_BUNDLE_SCHEMA: &str = "mantle.wasm-performance-materialization-bundle.v1";
pub const PRECOMPILED_ADMISSION_SCHEMA: &str = "molten.wasm-precompiled-admission.v1";
pub const WIZER_ADMISSION_SCHEMA: &str = "molten.wasm-wizer-admission.v1";
const MAX_PERFORMANCE_ARTIFACT_BYTES: u64 = 67_108_864;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Bundle {
    pub schema_id: String,
    pub bundle_ref: String,
    pub kind: super::super::model::ArtifactKind,
    pub consumer: crate::wasm_component::Consumer,
    pub source_component_ref: String,
    pub artifact_ref: String,
    pub artifact_bytes: u64,
    pub component_profile_ref: String,
    pub runtime_configuration_ref: String,
    pub wasmtime_revision: String,
    pub target: String,
    pub cpu_features: Vec<String>,
    pub mantle_stage_receipt_refs: Vec<String>,
    pub valence_sidecar_refs: Vec<String>,
    pub build_input_refs: Vec<String>,
    pub produced_by_mantle: bool,
    pub locally_produced_transform: bool,
}

pub fn bundle_ref(bundle: &Bundle) -> String {
    let mut lines = vec![
        format!("schema:{}", bundle.schema_id),
        format!("kind:{}", bundle.kind.as_str()),
        format!("consumer:{}", bundle.consumer.as_str()),
        format!("source-component-ref:{}", bundle.source_component_ref),
        format!("artifact-ref:{}", bundle.artifact_ref),
        format!("artifact-length:{}", bundle.artifact_bytes),
        format!("component-profile-ref:{}", bundle.component_profile_ref),
        format!("runtime-configuration-ref:{}", bundle.runtime_configuration_ref),
        format!("wasmtime-revision:{}", bundle.wasmtime_revision),
        format!("target:{}", bundle.target),
        format!("produced-by-mantle:{}", bundle.produced_by_mantle),
        format!("locally-produced-transform:{}", bundle.locally_produced_transform),
    ];
    lines.extend(
        super::super::model::sorted_unique(&bundle.cpu_features)
            .into_iter()
            .map(|value| format!("cpu-feature:{value}")),
    );
    lines.extend(
        super::super::model::sorted_unique(&bundle.mantle_stage_receipt_refs)
            .into_iter()
            .map(|value| format!("mantle-stage-ref:{value}")),
    );
    lines.extend(
        super::super::model::sorted_unique(&bundle.valence_sidecar_refs)
            .into_iter()
            .map(|value| format!("valence-sidecar-ref:{value}")),
    );
    lines.extend(
        super::super::model::sorted_unique(&bundle.build_input_refs)
            .into_iter()
            .map(|value| format!("build-input-ref:{value}")),
    );
    let digest = super::super::model::content_ref(lines.join("\n").as_bytes());
    debug_assert!(lines.len() >= 12);
    debug_assert!(!digest.is_empty());
    digest
}

pub fn verify(
    suite: &super::super::model::BenchmarkSuite,
    bundle: &Bundle,
    artifact_bytes: &[u8],
) -> super::super::model::Result<super::super::model::MaterializedArtifact> {
    let component_profile = crate::wasm_component::supported().map_err(|error| {
        super::super::model::Denial::new(format!(
            "component profile required by performance admission is invalid: {error}"
        ))
    })?;
    let expected_component_profile_ref = crate::wasm_component::r#ref(&component_profile);
    let measured_bytes = u64::try_from(artifact_bytes.len()).map_err(|error| {
        super::super::model::Denial::new(format!("performance artifact length is unsupported: {error}"))
    })?;
    let measured_artifact_ref = super::super::model::content_ref(artifact_bytes);
    let mut blockers = Vec::new();
    if bundle.schema_id != PERFORMANCE_MANTLE_BUNDLE_SCHEMA {
        blockers.push("performance artifact uses an unsupported Mantle bundle schema".to_string());
    }
    if bundle.bundle_ref != bundle_ref(bundle) {
        blockers.push("performance Mantle bundle identity does not match its canonical fields".to_string());
    }
    if !suite.materialization_bundle_refs.iter().any(|value| value == &bundle.bundle_ref) {
        blockers.push("performance suite does not bind the supplied Mantle bundle".to_string());
    }
    let is_bounded_length = measured_bytes > 0 && measured_bytes <= MAX_PERFORMANCE_ARTIFACT_BYTES;
    let is_identity_match = measured_bytes == bundle.artifact_bytes && measured_artifact_ref == bundle.artifact_ref;
    if !is_bounded_length || !is_identity_match {
        blockers.push("performance artifact bytes differ from the remeasured Mantle identity or bound".to_string());
    }
    if bundle.component_profile_ref != expected_component_profile_ref {
        blockers.push("performance Mantle bundle targets a stale component runtime profile".to_string());
    }
    if !bundle.produced_by_mantle || bundle.locally_produced_transform {
        blockers.push(
            "accepted performance artifacts must be produced by Mantle, never by the benchmark shell".to_string(),
        );
    }
    super::preinit::validate_bundle_identity_fields(bundle, &mut blockers);
    super::preinit::validate_artifact_kind(bundle, &mut blockers);
    validate_component_bytes(bundle, artifact_bytes, &mut blockers);
    if !blockers.is_empty() {
        return Err(super::super::model::Denial::from_blockers(blockers));
    }
    debug_assert!(blockers.is_empty());
    debug_assert_eq!(measured_artifact_ref, bundle.artifact_ref);
    Ok(super::super::model::MaterializedArtifact {
        kind: bundle.kind,
        consumer: bundle.consumer,
        source_component_ref: bundle.source_component_ref.clone(),
        artifact_ref: bundle.artifact_ref.clone(),
        artifact_bytes: bundle.artifact_bytes,
        mantle_bundle_ref: bundle.bundle_ref.clone(),
        valence_sidecar_refs: bundle.valence_sidecar_refs.clone(),
        build_receipt_refs: bundle.mantle_stage_receipt_refs.clone(),
        build_input_refs: bundle.build_input_refs.clone(),
        component_profile_ref: bundle.component_profile_ref.clone(),
        runtime_configuration_ref: bundle.runtime_configuration_ref.clone(),
        wasmtime_revision: bundle.wasmtime_revision.clone(),
        target: bundle.target.clone(),
        cpu_features: bundle.cpu_features.clone(),
        _admission_seal: super::super::model::MaterializationAdmissionSeal,
    })
}

fn validate_component_bytes(
    bundle: &Bundle,
    artifact_bytes: &[u8],
    blockers: &mut impl crate::bounded::VecSink<String>,
) {
    if matches!(
        bundle.kind,
        super::super::model::ArtifactKind::PortableComponent | super::super::model::ArtifactKind::WizerComponent
    ) && crate::wasm_component::classify_for_profile(
        crate::wasm_component::RequestedExecutionProfile::ComponentV1,
        artifact_bytes,
    )
    .is_err()
    {
        blockers.push_item("portable or Wizer performance artifact is not a valid component".to_string());
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PrecompiledComponentManifest {
    pub schema_id: String,
    pub source_component_ref: String,
    pub output_ref: String,
    pub wasmtime_revision: String,
    pub runtime_configuration_ref: String,
    pub component_profile_ref: String,
    pub target: String,
    pub cpu_features: Vec<String>,
    pub build_input_refs: Vec<String>,
    pub mantle_precompile_receipt_ref: String,
    pub valence_sidecar_refs: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct PrecompiledAdmissionSeal;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AdmittedPrecompiledComponent {
    output_ref: String,
    runtime_configuration_ref: String,
    component_profile_ref: String,
    target: String,
    cpu_features: Vec<String>,
    mantle_bundle_ref: String,
    _admission_seal: PrecompiledAdmissionSeal,
}

impl AdmittedPrecompiledComponent {
    pub fn output_ref(&self) -> &str {
        &self.output_ref
    }

    pub fn runtime_configuration_ref(&self) -> &str {
        &self.runtime_configuration_ref
    }

    pub fn component_profile_ref(&self) -> &str {
        &self.component_profile_ref
    }

    pub fn target(&self) -> &str {
        &self.target
    }

    pub fn cpu_features(&self) -> &[String] {
        &self.cpu_features
    }

    pub fn mantle_bundle_ref(&self) -> &str {
        &self.mantle_bundle_ref
    }

    pub fn verify_bytes_before_deserialization(&self, bytes: &[u8]) -> super::super::model::Result<()> {
        if bytes.is_empty() || super::super::model::content_ref(bytes) != self.output_ref {
            return Err(super::super::model::Denial::new(
                "precompiled bytes differ from the sealed admission identity",
            ));
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PrecompiledRuntimeExpectation {
    pub wasmtime_revision: String,
    pub runtime_configuration_ref: String,
    pub component_profile_ref: String,
    pub target: String,
    pub cpu_features: Vec<String>,
}

pub fn admit_precompiled_component(
    materialized: &super::super::model::MaterializedArtifact,
    manifest: &PrecompiledComponentManifest,
    expectation: &PrecompiledRuntimeExpectation,
) -> super::super::model::Result<AdmittedPrecompiledComponent> {
    let mut blockers = Vec::new();
    if materialized.kind != super::super::model::ArtifactKind::PrecompiledComponent {
        blockers.push("precompiled admission received a non-precompiled artifact".to_string());
    }
    if manifest.schema_id != PRECOMPILED_ADMISSION_SCHEMA {
        blockers.push("precompiled component manifest schema is unsupported".to_string());
    }
    let is_refs_match = manifest.source_component_ref == materialized.source_component_ref
        && manifest.output_ref == materialized.artifact_ref
        && manifest.runtime_configuration_ref == materialized.runtime_configuration_ref;
    let is_profile_match = manifest.component_profile_ref == materialized.component_profile_ref
        && manifest.wasmtime_revision == materialized.wasmtime_revision;
    let is_target_match = manifest.target == materialized.target && manifest.cpu_features == materialized.cpu_features;
    if !is_refs_match || !is_profile_match || !is_target_match {
        blockers.push("precompiled component manifest differs from the admitted Mantle artifact".to_string());
    }
    let is_runtime_match = manifest.wasmtime_revision == expectation.wasmtime_revision
        && manifest.runtime_configuration_ref == expectation.runtime_configuration_ref
        && manifest.component_profile_ref == expectation.component_profile_ref;
    let is_host_match = manifest.target == expectation.target && manifest.cpu_features == expectation.cpu_features;
    if !is_runtime_match || !is_host_match {
        blockers
            .push("precompiled component is stale, cross-target, cross-profile, or cross-configuration".to_string());
    }
    super::preinit::validate_ref_set("precompiled build input", &manifest.build_input_refs, &mut blockers);
    super::preinit::validate_ref_set("precompiled Valence sidecar", &manifest.valence_sidecar_refs, &mut blockers);
    if manifest.build_input_refs != materialized.build_input_refs
        || manifest.valence_sidecar_refs != materialized.valence_sidecar_refs
        || !materialized.build_receipt_refs.iter().any(|value| value == &manifest.mantle_precompile_receipt_ref)
    {
        blockers.push("precompiled component evidence differs from the exact Mantle and Valence links".to_string());
    }
    if blockers.is_empty() {
        debug_assert_eq!(manifest.output_ref, materialized.artifact_ref);
        debug_assert_eq!(manifest.target, expectation.target);
        Ok(AdmittedPrecompiledComponent {
            output_ref: materialized.artifact_ref.clone(),
            runtime_configuration_ref: materialized.runtime_configuration_ref.clone(),
            component_profile_ref: materialized.component_profile_ref.clone(),
            target: materialized.target.clone(),
            cpu_features: materialized.cpu_features.clone(),
            mantle_bundle_ref: materialized.mantle_bundle_ref.clone(),
            _admission_seal: PrecompiledAdmissionSeal,
        })
    } else {
        Err(super::super::model::Denial::from_blockers(blockers))
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WizerVirtualImport {
    pub import: String,
    pub input_ref: String,
}
