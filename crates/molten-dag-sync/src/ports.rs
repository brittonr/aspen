use molten_core::dag_sync::*;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DagAuthorityObservation {
    pub authority_ref: String,
    pub plan_ref: DagPlanRef,
    pub epoch_ref: DagEpochRef,
    pub generation: u64,
    pub admitted: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DagResourceObservation {
    pub reservation_ref: String,
    pub plan_ref: DagPlanRef,
    pub admitted: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DagTransportEnvelope {
    pub object_ref: GraphObjectRef,
    pub assigned_peer: Option<GraphPeerId>,
    pub encoded_bytes: u64,
    pub transport_observation_ref: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum DagTransferOutcome {
    Received(DagTransportEnvelope),
    Deferred(String),
    Cancelled(String),
}

pub trait DagAuthorityPort {
    fn observe_authority(&mut self, plan: &GraphPullPlan) -> molten_node_host::error::Result<DagAuthorityObservation>;
}

pub trait DagResourcePort {
    fn reserve(&mut self, plan: &GraphPullPlan) -> molten_node_host::error::Result<DagResourceObservation>;

    /// Re-observes an existing reservation before each object fetch without reserving again; a
    /// released or replaced reservation must report `admitted: false` or a different ref.
    fn confirm(
        &mut self,
        plan: &GraphPullPlan,
        reservation_ref: &str,
    ) -> molten_node_host::error::Result<DagResourceObservation>;
}

pub trait DagTransportPort {
    fn request(&mut self, request: &GraphFetchRequest) -> molten_node_host::error::Result<DagTransferOutcome>;
}

// r[impl molten.dag_sync.content_adapter_boundary]
pub trait DagContentVerificationPort {
    fn verify(
        &mut self,
        plan: &GraphPullPlan,
        envelope: &DagTransportEnvelope,
        authority_ref: &str,
    ) -> molten_node_host::error::Result<GraphResponseObservation>;
}

// r[impl molten.dag_sync.resume_fencing]
pub trait DagProgressPort {
    fn load(&mut self, epoch_ref: &DagEpochRef) -> molten_node_host::error::Result<Option<GraphPullProgress>>;
    fn store(&mut self, progress: &GraphPullProgress) -> molten_node_host::error::Result<String>;
}

pub trait DagObservationPort {
    fn publish_response(&mut self, response: &super::CanonicalDagRecord) -> molten_node_host::error::Result<()>;
    fn publish_progress(&mut self, progress: &super::CanonicalDagRecord) -> molten_node_host::error::Result<()>;
}

pub trait DagReceiptPort {
    fn publish_receipt(&mut self, receipt: &super::CanonicalDagRecord) -> molten_node_host::error::Result<()>;
}

pub const DAG_SYNC_PORT_ID: &str = "molten.extension.dag-sync";
pub const DAG_SYNC_PORT_VERSION: &str = "v1";
pub const DAG_SYNC_OPERATION: &str = "sync";

// r[impl molten.dag_sync.fabric_admission]
pub fn dag_sync_port_descriptor(
    profile_ref: &str,
    conformance_refs: &[String],
) -> molten_node_host::error::Result<molten_transport_fabric::fabric::FabricPortDescriptor> {
    molten_preserves_shell::validate_content_ref(profile_ref)?;
    if conformance_refs.is_empty() || conformance_refs.len() >= 128 {
        return Err(molten_node_host::error::Failure::invalid_harness(
            "DAG fabric binding requires bounded reviewed conformance refs",
        ));
    }
    for reference in conformance_refs {
        molten_preserves_shell::validate_content_ref(reference)?;
    }
    let mut reviewed = conformance_refs.to_vec();
    reviewed.push(profile_ref.to_string());
    reviewed.sort();
    reviewed.dedup();
    Ok(molten_transport_fabric::fabric::FabricPortDescriptor {
        schema: molten_transport_fabric::fabric::FABRIC_PORT_DESCRIPTOR_SCHEMA.to_string(),
        port_id: DAG_SYNC_PORT_ID.to_string(),
        version: DAG_SYNC_PORT_VERSION.to_string(),
        class: molten_transport_fabric::fabric::FabricPortClass::Transport,
        operation_classes: vec![DAG_SYNC_OPERATION.to_string()],
        input_schema_refs: vec![dag_sync_request_schema_ref()?],
        output_schema_refs: vec![dag_sync_receipt_schema_ref()?],
        authority_requirements: vec![
            molten_transport_fabric::fabric::FabricAuthority::Transport,
            molten_transport_fabric::fabric::FabricAuthority::Policy,
            molten_transport_fabric::fabric::FabricAuthority::Resources,
            molten_transport_fabric::fabric::FabricAuthority::Evidence,
        ],
        resource_requirements: vec![
            molten_transport_fabric::fabric::FabricResource::Memory,
            molten_transport_fabric::fabric::FabricResource::NetworkBytes,
            molten_transport_fabric::fabric::FabricResource::Concurrency,
            molten_transport_fabric::fabric::FabricResource::QueueDepth,
            molten_transport_fabric::fabric::FabricResource::LogicalTime,
            molten_transport_fabric::fabric::FabricResource::Diagnostics,
        ],
        determinism: molten_transport_fabric::fabric::DeterminismClass::ExternalEffect,
        replay: molten_transport_fabric::fabric::ReplayClass::RecordedEffectRequired,
        implementation_profile: "bounded-admitted-dag-sync-v1".to_string(),
        conformance_refs: reviewed,
        non_claims: molten_transport_fabric::fabric::REQUIRED_FABRIC_NON_CLAIMS.to_vec(),
        enabled: true,
    })
}

pub fn dag_sync_request_schema_ref() -> molten_node_host::error::Result<String> {
    schema_ref("molten-dag-sync-request-v1", &[
        "roots",
        "strategy",
        "inventory",
        "progress",
        "peers",
        "epoch",
        "generation",
        "policy",
        "bounds",
    ])
}
pub fn dag_sync_receipt_schema_ref() -> molten_node_host::error::Result<String> {
    schema_ref("molten-dag-sync-receipt-v1", &[
        "decision",
        "plan",
        "epoch",
        "generation",
        "strategy",
        "requested",
        "verified",
        "missing",
        "issues",
        "non-claims",
    ])
}
fn schema_ref(label: &str, fields: &[&str]) -> molten_node_host::error::Result<String> {
    molten_preserves_shell::canonical_hash(&molten_preserves_shell::record("dag-sync-fabric-schema-v1", vec![
        molten_preserves_shell::string(label),
        molten_preserves_shell::sequence(fields.iter().map(molten_preserves_shell::string).collect()),
    ]))
}
