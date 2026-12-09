//! Tests of the live fast-path shell, by plan risk (`fastpath-plan.md` §3):
//! - (3) persist before acknowledge, with a durable Redb restart: `durable`;
//! - (4) receive-to-propose order and the reordering buffer: `order`;
//! - (5) term, fencing, mixed-view, and command-position mapping: `views`;
//! - (6) recovery before new-view work, across cascading view changes, and (7) deduplication of
//!   recovered commands through the committed-command ledger: `recovery`;
//! - (8) disabled-path equivalence against a scoped live replica: `disabled`;
//! - the 65,536-operation tracking bound failing closed to the original path: `limits`;
//! - the wire, the fast-path ALPN, and the evidence run directory: `wire`, `alpn`, `evidence`;
//! - an admitted loopback-harness service end to end, only where D1 compiles it: `harness`;
//! - supervision (crash, restart, budget exhaustion, drain), the time port and telemetry feeding
//!   the router, rollback and aggregate evidence, and the three- and five-replica service profiles'
//!   explicit denials: `restart`, `drain`, `gauges`, `rollback`, `profiles`, over the fixtures
//!   `rig` and `mesh`;
//! - the time port's horizon and the telemetry shell's resource caps: `caps`.

#![cfg_attr(
    molten_nightly,
    allow(
        tigerstyle::non_trait_imports,
        tigerstyle::path_segment_repetition,
        reason = "tests name the synthetic replicas and the fast-path concepts they exercise explicitly"
    )
)]
#![cfg_attr(
    molten_nightly,
    allow(
        tigerstyle::unbounded_collection_growth,
        reason = "synthetic scenario logs grow only over bounded routing rounds and fixed workloads"
    )
)]

// The per-risk test files live under `shell/risks/` and the supervised-service tests and their
// fixtures under `shell/supervised/`; the fixtures (`cluster`, `solo`) and the wire, ALPN,
// evidence, harness, and cap tests stay in `shell/`. The module paths stay flat.
mod alpn;
mod caps;
mod cluster;
#[path = "shell/risks/disabled.rs"]
mod disabled;
#[path = "shell/supervised/drain.rs"]
mod drain;
#[path = "shell/risks/durable.rs"]
mod durable;
mod evidence;
#[path = "shell/supervised/gauges.rs"]
mod gauges;
mod harness;
#[path = "shell/risks/limits.rs"]
mod limits;
#[path = "shell/supervised/mesh.rs"]
mod mesh;
#[path = "shell/risks/order.rs"]
mod order;
#[path = "shell/supervised/profiles.rs"]
mod profiles;
#[path = "shell/risks/recovery.rs"]
mod recovery;
#[path = "shell/supervised/restart.rs"]
mod restart;
#[path = "shell/supervised/rig.rs"]
mod rig;
#[path = "shell/supervised/rollback.rs"]
mod rollback;
mod solo;
#[path = "shell/risks/views.rs"]
mod views;
mod wire;

type Operation = molten_fastpath_core::quorate::OperationIdentity;
type Command = molten_fastpath_core::acceleration::charter::BoundCommand;
type Contract = molten_fastpath_core::acceleration::charter::ConflictClassifierContract;
type Envelope = molten_fastpath_core::acceleration::blueprint::ResourceEnvelope;
type Record = molten_fastpath_core::acceleration::accept::AcceptanceRecord;
type RouteDecision = molten_fastpath_core::acceleration::helm::RouteDecision;
type Node<B> = crate::fabric_consistency::fastpath::shell::FastPathNode<MemoryAcceptance, B, FixedRoute>;
type Fifo = crate::fabric_consistency::fastpath::shell::FifoProposals;

const APPLICATION_SCHEMA: &str = "molten-kv-application-v1";
const RESOURCE_BOUND: u32 = 4;
const EXTENSION_GENERATION: u64 = 1;
const ENGINE_EPOCH: u64 = 1;
const MAX_TRACKED: usize = crate::fabric_consistency::fastpath::shell::MAX_TRACKED_OPERATIONS;

fn test_ref(label: &str) -> String {
    crate::preserves_rail::canonical_hash(&crate::preserves_rail::record("fastpath-shell-test-ref", vec![
        crate::preserves_rail::string(label),
    ]))
    .expect("test ref")
}

/// The command schema every test command binds; base proposals require a content ref.
fn command_schema() -> String {
    test_ref("kv-command-schema")
}

fn operation(session: &str, sequence: u64) -> Operation {
    Operation {
        command_ref: test_ref(&format!("command-{session}-{sequence}")),
        session_ref: session.to_owned(),
        session_sequence: sequence,
        group_ref: "group:live-raft".to_owned(),
        extension_generation: EXTENSION_GENERATION,
        application_schema_ref: APPLICATION_SCHEMA.to_owned(),
        policy_ref: "policy-v1".to_owned(),
        authority_ref: "authority-v1".to_owned(),
        resource_ref: "resources-v1".to_owned(),
        engine_epoch: ENGINE_EPOCH,
    }
}

/// A point-key put of `key` for `operation`.
fn put(operation: &Operation, key: &str) -> Command {
    Command {
        command_ref: operation.command_ref.clone(),
        application_schema_ref: APPLICATION_SCHEMA.to_owned(),
        command_schema_ref: command_schema(),
        shape: molten_fastpath_core::commute::CommandShape::Put {
            key: key.to_owned(),
            value_ref: format!("value-of-{}", operation.session_sequence),
        },
    }
}

fn contract() -> Contract {
    Contract {
        contract_ref: "molten-kv-conflict-contract-v1".to_owned(),
        version: molten_fastpath_core::acceleration::charter::CLASSIFIER_CONTRACT_VERSION,
        owner_extension_ref: "molten-kv-extension".to_owned(),
        application_schema_ref: APPLICATION_SCHEMA.to_owned(),
        command_schema_ref: command_schema(),
        classifier: molten_fastpath_core::acceleration::charter::ClassifierKind::PointKeyV1,
    }
}

fn resources() -> Envelope {
    Envelope {
        max_inflight_fast_attempts: RESOURCE_BOUND,
        max_recovery_set: RESOURCE_BOUND,
        max_fanout_per_attempt: RESOURCE_BOUND,
    }
}

fn node_config(
    node_id: &str,
    group_binding_ref: &str,
    voters: &[&str],
) -> crate::fabric_consistency::fastpath::shell::NodeConfig {
    let count = u32::try_from(voters.len()).expect("voter count");
    crate::fabric_consistency::fastpath::shell::NodeConfig {
        node_id: node_id.to_owned(),
        group_binding_ref: group_binding_ref.to_owned(),
        voters: voters.iter().map(|voter| (*voter).to_owned()).collect(),
        quorums: molten_fastpath_core::envelope::derive_quorums(count).expect("derived quorums"),
        contract: contract(),
        resources: resources(),
        max_tracked_operations: crate::fabric_consistency::fastpath::shell::MAX_TRACKED_OPERATIONS,
    }
}

/// The in-memory durable table: a failing one refuses every write, so nothing is acknowledged.
#[derive(Debug, Default)]
struct MemoryAcceptance {
    records: Vec<Record>,
    view: u64,
    is_failing: bool,
}

impl crate::fabric_consistency::fastpath::shell::AcceptanceDurability for MemoryAcceptance {
    fn persist(&mut self, record: &Record) -> crate::error::Result<String> {
        if self.is_failing {
            return Err(crate::error::Failure::invalid_harness("injected durability failure"));
        }
        self.records.push(record.clone());
        Ok(test_ref(&format!("durable-{}-{}", record.acceleration_view, record.position)))
    }

    fn install(&mut self, view: u64) -> crate::error::Result<()> {
        self.records.clear();
        self.view = view;
        Ok(())
    }
}

/// A routing decision fixed by the test.
#[derive(Debug, Clone, Copy)]
struct FixedRoute(RouteDecision);

impl FixedRoute {
    fn fast() -> Self {
        Self(RouteDecision {
            choice: molten_fastpath_core::acceleration::helm::RouteChoice::FastAttempt,
            reason: molten_fastpath_core::acceleration::helm::RouteReason::WithinPolicy,
        })
    }
}

impl crate::fabric_consistency::fastpath::shell::FastPathRouter for FixedRoute {
    fn route(&mut self, _availability: molten_fastpath_core::acceleration::compose::PathAvailability) -> RouteDecision {
        self.0
    }
}

/// The fallback classes leader `A` recorded when its views closed.
fn closed_fallbacks<P>(trio: &solo::Trio<P>) -> Vec<molten_fastpath_core::acceleration::ledger::FallbackClass> {
    let tallies = trio
        .effects
        .iter()
        .filter(|(id, _)| id == solo::A)
        .filter_map(|(_, effect)| fallback_classes(effect));
    tallies.flatten().collect()
}

fn fallback_classes(
    effect: &crate::fabric_consistency::fastpath::shell::NodeEffect,
) -> Option<Vec<molten_fastpath_core::acceleration::ledger::FallbackClass>> {
    let crate::fabric_consistency::fastpath::shell::NodeEffect::Evidence(payload) = effect else {
        return None;
    };
    let molten_fastpath_core::acceleration::ledger::EvidencePayload::Fallback(tally) = payload.as_ref() else {
        return None;
    };
    Some(tally.counts.keys().copied().collect())
}
