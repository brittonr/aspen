//! Node daemon unit tests, grouped by lifecycle, reconcile, flow, service, and shutdown behavior.

mod flows;
mod lifecycle;
mod probes;
mod reconcile;
mod services;
mod shutdown;
mod support;

use self::flows::forgeries;
use self::flows::gatedenials;
use self::flows::mismatches;
use self::flows::seeding;
use self::flows::transfers;
use self::lifecycle::mailbox;
use self::probes::denycases;
use self::reconcile::acceptance;
use self::reconcile::refusals;
use self::reconcile::rejections;
use self::reconcile::seeds;
use self::reconcile::verdicts;
use self::services::dispatches;
use self::services::fixtures;
use self::services::loopbacks;
use self::shutdown::halts;
use self::shutdown::unclean;
use self::shutdown::unrecovered;
use self::support::clock;
use self::support::snapshots;

impl super::storage::NodeStateAuthority for std::path::Path {
    fn acquire_node_state_root(&self) -> crate::failures::Result<crate::node_state::DirectoryRoot> {
        crate::node_state::DirectoryRoot::open(self)
    }
}

impl super::storage::NodeStateAuthority for std::path::PathBuf {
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

fn test_live_authority_refs(
    state_root: &std::path::Path,
    peer_id: &str,
    node_id: &str,
    operation: &str,
    policy_refs: &[String],
) -> crate::failures::Result<Vec<String>> {
    let operations = vec![operation.to_string()];
    let grant_value = super::issuance::control_authority_grant_value(&super::offers::ControlAuthorityGrantInput {
        peer_id,
        node_id,
        operations: &operations,
        target_scope: "*",
        resource_scope: "*",
        epoch: 1,
        expires_at: None,
        policy_refs,
        revocation_refs: &[],
        evidence_refs: &[],
    })?;
    let grant = super::issuance::import_control_authority_grant(state_root, &grant_value)?;
    Ok(vec![grant.grant_ref])
}

fn test_live_peer_bootstrap_refs(
    state_root: &std::path::Path,
    peer_id: &str,
    topic: &str,
    policy_refs: &[String],
) -> crate::failures::Result<Vec<String>> {
    let ticket = super::issuance::export_control_live_ticket(&super::offers::ControlLiveTicketExportInput {
        state_root,
        topic,
        policy_refs,
        evidence_refs: &[],
    })?;
    let loopback_endpoint = super::endpoints::loopback_sender_endpoint_id(state_root)?;
    let admission = super::peering::admit_control_live_peer(&super::offers::ControlLivePeerAdmitInput {
        state_root,
        ticket_value: &ticket.value,
        peer_id,
        peer_endpoint_id: Some(&loopback_endpoint),
        sequence: 1,
        expires_at: None,
        policy_refs,
        evidence_refs: &[],
    })?;
    Ok(vec![admission.admission_ref])
}
