use molten_core::world_snapshot::*;

use super::super::*;

const DIGEST_HEX_LENGTH: usize = 64;

fn digest(byte: char) -> String {
    format!("blake3:{}", byte.to_string().repeat(DIGEST_HEX_LENGTH))
}

fn portable_descriptor() -> CheckpointDescriptor {
    let facts: Vec<_> = LOGICAL_COHORT_FACTS
        .iter()
        .map(|kind| CohortFact {
            kind: *kind,
            identity: digest('c'),
        })
        .collect();
    let components: Vec<_> = LOGICAL_COMPONENTS
        .iter()
        .map(|kind| CheckpointComponent {
            kind: *kind,
            identity: digest('d'),
            root: kind.root_kind().map(|root_kind| {
                molten_core::world_commit::RevisionRootRef::parse(root_kind, digest('d')).expect("valid root")
            }),
            owner: ComponentOwner::Molten,
        })
        .collect();
    debug_assert_eq!(facts.len(), LOGICAL_COHORT_FACTS.len());
    debug_assert_eq!(components.len(), LOGICAL_COMPONENTS.len());
    CheckpointDescriptor {
        class: CheckpointClass::Logical,
        commit_ref: molten_core::world_commit::WorldCommitRef::new(digest('a')).expect("valid commit"),
        profile_ref: molten_core::world_commit::SnapshotProfileRef::new(digest('b')).expect("valid profile"),
        cohort: CheckpointCohort {
            cohort_ref: molten_core::world_commit::SnapshotCohortRef::new(digest('c')).expect("valid cohort"),
            facts,
        },
        components,
        contains_live_handle: false,
        synchronization: None,
    }
}

#[test]
fn canonical_checkpoint_records_are_stable_and_domain_separated() {
    let descriptor = portable_descriptor();
    let first = canonical_checkpoint_descriptor(&descriptor).expect("descriptor");
    let repeated = canonical_checkpoint_descriptor(&descriptor).expect("repeated descriptor");
    let inventory = canonical_checkpoint_inventory(&inventory_for(&descriptor)).expect("inventory");
    assert_eq!(first.artifact_ref, repeated.artifact_ref);
    assert_eq!(first.bytes, repeated.bytes);
    let (parsed, parsed_canonical) =
        parse_canonical_checkpoint_descriptor(&first.bytes).expect("parse canonical descriptor");
    assert_eq!(parsed, descriptor);
    assert_eq!(parsed_canonical.artifact_ref, first.artifact_ref);
    assert_ne!(first.artifact_ref, inventory.artifact_ref);

    let report = validate_checkpoint(&descriptor, &descriptor.cohort);
    let compatibility = canonical_checkpoint_compatibility(&report).expect("compatibility");
    let plan = plan_recover(&descriptor, &descriptor.cohort, CurrentAdmission::Admitted).expect("restore plan");
    let restore = canonical_checkpoint_restore_plan(&plan).expect("canonical restore");
    assert_ne!(compatibility.artifact_ref, restore.artifact_ref);
}

#[test]
fn canonical_descriptor_normalizes_input_order() {
    let first_descriptor = portable_descriptor();
    let mut reordered = first_descriptor.clone();
    reordered.components.reverse();
    reordered.cohort.facts.reverse();
    let first = canonical_checkpoint_descriptor(&first_descriptor).expect("first descriptor");
    let second = canonical_checkpoint_descriptor(&reordered).expect("reordered descriptor");
    assert_eq!(first.bytes, second.bytes);
    assert_eq!(first.artifact_ref, second.artifact_ref);
}

#[test]
fn denied_receipt_cannot_overclaim_a_restore_plan() {
    let receipt = CheckpointReceipt {
        decision: CheckpointReceiptDecision::Denied,
        descriptor_ref: digest('1'),
        compatibility_ref: digest('2'),
        restore_plan_ref: Some(digest('3')),
        clone_plan_ref: None,
        current_admission_ref: None,
        issues: Vec::new(),
        non_claims: SNAPSHOT_NON_CLAIMS.iter().map(ToString::to_string).collect(),
    };
    let issue = canonical_checkpoint_receipt(&receipt).expect_err("denied receipt requires one bounded issue");
    assert!(issue.to_string().contains("snapshot receipt denied"));
}

#[derive(Default)]
struct Materializer {
    unavailable: Option<CheckpointComponentKind>,
}

impl SnapshotMaterializationPort for Materializer {
    fn observe_component(
        &mut self,
        component: &CheckpointComponent,
    ) -> molten_node_host::error::Result<CheckpointMaterializationObservation> {
        Ok(CheckpointMaterializationObservation {
            component_identity: component.identity.clone(),
            observation_ref: digest('4'),
            available: self.unavailable != Some(component.kind),
            identity_verified: true,
        })
    }
}

struct Authority {
    observations: std::collections::VecDeque<CheckpointAdmissionObservation>,
}

impl CurrentSnapshotAdmissionPort for Authority {
    fn observe_current(
        &mut self,
        _descriptor: &CheckpointDescriptor,
        _descriptor_ref: &str,
        _destination: &CheckpointCohort,
    ) -> molten_node_host::error::Result<CheckpointAdmissionObservation> {
        self.observations
            .pop_front()
            .ok_or_else(|| molten_node_host::error::Failure::invalid_harness("missing authority observation"))
    }
}

#[derive(Default)]
struct Handles {
    calls: usize,
}

impl SnapshotHostHandlePort for Handles {
    fn recreate_handles(&mut self, _descriptor_ref: &str) -> molten_node_host::error::Result<String> {
        self.calls += 1;
        Ok(digest('5'))
    }
}

#[derive(Default)]
struct Runtime {
    restored: Vec<CheckpointRestoreStep>,
    activated: bool,
}

impl LogicalSnapshotRestorePort for Runtime {
    fn restore_component(
        &mut self,
        step: CheckpointRestoreStep,
        _component: &CheckpointComponent,
        _materialization: &CheckpointMaterializationObservation,
    ) -> molten_node_host::error::Result<CheckpointStepObservation> {
        self.restored.push(step);
        Ok(CheckpointStepObservation {
            step,
            observation_ref: digest('6'),
        })
    }

    fn activate(&mut self, _descriptor_ref: &str) -> molten_node_host::error::Result<String> {
        self.activated = true;
        Ok(digest('7'))
    }
}

#[derive(Default)]
struct Receipts {
    published: Vec<String>,
}

impl SnapshotReceiptPort for Receipts {
    fn publish_receipt(&mut self, receipt_ref: &str, canonical_bytes: &[u8]) -> molten_node_host::error::Result<()> {
        assert!(!canonical_bytes.is_empty());
        self.published.push(receipt_ref.to_string());
        Ok(())
    }
}

fn admission(
    descriptor: &CheckpointDescriptor,
    descriptor_ref: &str,
    generation: u64,
) -> CheckpointAdmissionObservation {
    CheckpointAdmissionObservation {
        admission_ref: digest('8'),
        descriptor_ref: descriptor_ref.to_string(),
        profile_ref: descriptor.profile_ref.as_str().to_string(),
        cohort_ref: descriptor.cohort.cohort_ref.as_str().to_string(),
        generation,
        allowed: true,
    }
}

#[test]
fn portable_restore_rechecks_authority_and_publishes_receipt_last() {
    const INITIAL_GENERATION: u64 = 4;
    const FINAL_GENERATION: u64 = 5;
    const LOGICAL_STATE_RESTORE_COUNT: usize = 7;
    let descriptor = portable_descriptor();
    let descriptor_ref = canonical_checkpoint_descriptor(&descriptor).expect("descriptor").artifact_ref;
    let mut materialization = Materializer::default();
    let mut authority = Authority {
        observations: std::collections::VecDeque::from([
            admission(&descriptor, &descriptor_ref, INITIAL_GENERATION),
            admission(&descriptor, &descriptor_ref, FINAL_GENERATION),
        ]),
    };
    let mut handles = Handles::default();
    let mut runtime = Runtime::default();
    let mut receipts = Receipts::default();
    let outcome = restore_logical_checkpoint(&descriptor, &descriptor.cohort, LogicalCheckpointPorts {
        materialization: &mut materialization,
        admission: &mut authority,
        handles: &mut handles,
        runtime: &mut runtime,
        receipts: &mut receipts,
    })
    .expect("logical restore");
    assert_eq!(runtime.restored.len(), LOGICAL_STATE_RESTORE_COUNT);
    assert!(runtime.activated);
    assert_eq!(handles.calls, 1);
    assert_eq!(receipts.published, vec![outcome.receipt.artifact_ref]);
    assert!(authority.observations.is_empty());
}

#[test]
fn stale_recheck_and_unavailable_component_never_activate() {
    const FRESH_GENERATION: u64 = 2;
    const STALE_GENERATION: u64 = 1;
    let descriptor = portable_descriptor();
    let descriptor_ref = canonical_checkpoint_descriptor(&descriptor).expect("descriptor").artifact_ref;
    let mut materialization = Materializer::default();
    let mut authority = Authority {
        observations: std::collections::VecDeque::from([
            admission(&descriptor, &descriptor_ref, FRESH_GENERATION),
            admission(&descriptor, &descriptor_ref, STALE_GENERATION),
        ]),
    };
    let mut handles = Handles::default();
    let mut runtime = Runtime::default();
    let mut receipts = Receipts::default();
    let denied = restore_logical_checkpoint(&descriptor, &descriptor.cohort, LogicalCheckpointPorts {
        materialization: &mut materialization,
        admission: &mut authority,
        handles: &mut handles,
        runtime: &mut runtime,
        receipts: &mut receipts,
    });
    assert!(denied.is_err());
    assert!(!runtime.activated);
    assert!(receipts.published.is_empty());

    let mut unavailable = Materializer {
        unavailable: Some(CheckpointComponentKind::Tasks),
    };
    let mut authority = Authority {
        observations: std::collections::VecDeque::from([admission(&descriptor, &descriptor_ref, FRESH_GENERATION)]),
    };
    let mut handles = Handles::default();
    let mut runtime = Runtime::default();
    let mut receipts = Receipts::default();
    let denied = restore_logical_checkpoint(&descriptor, &descriptor.cohort, LogicalCheckpointPorts {
        materialization: &mut unavailable,
        admission: &mut authority,
        handles: &mut handles,
        runtime: &mut runtime,
        receipts: &mut receipts,
    });
    assert!(denied.is_err());
    assert!(runtime.restored.is_empty());
    assert!(!runtime.activated);
    assert_eq!(handles.calls, 0);
    assert!(receipts.published.is_empty());
}
