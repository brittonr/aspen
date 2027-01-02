//! The workload's canonical operations and the content refs that carry them through Raft.
//!
//! Every client operation has one canonical identity on both paths. The Raft log carries it as a
//! request ref, a command content ref, and the workload's command schema ref; a recovery marker
//! carries its own schema ref, so the command projection of a log skips election no-ops and
//! markers.

pub(in super::super) const APPLICATION_SCHEMA: &str = "fastpath-sim-application-v1";
pub(in super::super) const COMMAND_SCHEMA: &str = "fastpath-sim-point-key-v1";
pub(in super::super) const ENGINE_EPOCH: u64 = 1;
pub(in super::super) const EXTENSION_GENERATION: u64 = 1;
const SESSION_COUNT: u32 = 2;
const FIRST_SESSION_SEQUENCE: u64 = 1;

/// The id of replica `index`.
pub(in super::super) fn node_id(index: usize) -> String {
    format!("node-{index}")
}

/// The id of workload operation `index`.
pub(in super::super) fn operation_id(index: usize) -> String {
    format!("op-{index}")
}

/// One client operation: its canonical identity and the command the classifier sees.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorkloadOperation {
    pub identity: molten_fastpath_core::quorate::OperationIdentity,
    pub command: molten_fastpath_core::acceleration::charter::BoundCommand,
    pub request_ref: String,
    pub command_content_ref: String,
}

/// Operation `index`: two client sessions alternate, and keys cycle so neighbours may conflict.
pub fn workload_operation(index: u32) -> WorkloadOperation {
    let session = index % SESSION_COUNT;
    let sequence = (u64::from(index / SESSION_COUNT)).saturating_add(FIRST_SESSION_SEQUENCE);
    let identity = molten_fastpath_core::quorate::OperationIdentity {
        command_ref: format!("command-{index}"),
        session_ref: format!("session-{session}"),
        session_sequence: sequence,
        group_ref: "fastpath-sim-group".to_owned(),
        extension_generation: EXTENSION_GENERATION,
        application_schema_ref: APPLICATION_SCHEMA.to_owned(),
        policy_ref: "fastpath-sim-policy".to_owned(),
        authority_ref: "fastpath-sim-authority".to_owned(),
        resource_ref: "fastpath-sim-resources".to_owned(),
        engine_epoch: ENGINE_EPOCH,
    };
    let command = molten_fastpath_core::acceleration::charter::BoundCommand {
        command_ref: identity.command_ref.clone(),
        application_schema_ref: APPLICATION_SCHEMA.to_owned(),
        command_schema_ref: COMMAND_SCHEMA.to_owned(),
        shape: molten_fastpath_core::commute::CommandShape::Put {
            key: format!("key-{}", index % super::super::model::config::WORKLOAD_KEY_COUNT),
            value_ref: format!("value-{index}"),
        },
    };
    let request_ref = crate::fabric_simulation::blake3_ref(
        format!("fastpath-sim-request\n{}\n{}", identity.session_ref, identity.session_sequence).as_bytes(),
    );
    let command_content_ref = command_content_ref(&identity.command_ref);
    debug_assert!(!request_ref.is_empty());
    debug_assert!(!command_content_ref.is_empty());
    WorkloadOperation {
        identity,
        command,
        request_ref,
        command_content_ref,
    }
}

fn command_content_ref(command_ref: &str) -> String {
    crate::fabric_simulation::blake3_ref(format!("fastpath-sim-command\n{command_ref}").as_bytes())
}

/// The schema ref of every workload command entry in the Raft log.
pub(in super::super) fn command_schema_ref() -> String {
    crate::fabric_simulation::blake3_ref(b"fastpath-sim-command-schema")
}

/// The schema ref of every recovery marker entry in the Raft log.
pub(in super::super) fn marker_schema_ref() -> String {
    crate::fabric_simulation::blake3_ref(b"fastpath-sim-recovery-marker-schema")
}

/// The request and command refs of a marker's Raft entry.
pub(in super::super) fn marker_refs(
    marker: &molten_fastpath_core::acceleration::recover::RecoveryMarker,
) -> (String, String) {
    let reference = marker.reference();
    let request_ref =
        crate::fabric_simulation::blake3_ref(format!("fastpath-sim-marker-request\n{reference}").as_bytes());
    (request_ref, command_content_ref(&reference))
}

/// The point-key classifier contract every acceptance log binds.
pub(in super::super) fn classifier_contract() -> molten_fastpath_core::acceleration::charter::ConflictClassifierContract
{
    molten_fastpath_core::acceleration::charter::ConflictClassifierContract {
        contract_ref: "fastpath-sim-classifier-contract".to_owned(),
        version: molten_fastpath_core::acceleration::charter::CLASSIFIER_CONTRACT_VERSION,
        owner_extension_ref: "fastpath-sim-extension".to_owned(),
        application_schema_ref: APPLICATION_SCHEMA.to_owned(),
        command_schema_ref: COMMAND_SCHEMA.to_owned(),
        classifier: molten_fastpath_core::acceleration::charter::ClassifierKind::PointKeyV1,
    }
}
