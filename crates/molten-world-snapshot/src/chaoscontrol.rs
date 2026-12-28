#![cfg_attr(
    molten_nightly,
    allow(
        tigerstyle::non_trait_imports,
        tigerstyle::path_segment_repetition,
        reason = "the narrow external adapter keeps protocol DTO names and a visible ChaosControl namespace at the translation boundary"
    )
)]

use molten_core::world_commit::RootKind;
use molten_core::world_commit::SnapshotCohortRef;
use molten_core::world_commit::SnapshotProfileRef;
use molten_core::world_commit::WorldCommitRef;
use molten_core::world_commit::WorldRootRef;
use molten_core::world_snapshot::CohortFact;
use molten_core::world_snapshot::CohortFactKind;
use molten_core::world_snapshot::ComponentOwner;
use molten_core::world_snapshot::SnapshotClass;
use molten_core::world_snapshot::SnapshotCohort;
use molten_core::world_snapshot::SnapshotComponent;
use molten_core::world_snapshot::SnapshotComponentKind;
use molten_core::world_snapshot::SnapshotDescriptor;
use molten_node_host::error::Failure;
use molten_node_host::error::Result;
use molten_preserves_shell::record;
use molten_preserves_shell::sequence;
use molten_preserves_shell::string;
use molten_preserves_shell::u64_value;
use preserves::IOValue;

use self::projection::devices_value;
#[cfg(feature = "world-snapshot-vm-cohort")]
pub(crate) use self::projection::guest_artifact_value;
pub(crate) use self::projection::guest_artifacts_value;
use self::projection::msr_indices_value;
use self::projection::payload_closure_value;
use self::projection::state_owner_value;
use self::projection::strings_value;
use self::projection::tagged_digest_value;

mod projection;

const COHORT_IDENTITY_DOMAIN: &str = "onixresearch.molten.world-snapshot.chaoscontrol-cohort.v1";
const COMPONENT_IDENTITY_DOMAIN: &str = "onixresearch.molten.world-snapshot.chaoscontrol-component.v2";
const FACT_IDENTITY_DOMAIN: &str = "onixresearch.molten.world-snapshot.chaoscontrol-fact.v2";

/// Molten-owned roots and reviewed compatibility bindings for one ChaosControl descriptor.
#[derive(Debug, Clone)]
pub struct ChaosControlSnapshotBinding {
    pub commit_ref: WorldCommitRef,
    pub profile_ref: SnapshotProfileRef,
    pub artifact_root: WorldRootRef,
    pub schema_root: WorldRootRef,
    pub runtime_profile_root: WorldRootRef,
    pub policy_root: WorldRootRef,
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
) -> Result<SnapshotDescriptor> {
    chaoscontrol_snapshot_descriptor::validate_descriptor(&envelope.descriptor)
        .map_err(|error| Failure::invalid_harness(format!("ChaosControl descriptor denied: {error:?}")))?;
    let observed_id = chaoscontrol_snapshot_descriptor::descriptor_identity(&envelope.descriptor)
        .map_err(|error| Failure::invalid_harness(format!("ChaosControl descriptor identity failed: {error:?}")))?;
    if observed_id != envelope.descriptor_id {
        return Err(Failure::invalid_harness("ChaosControl descriptor envelope identity drifted"));
    }
    validate_binding(&binding)?;
    let descriptor_ref = tagged_blake3_ref(&envelope.descriptor_id)?;
    let facts = cohort_facts(&envelope.descriptor, &binding)?;
    let cohort_ref = identify_cohort(&facts)?;
    let components = descriptor_components(&envelope.descriptor, &binding, &descriptor_ref)?;
    Ok(SnapshotDescriptor {
        class: SnapshotClass::Opaque,
        commit_ref: binding.commit_ref,
        profile_ref: binding.profile_ref,
        cohort: SnapshotCohort { cohort_ref, facts },
        components,
        contains_live_handle: false,
        synchronization: None,
    })
}

fn cohort_facts(
    descriptor: &chaoscontrol_snapshot_descriptor::SnapshotDescriptor,
    binding: &ChaosControlSnapshotBinding,
) -> Result<Vec<CohortFact>> {
    Ok(vec![
        fact(CohortFactKind::Architecture, fact_ref("architecture", &string(&descriptor.architecture))?),
        fact(
            CohortFactKind::RuntimeBuild,
            fact_ref("runtime-build", &tagged_digest_value(&descriptor.runtime.runtime_build))?,
        ),
        fact(CohortFactKind::RuntimeAbi, binding.runtime_abi_ref.clone()),
        fact(
            CohortFactKind::KvmStateProfile,
            fact_ref(
                "kvm-state-profile",
                &record("kvm-state-profile", vec![
                    string(&descriptor.completeness_profile),
                    u64_value(u64::from(descriptor.state_schema_version)),
                    strings_value(&descriptor.runtime.kvm_operations),
                ]),
            )?,
        ),
        fact(
            CohortFactKind::CpuFeatureInventory,
            fact_ref(
                "cpu-feature-inventory",
                &record("cpu-feature-inventory", vec![
                    msr_indices_value(&descriptor.topology.msr_indices),
                    strings_value(&descriptor.runtime.kvm_operations),
                ]),
            )?,
        ),
        fact(
            CohortFactKind::VcpuTopology,
            fact_ref(
                "vcpu-topology",
                &record("vcpu-topology", vec![
                    u64_value(u64::from(descriptor.topology.vcpu_count)),
                    u64_value(descriptor.topology.memory_bytes),
                ]),
            )?,
        ),
        fact(
            CohortFactKind::DeviceInventory,
            fact_ref("device-inventory", &devices_value(&descriptor.topology.devices))?,
        ),
        fact(CohortFactKind::MemoryFormat, binding.memory_format_ref.clone()),
        fact(CohortFactKind::DiskFormat, binding.disk_format_ref.clone()),
        fact(CohortFactKind::BackendProfile, binding.backend_profile_ref.clone()),
    ])
}

fn descriptor_components(
    descriptor: &chaoscontrol_snapshot_descriptor::SnapshotDescriptor,
    binding: &ChaosControlSnapshotBinding,
    descriptor_ref: &str,
) -> Result<Vec<SnapshotComponent>> {
    Ok(vec![
        rooted(SnapshotComponentKind::Artifact, &binding.artifact_root, ComponentOwner::Molten),
        rooted(SnapshotComponentKind::Schema, &binding.schema_root, ComponentOwner::Molten),
        rooted(SnapshotComponentKind::RuntimeProfile, &binding.runtime_profile_root, ComponentOwner::Molten),
        rooted(SnapshotComponentKind::Policy, &binding.policy_root, ComponentOwner::Molten),
        opaque_machine_component(descriptor_ref)?,
        opaque_component(
            SnapshotComponentKind::CpuState,
            component_ref("cpu-state", &msr_indices_value(&descriptor.topology.msr_indices))?,
        ),
        opaque_component(
            SnapshotComponentKind::Memory,
            component_ref("memory", &payload_closure_value(&descriptor.payload))?,
        ),
        opaque_component(
            SnapshotComponentKind::DeviceState,
            component_ref("device-state", &devices_value(&descriptor.topology.devices))?,
        ),
        opaque_component(
            SnapshotComponentKind::DiskState,
            component_ref("disk-state", &guest_artifacts_value(&descriptor.guest_artifacts))?,
        ),
        opaque_component(
            SnapshotComponentKind::BackendState,
            component_ref(
                "backend-state",
                &record("backend-state", vec![
                    string(&descriptor.runtime.scheduler_profile),
                    string(&descriptor.runtime.time_profile),
                    string(&descriptor.runtime.entropy_profile),
                    sequence(descriptor.state_owners.iter().map(state_owner_value).collect()),
                ]),
            )?,
        ),
    ])
}

fn rooted(kind: SnapshotComponentKind, root: &WorldRootRef, owner: ComponentOwner) -> SnapshotComponent {
    SnapshotComponent {
        kind,
        identity: root.as_str().to_string(),
        root: Some(root.clone()),
        owner,
    }
}

fn opaque_machine_component(identity: &str) -> Result<SnapshotComponent> {
    let root = WorldRootRef::parse(RootKind::OpaqueMachineSnapshot, identity.to_string())
        .map_err(|issue| Failure::invalid_harness(format!("ChaosControl machine root denied: {issue:?}")))?;
    Ok(SnapshotComponent {
        kind: SnapshotComponentKind::MachineDescriptor,
        identity: identity.to_string(),
        root: Some(root),
        owner: ComponentOwner::ChaosControl,
    })
}

fn opaque_component(kind: SnapshotComponentKind, identity: String) -> SnapshotComponent {
    SnapshotComponent {
        kind,
        identity,
        root: None,
        owner: ComponentOwner::ChaosControl,
    }
}

fn fact(kind: CohortFactKind, identity: String) -> CohortFact {
    CohortFact { kind, identity }
}

fn identify_cohort(facts: &[CohortFact]) -> Result<SnapshotCohortRef> {
    let mut hasher = blake3::Hasher::new_derive_key(COHORT_IDENTITY_DOMAIN);
    for fact in facts {
        update_text(&mut hasher, fact.kind.as_str())?;
        update_text(&mut hasher, &fact.identity)?;
    }
    SnapshotCohortRef::new(format!("blake3:{}", hasher.finalize().to_hex()))
        .map_err(|issue| Failure::invalid_harness(format!("ChaosControl cohort identity denied: {issue:?}")))
}

fn component_ref(label: &str, value: &IOValue) -> Result<String> {
    canonical_identity(COMPONENT_IDENTITY_DOMAIN, label, value)
}

fn fact_ref(label: &str, value: &IOValue) -> Result<String> {
    canonical_identity(FACT_IDENTITY_DOMAIN, label, value)
}

/// BLAKE3 over the domain, the label, and the canonical packed bytes of an explicit Preserves
/// projection of a ChaosControl DTO. JSON or serde bytes are not an identity encoding.
// r[impl molten.runtime_spine.canonical_preserves_identity_and_embedded_scan]
fn canonical_identity(domain: &'static str, label: &str, value: &IOValue) -> Result<String> {
    let bytes = molten_preserves_shell::canonical_bytes(value)
        .map_err(|error| Failure::invalid_harness(format!("ChaosControl identity projection failed: {error}")))?;
    let mut hasher = blake3::Hasher::new_derive_key(domain);
    update_text(&mut hasher, label)?;
    update_bytes(&mut hasher, &bytes)?;
    Ok(format!("blake3:{}", hasher.finalize().to_hex()))
}

fn tagged_blake3_ref(identity: &chaoscontrol_snapshot_descriptor::TaggedDigest) -> Result<String> {
    if identity.algorithm != chaoscontrol_snapshot_descriptor::DigestAlgorithm::Blake3
        || identity.hex.len() != blake3::OUT_LEN * 2
        || !identity.hex.bytes().all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
    {
        return Err(Failure::invalid_harness("ChaosControl descriptor identity is not canonical BLAKE3"));
    }
    Ok(format!("blake3:{}", identity.hex))
}

fn validate_binding(binding: &ChaosControlSnapshotBinding) -> Result<()> {
    for (field, value) in [
        ("runtime ABI", binding.runtime_abi_ref.as_str()),
        ("memory format", binding.memory_format_ref.as_str()),
        ("disk format", binding.disk_format_ref.as_str()),
        ("backend profile", binding.backend_profile_ref.as_str()),
    ] {
        molten_preserves_shell::validate_content_ref(value)
            .map_err(|_| Failure::invalid_harness(format!("ChaosControl {field} binding is invalid")))?;
    }
    Ok(())
}

fn update_text(hasher: &mut blake3::Hasher, value: &str) -> Result<()> {
    update_bytes(hasher, value.as_bytes())
}

fn update_bytes(hasher: &mut blake3::Hasher, value: &[u8]) -> Result<()> {
    let length =
        u64::try_from(value.len()).map_err(|_| Failure::invalid_harness("ChaosControl identity input exceeds u64"))?;
    hasher.update(&length.to_le_bytes());
    hasher.update(value);
    Ok(())
}
