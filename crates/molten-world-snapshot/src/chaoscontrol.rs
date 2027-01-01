#![allow(
    tigerstyle::path_segment_repetition,
    reason = "the narrow external adapter keeps protocol DTO names and a visible ChaosControl namespace at the translation boundary"
)]

pub(crate) mod projection;

const COHORT_IDENTITY_DOMAIN: &str = "onixresearch.molten.world-snapshot.chaoscontrol-cohort.v1";
const COMPONENT_IDENTITY_DOMAIN: &str = "onixresearch.molten.world-snapshot.chaoscontrol-component.v2";
const FACT_IDENTITY_DOMAIN: &str = "onixresearch.molten.world-snapshot.chaoscontrol-fact.v2";

/// Molten-owned roots and reviewed compatibility bindings for one ChaosControl descriptor.
#[derive(Debug, Clone)]
pub struct ChaosControlSnapshotBinding {
    pub commit_ref: molten_core::world_commit::WorldCommitRef,
    pub profile_ref: molten_core::world_commit::SnapshotProfileRef,
    pub artifact_root: molten_core::world_commit::RevisionRootRef,
    pub schema_root: molten_core::world_commit::RevisionRootRef,
    pub runtime_profile_root: molten_core::world_commit::RevisionRootRef,
    pub policy_root: molten_core::world_commit::RevisionRootRef,
    pub runtime_abi_ref: String,
    pub memory_format_ref: String,
    pub disk_format_ref: String,
    pub backend_profile_ref: String,
}

/// Maps one validated portable ChaosControl descriptor into Molten's closed opaque profile.
///
/// # Errors
///
/// Returns a bounded error for descriptor drift, non-BLAKE3 descriptor identity,
/// invalid Molten bindings, or identity projection failure.
// r[impl molten.world_snapshot.opaque]
pub fn map_chaoscontrol_snapshot(
    envelope: &chaoscontrol_snapshot_descriptor::SnapshotDescriptorEnvelope,
    binding: ChaosControlSnapshotBinding,
) -> molten_node_host::error::Result<molten_core::world_snapshot::CheckpointDescriptor> {
    chaoscontrol_snapshot_descriptor::validate_descriptor(&envelope.descriptor)
        .map_err(|error| invalid(format!("ChaosControl descriptor denied: {error:?}")))?;
    let observed_id = chaoscontrol_snapshot_descriptor::descriptor_identity(&envelope.descriptor)
        .map_err(|error| invalid(format!("ChaosControl descriptor identity failed: {error:?}")))?;
    if observed_id != envelope.descriptor_id {
        return Err(invalid("ChaosControl descriptor envelope identity drifted"));
    }
    validate_binding(&binding)?;
    let descriptor_ref = tagged_blake3_ref(&envelope.descriptor_id)?;
    let facts = cohort_facts(&envelope.descriptor, &binding)?;
    let cohort_ref = identify_cohort(&facts)?;
    let components = descriptor_components(&envelope.descriptor, &binding, &descriptor_ref)?;
    Ok(molten_core::world_snapshot::CheckpointDescriptor {
        class: molten_core::world_snapshot::CheckpointClass::Opaque,
        commit_ref: binding.commit_ref,
        profile_ref: binding.profile_ref,
        cohort: molten_core::world_snapshot::CheckpointCohort { cohort_ref, facts },
        components,
        contains_live_handle: false,
        synchronization: None,
    })
}

fn cohort_facts(
    descriptor: &chaoscontrol_snapshot_descriptor::SnapshotDescriptor,
    binding: &ChaosControlSnapshotBinding,
) -> molten_node_host::error::Result<Vec<molten_core::world_snapshot::CohortFact>> {
    Ok(vec![
        fact(
            molten_core::world_snapshot::CohortFactKind::Architecture,
            fact_ref("architecture", &molten_preserves_shell::string(&descriptor.architecture))?,
        ),
        fact(
            molten_core::world_snapshot::CohortFactKind::RuntimeBuild,
            fact_ref("runtime-build", &self::projection::tagged_digest_value(&descriptor.runtime.runtime_build))?,
        ),
        fact(molten_core::world_snapshot::CohortFactKind::RuntimeAbi, binding.runtime_abi_ref.clone()),
        fact(
            molten_core::world_snapshot::CohortFactKind::KvmStateProfile,
            fact_ref(
                "kvm-state-profile",
                &molten_preserves_shell::record("kvm-state-profile", vec![
                    molten_preserves_shell::string(&descriptor.completeness_profile),
                    molten_preserves_shell::u64_value(u64::from(descriptor.state_schema_version)),
                    self::projection::strings_value(&descriptor.runtime.kvm_operations),
                ]),
            )?,
        ),
        fact(
            molten_core::world_snapshot::CohortFactKind::CpuFeatureInventory,
            fact_ref(
                "cpu-feature-inventory",
                &molten_preserves_shell::record("cpu-feature-inventory", vec![
                    self::projection::msr_indices_value(&descriptor.topology.msr_indices),
                    self::projection::strings_value(&descriptor.runtime.kvm_operations),
                ]),
            )?,
        ),
        fact(
            molten_core::world_snapshot::CohortFactKind::VcpuTopology,
            fact_ref(
                "vcpu-topology",
                &molten_preserves_shell::record("vcpu-topology", vec![
                    molten_preserves_shell::u64_value(u64::from(descriptor.topology.vcpu_count)),
                    molten_preserves_shell::u64_value(descriptor.topology.memory_bytes),
                ]),
            )?,
        ),
        fact(
            molten_core::world_snapshot::CohortFactKind::DeviceInventory,
            fact_ref("device-inventory", &self::projection::devices_value(&descriptor.topology.devices))?,
        ),
        fact(molten_core::world_snapshot::CohortFactKind::MemoryFormat, binding.memory_format_ref.clone()),
        fact(molten_core::world_snapshot::CohortFactKind::DiskFormat, binding.disk_format_ref.clone()),
        fact(molten_core::world_snapshot::CohortFactKind::BackendProfile, binding.backend_profile_ref.clone()),
    ])
}

fn descriptor_components(
    descriptor: &chaoscontrol_snapshot_descriptor::SnapshotDescriptor,
    binding: &ChaosControlSnapshotBinding,
    descriptor_ref: &str,
) -> molten_node_host::error::Result<Vec<molten_core::world_snapshot::CheckpointComponent>> {
    Ok(vec![
        rooted(
            molten_core::world_snapshot::CheckpointComponentKind::Artifact,
            &binding.artifact_root,
            molten_core::world_snapshot::ComponentOwner::Molten,
        ),
        rooted(
            molten_core::world_snapshot::CheckpointComponentKind::Schema,
            &binding.schema_root,
            molten_core::world_snapshot::ComponentOwner::Molten,
        ),
        rooted(
            molten_core::world_snapshot::CheckpointComponentKind::RuntimeProfile,
            &binding.runtime_profile_root,
            molten_core::world_snapshot::ComponentOwner::Molten,
        ),
        rooted(
            molten_core::world_snapshot::CheckpointComponentKind::Policy,
            &binding.policy_root,
            molten_core::world_snapshot::ComponentOwner::Molten,
        ),
        opaque_machine_component(descriptor_ref)?,
        opaque_component(
            molten_core::world_snapshot::CheckpointComponentKind::CpuState,
            component_ref("cpu-state", &self::projection::msr_indices_value(&descriptor.topology.msr_indices))?,
        ),
        opaque_component(
            molten_core::world_snapshot::CheckpointComponentKind::Memory,
            component_ref("memory", &self::projection::payload_closure_value(&descriptor.payload))?,
        ),
        opaque_component(
            molten_core::world_snapshot::CheckpointComponentKind::DeviceState,
            component_ref("device-state", &self::projection::devices_value(&descriptor.topology.devices))?,
        ),
        opaque_component(
            molten_core::world_snapshot::CheckpointComponentKind::DiskState,
            component_ref("disk-state", &self::projection::guest_artifacts_value(&descriptor.guest_artifacts))?,
        ),
        opaque_component(
            molten_core::world_snapshot::CheckpointComponentKind::BackendState,
            component_ref(
                "backend-state",
                &molten_preserves_shell::record("backend-state", vec![
                    molten_preserves_shell::string(&descriptor.runtime.scheduler_profile),
                    molten_preserves_shell::string(&descriptor.runtime.time_profile),
                    molten_preserves_shell::string(&descriptor.runtime.entropy_profile),
                    molten_preserves_shell::sequence(
                        descriptor.state_owners.iter().map(self::projection::state_owner_value).collect(),
                    ),
                ]),
            )?,
        ),
    ])
}

fn rooted(
    kind: molten_core::world_snapshot::CheckpointComponentKind,
    root: &molten_core::world_commit::RevisionRootRef,
    owner: molten_core::world_snapshot::ComponentOwner,
) -> molten_core::world_snapshot::CheckpointComponent {
    molten_core::world_snapshot::CheckpointComponent {
        kind,
        identity: root.as_str().to_string(),
        root: Some(root.clone()),
        owner,
    }
}

fn opaque_machine_component(
    identity: &str,
) -> molten_node_host::error::Result<molten_core::world_snapshot::CheckpointComponent> {
    let root = molten_core::world_commit::RevisionRootRef::parse(
        molten_core::world_commit::RootKind::OpaqueMachineSnapshot,
        identity.to_string(),
    )
    .map_err(|issue| invalid(format!("ChaosControl machine root denied: {issue:?}")))?;
    Ok(molten_core::world_snapshot::CheckpointComponent {
        kind: molten_core::world_snapshot::CheckpointComponentKind::MachineDescriptor,
        identity: identity.to_string(),
        root: Some(root),
        owner: molten_core::world_snapshot::ComponentOwner::ChaosControl,
    })
}

fn opaque_component(
    kind: molten_core::world_snapshot::CheckpointComponentKind,
    identity: String,
) -> molten_core::world_snapshot::CheckpointComponent {
    molten_core::world_snapshot::CheckpointComponent {
        kind,
        identity,
        root: None,
        owner: molten_core::world_snapshot::ComponentOwner::ChaosControl,
    }
}

fn fact(
    kind: molten_core::world_snapshot::CohortFactKind,
    identity: String,
) -> molten_core::world_snapshot::CohortFact {
    molten_core::world_snapshot::CohortFact { kind, identity }
}

fn identify_cohort(
    facts: &[molten_core::world_snapshot::CohortFact],
) -> molten_node_host::error::Result<molten_core::world_commit::SnapshotCohortRef> {
    let mut hasher = blake3::Hasher::new_derive_key(COHORT_IDENTITY_DOMAIN);
    for fact in facts {
        update_text(&mut hasher, fact.kind.as_str())?;
        update_text(&mut hasher, &fact.identity)?;
    }
    molten_core::world_commit::SnapshotCohortRef::new(format!("blake3:{}", hasher.finalize().to_hex()))
        .map_err(|issue| invalid(format!("ChaosControl cohort identity denied: {issue:?}")))
}

fn component_ref(label: &str, value: &preserves::IOValue) -> molten_node_host::error::Result<String> {
    canonical_identity(COMPONENT_IDENTITY_DOMAIN, label, value)
}

fn fact_ref(label: &str, value: &preserves::IOValue) -> molten_node_host::error::Result<String> {
    canonical_identity(FACT_IDENTITY_DOMAIN, label, value)
}

/// BLAKE3 over the domain, the label, and the canonical packed bytes of an explicit Preserves
/// projection of a ChaosControl DTO. JSON or serde bytes are not an identity encoding.
// r[impl molten.runtime_spine.canonical_preserves_identity_and_embedded_scan]
fn canonical_identity(
    domain: &'static str,
    label: &str,
    value: &preserves::IOValue,
) -> molten_node_host::error::Result<String> {
    let bytes = molten_preserves_shell::canonical_bytes(value)
        .map_err(|error| invalid(format!("ChaosControl identity projection failed: {error}")))?;
    let mut hasher = blake3::Hasher::new_derive_key(domain);
    update_text(&mut hasher, label)?;
    update_bytes(&mut hasher, &bytes)?;
    Ok(format!("blake3:{}", hasher.finalize().to_hex()))
}

fn tagged_blake3_ref(
    identity: &chaoscontrol_snapshot_descriptor::TaggedDigest,
) -> molten_node_host::error::Result<String> {
    if identity.algorithm != chaoscontrol_snapshot_descriptor::DigestAlgorithm::Blake3
        || identity.hex.len() != blake3::OUT_LEN * 2
        || !identity.hex.bytes().all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
    {
        return Err(invalid("ChaosControl descriptor identity is not canonical BLAKE3"));
    }
    Ok(format!("blake3:{}", identity.hex))
}

fn validate_binding(binding: &ChaosControlSnapshotBinding) -> molten_node_host::error::Result<()> {
    for (field, value) in [
        ("runtime ABI", binding.runtime_abi_ref.as_str()),
        ("memory format", binding.memory_format_ref.as_str()),
        ("disk format", binding.disk_format_ref.as_str()),
        ("backend profile", binding.backend_profile_ref.as_str()),
    ] {
        molten_preserves_shell::validate_content_ref(value)
            .map_err(|_| invalid(format!("ChaosControl {field} binding is invalid")))?;
    }
    Ok(())
}

fn update_text(hasher: &mut blake3::Hasher, value: &str) -> molten_node_host::error::Result<()> {
    update_bytes(hasher, value.as_bytes())
}

fn update_bytes(hasher: &mut blake3::Hasher, value: &[u8]) -> molten_node_host::error::Result<()> {
    let length = u64::try_from(value.len()).map_err(|_| invalid("ChaosControl identity input exceeds u64"))?;
    hasher.update(&length.to_le_bytes());
    hasher.update(value);
    Ok(())
}

fn invalid(msg: impl Into<String>) -> molten_node_host::error::Failure {
    molten_node_host::error::Failure::invalid_harness(msg)
}
