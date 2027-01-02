/// Diagnostic observation, not a readiness or policy grant. Readiness needs a fresh quorum read.
#[derive(Debug, Clone, serde::Serialize)]
pub struct HostObservation {
    pub schema: String,
    pub node_id: String,
    pub endpoint: String,
    pub group_binding_ref: String,
    pub membership_ref: String,
    pub service_generation: u64,
    pub source_binding_ref: String,
    pub source_validation_ref: String,
    pub production_admitted: bool,
    pub observation_ref: String,
}

pub(in super::super) fn observe(
    replica: &crate::fabric_consistency::raft::ScopedLiveReplica<super::super::setup::launch::Ports>,
    source: &crate::kernel::ValidatedNodeSourceGate,
    endpoint: std::net::SocketAddr,
) -> crate::failures::Result<HostObservation> {
    let state: &crate::fabric_consistency::raft::ReplicaState = replica.state();
    let endpoint = endpoint.to_string();
    let observation_ref =
        crate::codec::canonical_hash(&crate::codec::record("live-registry-host-observation-v1", vec![
            crate::codec::string(&state.node_id),
            crate::codec::string(&endpoint),
            crate::codec::string(&state.profile.group_binding_ref),
            crate::codec::string(&state.membership.membership_ref),
            crate::codec::u64_value(state.profile.service_generation),
            crate::codec::string(source.binding_ref()),
            crate::codec::string(source.validation_ref()),
            crate::codec::string("nonproduction-no-readiness-or-authority-claim"),
        ]))?;
    debug_assert!(!state.node_id.is_empty());
    debug_assert!(!observation_ref.is_empty());
    Ok(HostObservation {
        schema: "molten.live-registry-host-observation.v1".into(),
        node_id: state.node_id.clone(),
        endpoint,
        group_binding_ref: state.profile.group_binding_ref.clone(),
        membership_ref: state.membership.membership_ref.clone(),
        service_generation: state.profile.service_generation,
        source_binding_ref: source.binding_ref().into(),
        source_validation_ref: source.validation_ref().into(),
        production_admitted: replica.production_admitted(),
        observation_ref,
    })
}
