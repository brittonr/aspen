use super::super::*;

pub(in super::super) type IoValue = preserves::IOValue;
pub(in super::super) type Failure = crate::failures::Failure;
pub(in super::super) type Result<T> = crate::failures::Result<T>;
pub(in super::super) type Record<T> = preserves::Record<T>;
pub(in super::super) type Value<T> = preserves::Value<T>;

pub(in super::super) type OrderedMap<K, V> = std::collections::BTreeMap<K, V>;
pub(in super::super) type OrderedSet<T> = std::collections::BTreeSet<T>;

pub(in super::super) const VM_EVIDENCE_VALIDATION_SCHEMA: &str = "molten.testing.nixos-vm.evidence-validation.v1";
pub(in super::super) const VM_EVIDENCE_MANIFEST_SCHEMA: &str = "molten.testing.nixos-vm.evidence-manifest.v1";
pub(in super::super) const VM_FAULT_DESCRIPTOR_SCHEMA: &str = "molten.testing.nixos-vm.fault-descriptor.v1";
pub(in super::super) const VM_FAULT_RECEIPT_SCHEMA: &str = "molten.testing.nixos-vm.fault-receipt.v1";
pub(in super::super) const VM_FAULT_VALIDATION_SCHEMA: &str = "molten.testing.nixos-vm.fault-validation.v1";
pub(in super::super) const VM_FAULT_MIN_DURATION_MILLIS: u64 = 1;
pub(in super::super) const TOPOLOGY_ARITY: usize = 7;
pub(in super::super) const TOPOLOGY_SCHEMA_INDEX: usize = 0;
pub(in super::super) const TOPOLOGY_NODES_INDEX: usize = 1;
pub(in super::super) const TOPOLOGY_PACKAGE_INDEX: usize = 2;
pub(in super::super) const TOPOLOGY_NETWORK_INDEX: usize = 3;
pub(in super::super) const TOPOLOGY_CAVEATS_INDEX: usize = 5;
pub(in super::super) const NODE_EVIDENCE_ARITY: usize = 11;
pub(in super::super) const NODE_SCHEMA_INDEX: usize = 0;
pub(in super::super) const NODE_NAME_INDEX: usize = 1;
pub(in super::super) const NODE_STATE_ROOT_INDEX: usize = 2;
pub(in super::super) const NODE_STARTUP_INDEX: usize = 4;
pub(in super::super) const NODE_HEALTH_INDEX: usize = 5;
pub(in super::super) const NODE_CONTROL_LOOP_INDEX: usize = 6;
pub(in super::super) const NODE_HEARTBEAT_INDEX: usize = 7;
pub(in super::super) const NODE_LOGS_INDEX: usize = 9;
pub(in super::super) const TEST_RUN_ARITY: usize = 12;
pub(in super::super) const TEST_RUN_SCHEMA_INDEX: usize = 0;
pub(in super::super) const TEST_RUN_DECISION_INDEX: usize = 1;
pub(in super::super) const TEST_RUN_TOPOLOGY_INDEX: usize = 2;
pub(in super::super) const TEST_RUN_NODE_EVIDENCE_INDEX: usize = 5;
pub(in super::super) const TEST_RUN_CHILDREN_INDEX: usize = 6;
pub(in super::super) const TEST_RUN_REPLAY_INDEX: usize = 7;
pub(in super::super) const TEST_RUN_LOGS_INDEX: usize = 9;
pub(in super::super) const TEST_RUN_CAVEATS_INDEX: usize = 10;
pub(in super::super) const FAULT_DESCRIPTOR_ARITY: usize = 13;
pub(in super::super) const FAULT_DESCRIPTOR_SCHEMA_INDEX: usize = 0;
pub(in super::super) const FAULT_DESCRIPTOR_ID_INDEX: usize = 1;
pub(in super::super) const FAULT_DESCRIPTOR_TOPOLOGY_INDEX: usize = 2;
pub(in super::super) const FAULT_DESCRIPTOR_TARGET_NODE_INDEX: usize = 3;
pub(in super::super) const FAULT_DESCRIPTOR_KIND_INDEX: usize = 5;
pub(in super::super) const FAULT_DESCRIPTOR_EXPECTED_INDEX: usize = 7;
pub(in super::super) const FAULT_DESCRIPTOR_DURATION_INDEX: usize = 8;
pub(in super::super) const FAULT_DESCRIPTOR_CAVEATS_INDEX: usize = 11;
pub(in super::super) const FAULT_RECEIPT_ARITY: usize = 13;
pub(in super::super) const FAULT_RECEIPT_SCHEMA_INDEX: usize = 0;
pub(in super::super) const FAULT_RECEIPT_DECISION_INDEX: usize = 1;
pub(in super::super) const FAULT_RECEIPT_DESCRIPTOR_INDEX: usize = 2;
pub(in super::super) const FAULT_RECEIPT_HOST_SUPPORT_INDEX: usize = 3;
pub(in super::super) const FAULT_RECEIPT_PRE_INDEX: usize = 4;
pub(in super::super) const FAULT_RECEIPT_INJECTION_INDEX: usize = 5;
pub(in super::super) const FAULT_RECEIPT_CHILDREN_INDEX: usize = 6;
pub(in super::super) const FAULT_RECEIPT_POST_INDEX: usize = 7;
pub(in super::super) const FAULT_RECEIPT_REPLAY_INDEX: usize = 8;
pub(in super::super) const FAULT_RECEIPT_DIAGNOSTICS_INDEX: usize = 9;
pub(in super::super) const FAULT_RECEIPT_LOGS_INDEX: usize = 10;
pub(in super::super) const FAULT_RECEIPT_CAVEATS_INDEX: usize = 11;
pub(in super::super) const SOAK_RUN_DECISION_INDEX: usize = 1;
pub(in super::super) const SOAK_RUN_TOPOLOGY_INDEX: usize = 3;
pub(in super::super) const SOAK_RUN_NODE_EVIDENCE_INDEX: usize = 5;
pub(in super::super) const SOAK_RUN_REPLAY_INDEX: usize = 15;
pub(in super::super) const SOAK_RUN_CAVEATS_INDEX: usize = 18;
/// Derived shard layout (schema `shard-run.v2`); the label is unchanged so artifact kinds stay
/// stable.
pub(in super::super) const SHARD_RUN_ARITY: usize = 18;
/// Obsolete claimed-pass layout (schema `shard-run.v1`); never admissible evidence.
pub(in super::super) const LEGACY_SHARD_RUN_ARITY: usize = 15;
pub(in super::super) const SHARD_RUN_DECISION_INDEX: usize = 1;
pub(in super::super) const NODE_IDENTITY_INDEX: usize = 3;
pub(in super::super) const AGGREGATE_ARITY: usize = 11;
pub(in super::super) const AGGREGATE_DECISION_INDEX: usize = 1;
pub(in super::super) const MAX_VM_VALIDATION_ITEMS: usize = 512;
pub(in super::super) const CHILD_RECEIPT_CLASSES: &[&str] = &[
    "nixos-vm-fault-receipt-v1",
    "nixos-vm-network-control-probe-v1",
    "nixos-vm-test-run-v1",
    "nixos-vm-shard-run-v1",
    "nixos-vm-aggregate-receipt-v1",
];
pub(in super::super) const UNKNOWN_CHILD_DECISION: &str = "unknown";
const _: () = assert!(MAX_VM_VALIDATION_ITEMS > 0);

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NixosVmEvidenceInput<'a> {
    pub topology_value: &'a IoValue,
    pub node_evidence_values: &'a [IoValue],
    pub test_run_value: &'a IoValue,
    pub prod_soak_values: &'a [IoValue],
    pub child_artifact_values: &'a [IoValue],
    pub expected_nodes: &'a [String],
    pub expected_package_ref: Option<&'a str>,
    pub expected_child_refs: &'a [String],
    pub expected_child_receipts: &'a [NixosVmExpectedChildReceipt],
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NixosVmExpectedChildReceipt {
    pub child_ref: String,
    pub receipt_class: String,
    pub decision: String,
    pub node_id: Option<String>,
    pub peer_id: Option<String>,
    pub operation_id: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NixosVmEvidence {
    pub decision: String,
    pub diagnostics: Vec<String>,
    pub topology_ref: String,
    pub node_evidence_refs: Vec<String>,
    pub test_run_ref: String,
    pub prod_soak_refs: Vec<String>,
    pub validation_ref: String,
    pub value: IoValue,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NixosVmFaultEvidenceInput<'a> {
    pub topology_value: &'a IoValue,
    pub descriptor_values: &'a [IoValue],
    pub receipt_values: &'a [IoValue],
    pub attempt_value: Option<&'a IoValue>,
    pub pre_observation_value: Option<&'a IoValue>,
    pub post_observation_value: Option<&'a IoValue>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NixosVmFaultEvidence {
    pub decision: String,
    pub diagnostics: Vec<String>,
    pub topology_ref: String,
    pub descriptor_refs: Vec<String>,
    pub receipt_refs: Vec<String>,
    pub validation_ref: String,
    pub value: IoValue,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VmEvidenceManifestEntry {
    pub path: String,
    pub kind: String,
    pub content_ref: String,
    pub diagnostic_only: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VmEvidenceManifestRequiredArtifact {
    pub kind: String,
    pub content_ref: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VmEvidenceManifestInput<'a> {
    pub entries: &'a [VmEvidenceManifestEntry],
    pub required_artifacts: &'a [VmEvidenceManifestRequiredArtifact],
    pub caveats: &'a [String],
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VmEvidenceManifest {
    pub decision: String,
    pub diagnostics: Vec<String>,
    pub manifest_ref: String,
    pub value: IoValue,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(in super::super) struct ParsedTopology {
    pub(in super::super) nodes: Vec<String>,
    pub(in super::super) package_ref: String,
    pub(in super::super) package_path: String,
    pub(in super::super) network: String,
    pub(in super::super) caveats: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(in super::super) struct ParsedNodeEvidence {
    pub(in super::super) node: String,
    pub(in super::super) state_root: String,
    pub(in super::super) identity_ref: Option<String>,
    pub(in super::super) startup_ref: String,
    pub(in super::super) health_ref: String,
    pub(in super::super) control_loop_ref: String,
    pub(in super::super) heartbeat_ref: String,
    pub(in super::super) log_refs: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(in super::super) struct ParsedTestRun {
    pub(in super::super) decision: String,
    pub(in super::super) topology_ref: String,
    pub(in super::super) node_evidence_refs: Vec<String>,
    pub(in super::super) child_refs: Vec<String>,
    pub(in super::super) replay_status: String,
    pub(in super::super) log_refs: Vec<String>,
    pub(in super::super) caveats: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(in super::super) struct ParsedChildReceipt {
    pub(in super::super) child_ref: String,
    pub(in super::super) receipt_class: String,
    pub(in super::super) decision: String,
    pub(in super::super) node_id: Option<String>,
    pub(in super::super) peer_id: Option<String>,
    pub(in super::super) operation_id: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(in super::super) struct ParsedProdSoakRun {
    pub(in super::super) decision: String,
    pub(in super::super) topology_ref: String,
    pub(in super::super) node_evidence_refs: Vec<String>,
    pub(in super::super) replay_status: String,
    pub(in super::super) caveats: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(in super::super) struct ParsedFaultDescriptor {
    pub(in super::super) id: String,
    pub(in super::super) topology_ref: String,
    pub(in super::super) target_node: String,
    pub(in super::super) fault_kind: String,
    pub(in super::super) command_profile: String,
    pub(in super::super) expected_outcome: String,
    pub(in super::super) duration_millis: u64,
    pub(in super::super) caveats: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(in super::super) struct ParsedFaultReceipt {
    pub(in super::super) decision: String,
    pub(in super::super) descriptor_ref: String,
    pub(in super::super) host_support: String,
    pub(in super::super) pre_fault_refs: Vec<String>,
    pub(in super::super) injection_refs: Vec<String>,
    pub(in super::super) child_refs: Vec<String>,
    pub(in super::super) post_fault_refs: Vec<String>,
    pub(in super::super) replay_status: String,
    pub(in super::super) diagnostics: Vec<String>,
    pub(in super::super) log_refs: Vec<String>,
    pub(in super::super) caveats: Vec<String>,
}

pub fn validate_nixos_vm_evidence(input: &NixosVmEvidenceInput<'_>) -> Result<NixosVmEvidence> {
    let topology = parse_topology(input.topology_value)?;
    let topology_ref = crate::codec::canonical_hash(input.topology_value)?;
    let parsed_nodes = parse_node_evidence_values(input.node_evidence_values)?;
    let node_evidence_refs = canonical_refs(input.node_evidence_values)?;
    let test_run = parse_test_run(input.test_run_value)?;
    let test_run_ref = crate::codec::canonical_hash(input.test_run_value)?;
    let prod_soaks = parse_prod_soaks(input.prod_soak_values)?;
    let prod_soak_refs = canonical_refs(input.prod_soak_values)?;
    let child_artifacts = parse_child_receipts(input.child_artifact_values)?;
    let child_artifact_refs = child_artifacts.iter().map(|artifact| artifact.child_ref.clone()).collect::<Vec<_>>();
    let diagnostics = diagnostics(Context {
        topology: &topology,
        topology_ref: &topology_ref,
        nodes: &parsed_nodes,
        node_refs: &node_evidence_refs,
        test_run: &test_run,
        prod_soaks: &prod_soaks,
        child_artifacts: &child_artifacts,
        expected_nodes: input.expected_nodes,
        expected_package_ref: input.expected_package_ref,
        expected_child_refs: input.expected_child_refs,
        expected_child_receipts: input.expected_child_receipts,
    })?;
    let decision = if diagnostics.is_empty() { "pass" } else { "deny" }.to_string();
    let value = vm_evidence_value(ValueInput {
        decision: &decision,
        diagnostics: &diagnostics,
        topology_ref: &topology_ref,
        node_evidence_refs: &node_evidence_refs,
        test_run_ref: &test_run_ref,
        prod_soak_refs: &prod_soak_refs,
        child_artifact_refs: &child_artifact_refs,
    })?;
    let validation_ref = crate::codec::canonical_hash(&value)?;
    debug_assert_eq!(parsed_nodes.len(), node_evidence_refs.len());
    debug_assert_eq!(prod_soaks.len(), prod_soak_refs.len());
    Ok(NixosVmEvidence {
        decision,
        diagnostics,
        topology_ref,
        node_evidence_refs,
        test_run_ref,
        prod_soak_refs,
        validation_ref,
        value,
    })
}
