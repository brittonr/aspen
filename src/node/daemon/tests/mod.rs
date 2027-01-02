//! Node daemon unit tests, grouped by lifecycle, reconcile, flow, service, and shutdown behavior.

#[path = "reconcile.rs"]
mod converge;
mod flows;
#[path = "shutdown.rs"]
mod halt;
mod probes;
mod services;
#[path = "lifecycle.rs"]
mod stages;
mod support;

impl super::store::storage::NodeStateAuthority for std::path::Path {
    fn acquire_node_state_root(&self) -> crate::failures::Result<crate::node_state::DirectoryRoot> {
        crate::node_state::DirectoryRoot::open(self)
    }
}

impl super::store::storage::NodeStateAuthority for std::path::PathBuf {
    fn acquire_node_state_root(&self) -> crate::failures::Result<crate::node_state::DirectoryRoot> {
        crate::node_state::DirectoryRoot::open(self)
    }
}

mod fs {
    pub(super) fn create_dir_all(path: impl AsRef<std::path::Path>) -> std::io::Result<()> {
        std::fs::create_dir_all(path)
    }

    pub(super) fn remove_dir_all(path: impl AsRef<std::path::Path>) -> std::io::Result<()> {
        std::fs::remove_dir_all(path)
    }
}

struct RootIdentity<'a> {
    label: &'a str,
    node_id: &'a str,
}

struct LiveAuthoritySpec<'a> {
    peer_id: &'a str,
    node_id: &'a str,
    operation: &'a str,
}

struct LivePeerSpec<'a> {
    peer_id: &'a str,
    topic: &'a str,
}

fn test_live_authority_refs(
    state_root: &std::path::Path,
    spec: LiveAuthoritySpec<'_>,
    policy_refs: &[String],
) -> crate::failures::Result<Vec<String>> {
    let operations = vec![spec.operation.to_string()];
    let grant_value = super::access::issuance::control_authority_grant_value(
        &super::vocabulary::offers::ControlAuthorityGrantInput {
            peer_id: spec.peer_id,
            node_id: spec.node_id,
            operations: &operations,
            target_scope: "*",
            resource_scope: "*",
            epoch: 1,
            expires_at: None,
            policy_refs,
            revocation_refs: &[],
            evidence_refs: &[],
        },
    )?;
    let grant = super::access::issuance::import_control_authority_grant(state_root, &grant_value)?;
    Ok(vec![grant.grant_ref])
}

fn test_live_peer_bootstrap_refs(
    state_root: &std::path::Path,
    spec: LivePeerSpec<'_>,
    policy_refs: &[String],
) -> crate::failures::Result<Vec<String>> {
    let ticket = super::access::issuance::export_control_live_ticket(
        &super::vocabulary::offers::ControlLiveTicketExportInput {
            state_root,
            topic: spec.topic,
            policy_refs,
            evidence_refs: &[],
        },
    )?;
    let loopback_endpoint = super::listen::listening::loopback_sender_endpoint_id(state_root)?;
    let admission =
        super::access::peering::admit_control_live_peer(&super::vocabulary::offers::ControlLivePeerAdmitInput {
            state_root,
            ticket_value: &ticket.value,
            peer_id: spec.peer_id,
            peer_endpoint_id: Some(&loopback_endpoint),
            sequence: 1,
            expires_at: None,
            policy_refs,
            evidence_refs: &[],
        })?;
    debug_assert!(loopback_endpoint.starts_with("iroh:"));
    debug_assert!(!admission.admission_ref.is_empty());
    Ok(vec![admission.admission_ref])
}
