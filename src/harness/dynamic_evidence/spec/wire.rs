//! Retained run artifact schemas for `live-raft-dynamic-v1` dynamic evidence bundles.

mod files {
    pub const SUMMARY_FILE: &str = "summary.json";
    pub const SELECTION_FILE: &str = "selection.json";
    pub const PLACEMENT_FILE: &str = "placement-readback.json";
    pub const DISK_LOSS_FILE: &str = "disk-loss-rebuild.json";
    pub const RECONFIG_FILE: &str = "reconfiguration-3-4-3.json";
    pub const CONTROLLER_ACTION_FILE: &str = "controller-action.json";
    pub const BOUNDED_LIVE_VALID: &str = "bounded-live-valid";
}

pub use self::files::*;

const fn absent_u64() -> Option<u64> {
    None
}

const fn absent_string() -> Option<String> {
    None
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DynamicRunSummary {
    pub schema: String,
    pub run_id: String,
    pub environment: String,
    pub aspen_rev: String,
    pub mode: String,
    pub profile_version: String,
    pub source_binding_ref: String,
    pub classification: String,
    pub selection_ref: String,
    pub run_kind: super::super::classes::DynamicRunKind,
    pub execution_rail: String,
    pub network_backend: String,
    #[serde(default = "absent_u64")]
    pub soak_gap_ms: Option<u64>,
    #[serde(default = "absent_u64")]
    pub max_soak_gap_ms: Option<u64>,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DynamicSelectedHost {
    pub node_id: String,
    pub endpoint: String,
    pub physical_host: String,
    pub fault_domain: String,
    #[serde(default = "absent_string")]
    pub probe_public_key: Option<String>,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DynamicRunSelection {
    pub schema: String,
    pub run_id: String,
    pub environment: String,
    pub aspen_rev: String,
    pub source_binding_ref: String,
    pub profile_version: String,
    pub execution_rail: String,
    pub network_backend: String,
    pub run_kind: super::super::classes::DynamicRunKind,
    pub hosts: Vec<DynamicSelectedHost>,
    pub reconfiguration_sequence: Vec<usize>,
    #[serde(default = "absent_string")]
    pub controller_client_public_key: Option<String>,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DynamicMemberReadiness {
    pub node_id: String,
    pub endpoint: String,
    pub source_binding_ref: String,
    pub startup_ref: String,
    pub health_ref: String,
    pub signed_probe: crate::live_reliability::authority::SignedProbe,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DynamicControllerActionPayload {
    pub run_id: String,
    pub environment: String,
    pub source_binding_ref: String,
    pub run_kind: super::super::classes::DynamicRunKind,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DynamicControllerAction {
    pub payload: DynamicControllerActionPayload,
    pub authorization: crate::live_reliability::authority::SignedInvocation,
}
