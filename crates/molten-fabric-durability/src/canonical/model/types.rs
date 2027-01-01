use super::*;

pub const FABRIC_DURABLE_LOG_PORT_ID: &str = "molten.fabric.durability.log";
pub const FABRIC_ORDERED_STORE_PORT_ID: &str = "molten.fabric.durability.ordered-store";
pub const FABRIC_SNAPSHOT_PORT_ID: &str = "molten.fabric.durability.snapshot";
pub const FABRIC_EFFECT_TRANSACTION_PORT_ID: &str = "molten.fabric.durability.effect-transaction";
pub const FABRIC_DURABILITY_PORT_VERSION: &str = "v1";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DurableProfile {
    pub profile: DurableStateProfile,
    pub profile_ref: String,
    pub value: preserves::IOValue,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TransitionEnvelope {
    pub transition_ref: String,
    pub profile_ref: String,
    pub namespace_id: String,
    pub generation: u64,
    pub outcome: MutationOutcome,
    pub value: preserves::IOValue,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecoveryEnvelope {
    pub recovery_ref: String,
    pub decision: RecoveryDecision,
    pub value: preserves::IOValue,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DurableStatusReadback {
    pub profile_ref: String,
    pub adapter_kind: DurableAdapterKind,
    pub namespace_id: String,
    pub generation: u64,
    pub durable_log_records: u64,
    pub buffered_log_records: u64,
    pub ordered_entries: u64,
    pub snapshots: u64,
    pub unresolved_effects: u64,
    pub buffered_bytes: u64,
    pub durable_bytes: u64,
    pub non_claims: Vec<DurabilityNonClaim>,
    pub status_ref: String,
    pub value: preserves::IOValue,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExtensionContext {
    pub(in crate::canonical) service_id: String,
    pub(in crate::canonical) generation: u64,
    pub(in crate::canonical) profile_id: String,
    pub(in crate::canonical) max_operation_bytes: u64,
    pub(in crate::canonical) bound_ports: Vec<String>,
}
