use super::*;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NodePlan {
    pub requested_node: String,
    pub node_id: String,
    pub path_component: String,
    pub state_root: std::path::PathBuf,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Plan {
    pub state_root: std::path::PathBuf,
    pub nodes: Vec<NodePlan>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LifecyclePhaseObservation {
    pub phase: String,
    pub decision: String,
    pub receipt_refs: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LifecycleNodeSummary {
    pub node_id: String,
    pub manifest_ref: String,
    pub config_ref: String,
    pub identity_ref: Option<String>,
    pub startup_ref: Option<String>,
    pub health_ref: Option<String>,
    pub queue_ref: Option<String>,
    pub control_ref: Option<String>,
    pub heartbeat_ref: Option<String>,
    pub shutdown_ref: Option<String>,
    pub stop_control_ref: Option<String>,
    pub already_running_ref: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LifecycleRunInput {
    pub workflow_id: String,
    pub manifest_ref: String,
    pub ordered_node_ids: Vec<String>,
    pub phases: Vec<LifecyclePhaseObservation>,
    pub node_summaries: Vec<LifecycleNodeSummary>,
    pub already_running_refs: Vec<String>,
    pub stop_order: Vec<String>,
    pub diagnostics: Vec<String>,
    pub caveats: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LifecycleRunReceipt {
    pub decision: String,
    pub diagnostics: Vec<String>,
    pub receipt_ref: String,
    pub value: IoValue,
}
