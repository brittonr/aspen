use molten_core::world_snapshot::*;

mod codec;
use self::codec::*;

pub const SNAPSHOT_DESCRIPTOR_RECORD: &str = "molten-world-snapshot-descriptor-v1";
pub const SNAPSHOT_INVENTORY_RECORD: &str = "molten-world-snapshot-inventory-v1";
pub const SNAPSHOT_COMPATIBILITY_RECORD: &str = "molten-world-snapshot-compatibility-v1";
pub const SNAPSHOT_RESTORE_PLAN_RECORD: &str = "molten-world-snapshot-restore-plan-v1";
pub const SNAPSHOT_CLONE_PLAN_RECORD: &str = "molten-world-snapshot-clone-plan-v1";
pub const SNAPSHOT_RECEIPT_RECORD: &str = "molten-world-snapshot-receipt-v1";

const SNAPSHOT_DESCRIPTOR_ARITY: u64 = 9;
const COHORT_FACT_ARITY: u64 = 2;
const SNAPSHOT_COMPONENT_ARITY: u64 = 4;
const TYPED_ROOT_ARITY: u64 = 2;
const SYNCHRONIZATION_ARITY: u64 = 3;

#[derive(Debug, Clone)]
pub struct CanonicalCheckpointArtifact {
    pub artifact_ref: String,
    pub value: preserves::IOValue,
    pub bytes: Vec<u8>,
}

pub fn canonical_checkpoint_descriptor(
    descriptor: &CheckpointDescriptor,
) -> molten_node_host::error::Result<CanonicalCheckpointArtifact> {
    let report = validate_checkpoint(descriptor, &descriptor.cohort);
    if report.verdict != CompatibilityVerdict::Compatible {
        return Err(molten_node_host::error::Failure::invalid_harness(format!(
            "snapshot descriptor denied: {:?}",
            report.issues
        )));
    }
    let mut facts = descriptor.cohort.facts.clone();
    facts.sort_by_key(|fact| fact.kind);
    let mut components = descriptor.components.clone();
    components.sort_by_key(|component| component.kind);
    let value = molten_preserves_shell::record(SNAPSHOT_DESCRIPTOR_RECORD, vec![
        molten_preserves_shell::string(SNAPSHOT_DESCRIPTOR_SCHEMA),
        field("class", string(descriptor.class.as_str())),
        field("commit-ref", string(descriptor.commit_ref.as_str())),
        field("profile-ref", string(descriptor.profile_ref.as_str())),
        field("cohort-ref", string(descriptor.cohort.cohort_ref.as_str())),
        field(
            "cohort-facts",
            sequence(
                facts
                    .iter()
                    .map(|fact| record("cohort-fact", vec![string(fact.kind.as_str()), string(&fact.identity)]))
                    .collect(),
            ),
        ),
        field("components", sequence(components.iter().map(component_value).collect())),
        field("contains-live-handle", boolean(descriptor.contains_live_handle)),
        field(
            "synchronization",
            descriptor.synchronization.as_ref().map_or_else(
                || record("none", Vec::new()),
                |fact| {
                    record("some", vec![record("synchronization", vec![
                        string(fact.logical_commit_ref.as_str()),
                        string(fact.opaque_snapshot_ref.as_str()),
                        string(&fact.observation_ref),
                    ])])
                },
            ),
        ),
    ]);
    canonical(CheckpointDigestKind::Descriptor, value)
}

pub fn parse_canonical_checkpoint_descriptor(
    bytes: &[u8],
) -> molten_node_host::error::Result<(CheckpointDescriptor, CanonicalCheckpointArtifact)> {
    let decoded = molten_preserves_shell::strict_canonical_decode(bytes)?;
    let fields = molten_preserves_shell::simple_record_fields(
        &decoded.value,
        SNAPSHOT_DESCRIPTOR_RECORD,
        SNAPSHOT_DESCRIPTOR_ARITY,
    )?;
    let schema = molten_preserves_shell::required_string_field(&fields[0], "snapshot descriptor schema")?;
    if schema != SNAPSHOT_DESCRIPTOR_SCHEMA {
        return Err(molten_node_host::error::Failure::invalid_harness("unsupported snapshot descriptor schema"));
    }
    let class = CheckpointClass::parse(&required_named_string(&fields[1], "class")?).map_err(checkpoint_parse_issue)?;
    let commit_ref = molten_core::world_commit::WorldCommitRef::new(required_named_ref(&fields[2], "commit-ref")?)
        .map_err(|issue| {
            molten_node_host::error::Failure::invalid_harness(format!("invalid snapshot commit ref: {issue:?}"))
        })?;
    let profile_ref =
        molten_core::world_commit::SnapshotProfileRef::new(required_named_ref(&fields[3], "profile-ref")?).map_err(
            |issue| {
                molten_node_host::error::Failure::invalid_harness(format!("invalid snapshot profile ref: {issue:?}"))
            },
        )?;
    let cohort_ref = molten_core::world_commit::SnapshotCohortRef::new(required_named_ref(&fields[4], "cohort-ref")?)
        .map_err(|issue| {
        molten_node_host::error::Failure::invalid_harness(format!("invalid snapshot cohort ref: {issue:?}"))
    })?;
    let cohort_values = required_named_sequence(&fields[5], "cohort-facts", MAX_COHORT_FACTS)?;
    let facts = cohort_values.iter().map(parse_cohort_fact).collect::<molten_node_host::error::Result<Vec<_>>>()?;
    let component_values = required_named_sequence(&fields[6], "components", MAX_SNAPSHOT_COMPONENTS)?;
    let components =
        component_values.iter().map(parse_component).collect::<molten_node_host::error::Result<Vec<_>>>()?;
    let is_contains_live_handle = parse_named_boolean(&fields[7], "contains-live-handle")?;
    let synchronization = parse_synchronization(&fields[8])?;
    let descriptor = CheckpointDescriptor {
        class,
        commit_ref,
        profile_ref,
        cohort: CheckpointCohort { cohort_ref, facts },
        components,
        contains_live_handle: is_contains_live_handle,
        synchronization,
    };
    let canonical = canonical_checkpoint_descriptor(&descriptor)?;
    if canonical.bytes != decoded.canonical_bytes {
        return Err(molten_node_host::error::Failure::invalid_harness(
            "snapshot descriptor is canonical Preserves but not normalized snapshot order",
        ));
    }
    Ok((descriptor, canonical))
}

pub fn canonical_checkpoint_inventory(
    inventory: &CheckpointInventory,
) -> molten_node_host::error::Result<CanonicalCheckpointArtifact> {
    if inventory.required.len() > MAX_SNAPSHOT_COMPONENTS || inventory.observed.len() > MAX_SNAPSHOT_COMPONENTS {
        return Err(molten_node_host::error::Failure::invalid_harness("snapshot inventory exceeds component bound"));
    }
    let mut required = inventory.required.clone();
    required.sort();
    required.dedup();
    let mut observed = inventory.observed.clone();
    observed.sort_by_key(|component| component.kind);
    let value = record(SNAPSHOT_INVENTORY_RECORD, vec![
        string(SNAPSHOT_INVENTORY_SCHEMA),
        field("class", string(inventory.class.as_str())),
        field("required", sequence(required.iter().map(|kind| string(kind.as_str())).collect())),
        field("observed", sequence(observed.iter().map(component_value).collect())),
    ]);
    canonical(CheckpointDigestKind::Inventory, value)
}

pub fn canonical_checkpoint_compatibility(
    report: &CompatibilityReport,
) -> molten_node_host::error::Result<CanonicalCheckpointArtifact> {
    if report.issues.len() > MAX_SNAPSHOT_COMPONENTS + MAX_COHORT_FACTS {
        return Err(molten_node_host::error::Failure::invalid_harness(
            "snapshot compatibility issue count exceeds bound",
        ));
    }
    let mut issues = report.issues.clone();
    issues.sort();
    issues.dedup();
    let value = record(SNAPSHOT_COMPATIBILITY_RECORD, vec![
        string(SNAPSHOT_COMPATIBILITY_SCHEMA),
        field("verdict", string(report.verdict.as_str())),
        field("issues", sequence(issues.iter().map(issue_value).collect())),
        non_claims(),
    ]);
    canonical(CheckpointDigestKind::Compatibility, value)
}

pub fn canonical_checkpoint_restore_plan(
    plan: &CheckpointRestorePlan,
) -> molten_node_host::error::Result<CanonicalCheckpointArtifact> {
    if plan.steps.is_empty() || plan.steps.len() > MAX_SNAPSHOT_COMPONENTS {
        return Err(molten_node_host::error::Failure::invalid_harness("snapshot restore step count is invalid"));
    }
    let value = record(SNAPSHOT_RESTORE_PLAN_RECORD, vec![
        string(SNAPSHOT_RESTORE_PLAN_SCHEMA),
        field("commit-ref", string(plan.commit_ref.as_str())),
        field("class", string(plan.class.as_str())),
        field("steps", sequence(plan.steps.iter().map(|step| string(step.as_str())).collect())),
        field("activation-permitted", boolean(plan.activation_permitted)),
        non_claims(),
    ]);
    canonical(CheckpointDigestKind::RestorePlan, value)
}

pub fn canonical_checkpoint_clone_plan(
    plan: &ClonePlanRequest,
) -> molten_node_host::error::Result<CanonicalCheckpointArtifact> {
    validate_clone_plan(plan).map_err(|issues| {
        molten_node_host::error::Failure::invalid_harness(format!("snapshot clone plan denied: {issues:?}"))
    })?;
    let mut children = plan.children.clone();
    children.sort_by(|left, right| {
        (&left.memory_overlay, &left.device_overlay, &left.disk_overlay, &left.endpoint_overlay).cmp(&(
            &right.memory_overlay,
            &right.device_overlay,
            &right.disk_overlay,
            &right.endpoint_overlay,
        ))
    });
    let value = record(SNAPSHOT_CLONE_PLAN_RECORD, vec![
        string(SNAPSHOT_CLONE_PLAN_SCHEMA),
        field("parent-ref", string(plan.parent_ref.as_str())),
        field(
            "children",
            sequence(
                children
                    .iter()
                    .map(|child| {
                        record("clone-child", vec![
                            string(child.parent_ref.as_str()),
                            string(&child.memory_overlay.0),
                            string(&child.device_overlay.0),
                            string(&child.disk_overlay.0),
                            string(&child.endpoint_overlay.0),
                        ])
                    })
                    .collect(),
            ),
        ),
        non_claims(),
    ]);
    canonical(CheckpointDigestKind::ClonePlan, value)
}

pub fn canonical_checkpoint_receipt(
    receipt: &CheckpointReceipt,
) -> molten_node_host::error::Result<CanonicalCheckpointArtifact> {
    validate_checkpoint_receipt(receipt).map_err(|issues| {
        molten_node_host::error::Failure::invalid_harness(format!("snapshot receipt denied: {issues:?}"))
    })?;
    let value = record(SNAPSHOT_RECEIPT_RECORD, vec![
        string(SNAPSHOT_RECEIPT_SCHEMA),
        field("decision", string(receipt.decision.as_str())),
        field("descriptor-ref", string(&receipt.descriptor_ref)),
        field("compatibility-ref", string(&receipt.compatibility_ref)),
        field("restore-plan-ref", optional_ref(receipt.restore_plan_ref.as_deref())),
        field("clone-plan-ref", optional_ref(receipt.clone_plan_ref.as_deref())),
        field("current-admission-ref", optional_ref(receipt.current_admission_ref.as_deref())),
        field("issues", sequence(receipt.issues.iter().map(string).collect())),
        non_claims(),
    ]);
    canonical(CheckpointDigestKind::Receipt, value)
}

fn parse_cohort_fact(value: &preserves::Value<preserves::IOValue>) -> molten_node_host::error::Result<CohortFact> {
    let value = molten_preserves_shell::value_to_iovalue(value);
    let fields = molten_preserves_shell::simple_record_fields(&value, "cohort-fact", COHORT_FACT_ARITY)?;
    let kind_text = molten_preserves_shell::required_string_field(&fields[0], "snapshot cohort fact kind")?;
    let kind = CohortFactKind::parse(&kind_text).map_err(checkpoint_parse_issue)?;
    let identity = molten_preserves_shell::required_content_ref_string(&fields[1], "snapshot cohort fact identity")?;
    Ok(CohortFact { kind, identity })
}

fn parse_component(
    value: &preserves::Value<preserves::IOValue>,
) -> molten_node_host::error::Result<CheckpointComponent> {
    let value = molten_preserves_shell::value_to_iovalue(value);
    let fields = molten_preserves_shell::simple_record_fields(&value, "snapshot-component", SNAPSHOT_COMPONENT_ARITY)?;
    let kind_text = molten_preserves_shell::required_string_field(&fields[0], "snapshot component kind")?;
    let kind = CheckpointComponentKind::parse(&kind_text).map_err(checkpoint_parse_issue)?;
    let identity = molten_preserves_shell::required_content_ref_string(&fields[1], "snapshot component identity")?;
    let root = parse_optional_root(&fields[2])?;
    let owner_text = molten_preserves_shell::required_string_field(&fields[3], "snapshot component owner")?;
    let owner = ComponentOwner::parse(&owner_text).map_err(checkpoint_parse_issue)?;
    Ok(CheckpointComponent {
        kind,
        identity,
        root,
        owner,
    })
}

fn parse_optional_root(
    value: &preserves::Value<preserves::IOValue>,
) -> molten_node_host::error::Result<Option<molten_core::world_commit::RevisionRootRef>> {
    let value = molten_preserves_shell::value_to_iovalue(value);
    if value.collect_simple_record("none", Some(0)).is_some() {
        return Ok(None);
    }
    let fields = value.collect_simple_record("some", Some(1)).ok_or_else(|| {
        molten_node_host::error::Failure::invalid_harness("snapshot root must be <none> or <some ROOT>")
    })?;
    let root_value = molten_preserves_shell::value_to_iovalue(&fields[0]);
    let root_fields = molten_preserves_shell::simple_record_fields(&root_value, "typed-root", TYPED_ROOT_ARITY)?;
    let kind_text = molten_preserves_shell::required_string_field(&root_fields[0], "snapshot root kind")?;
    let kind = molten_core::world_commit::RootKind::parse(&kind_text)
        .map_err(|_| molten_node_host::error::Failure::invalid_harness("unsupported snapshot root kind"))?;
    let reference = molten_preserves_shell::required_content_ref_string(&root_fields[1], "snapshot root ref")?;
    molten_core::world_commit::RevisionRootRef::parse(kind, reference).map(Some).map_err(|issue| {
        molten_node_host::error::Failure::invalid_harness(format!("invalid snapshot root ref: {issue:?}"))
    })
}
