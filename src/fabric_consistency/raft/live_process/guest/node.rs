//! One admitted Raft node per guest. Membership, peer addresses and keys come from the explicit
//! cohort input; the node binds its member address, derives every peer endpoint from the same
//! input, and then advances only through its own timers, peer frames and observed state.
//! ChaosControl applies partitions, kills and restarts; this node never waits on a signal.

use super::*;
use crate::fabric_consistency::raft::live_cluster::Node;
use crate::fabric_consistency::raft::live_cluster::setup;

/// Hard bound on handled events per run, independent of the run deadline.
const MAX_GUEST_EVENTS: u64 = 1_000_000;
/// One send round may take at most this many ticks before it reports loss.
const SEND_TIMEOUT_TICKS: u32 = 4;
const MIN_SEND_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(1);
const DATA_SUBDIRECTORY: &str = "molten-guest";

/// An admitted launch: decoded input, this member, and its bound listener and peer endpoints.
pub(super) struct Admitted {
    pub(super) input: GuestInput,
    pub(super) launch: GuestLaunch,
    node_id: String,
    input_ref: String,
    listener: crate::fabric_transport::Listener,
    endpoints: std::collections::BTreeMap<String, crate::fabric_transport::Endpoint>,
    explicit: setup::ExplicitNodeTransport,
    root: std::path::PathBuf,
}

fn capability_ref(kind: &'static str, node_id: &str) -> crate::error::Result<String> {
    crate::preserves_rail::canonical_hash(&crate::preserves_rail::record(kind, vec![crate::preserves_rail::string(
        node_id,
    )]))
}

/// A member's capability for `secret`, extended to its admitted unicast IP when not loopback.
fn member_capability(
    member: &GuestMember,
    secret: [u8; 32],
    kind: &'static str,
) -> crate::error::Result<crate::fabric_transport::EndpointCapability> {
    let capability =
        crate::fabric_transport::EndpointCapability::from_secret_bytes(secret, capability_ref(kind, &member.node_id)?)?;
    let ip = member_address(member)?.ip();
    if ip.is_loopback() {
        Ok(capability)
    } else {
        capability.with_unicast_bind(ip)
    }
}

pub(super) fn listener_capability(
    member: &GuestMember,
) -> crate::error::Result<crate::fabric_transport::EndpointCapability> {
    member_capability(member, member_secret(member)?, "molten-chaoscontrol-guest-listener-v1")
}

pub(super) fn dialer_capability(
    member: &GuestMember,
) -> crate::error::Result<crate::fabric_transport::EndpointCapability> {
    member_capability(member, member_dialer_secret(member)?, "molten-chaoscontrol-guest-dialer-v1")
}

/// Read and admit the explicit input, check the data directory against the mode, bind this
/// member's listener and derive its peers. Nothing durable has happened when this fails.
// r[impl molten.testing.chaoscontrol_smr_profile]
pub(super) async fn admit(launch: GuestLaunch) -> crate::error::Result<Admitted> {
    let input = read_input(&launch.input)?;
    let member = input.member_for_guest(launch.guest_id)?.clone();
    let root = data_root(&launch)?;
    let tick = std::time::Duration::from_millis(input.tick_millis);
    let send_timeout = tick.saturating_mul(SEND_TIMEOUT_TICKS).max(MIN_SEND_TIMEOUT);
    let explicit = setup::ExplicitNodeTransport {
        capability: dialer_capability(&member)?,
        bind_addr: std::net::SocketAddr::new(member_address(&member)?.ip(), 0),
        tick,
        send_timeout,
        election_ticks: setup::election_ticks_above(tick, send_timeout)?,
    };
    let mut endpoints = std::collections::BTreeMap::new();
    let mut admitted_peers = std::collections::BTreeMap::new();
    for peer in &input.members {
        let identity = listener_capability(peer)?.public_endpoint_identity();
        let endpoint =
            crate::fabric_transport::cross_process::tests::derived_endpoint(&identity, member_address(peer)?)?;
        endpoints.insert(peer.node_id.clone(), endpoint);
        if peer.node_id != member.node_id {
            let dialer = crate::fabric_transport::cross_process::tests::admitted_peer_with(&dialer_capability(peer)?);
            admitted_peers.insert(peer.node_id.clone(), dialer);
        }
    }
    let listener = crate::fabric_transport::cross_process::tests::listener_bound(
        listener_capability(&member)?,
        member_address(&member)?,
        admitted_peers,
    )
    .await?;
    if endpoints.get(&member.node_id) != Some(listener.handoff()) {
        return Err(crate::error::Failure::invalid_harness("bound guest listener differs from its derived endpoint"));
    }
    Ok(Admitted {
        input_ref: input.input_ref()?,
        node_id: member.node_id,
        input,
        launch,
        listener,
        endpoints,
        explicit,
        root,
    })
}

fn read_input(path: &std::path::Path) -> crate::error::Result<GuestInput> {
    let metadata = std::fs::symlink_metadata(path).map_err(crate::error::Failure::from)?;
    let limit = u64::try_from(MAX_GUEST_INPUT_BYTES).unwrap_or(u64::MAX);
    if !metadata.is_file() || metadata.len() > limit {
        return Err(crate::error::Failure::invalid_harness("guest input must be a bounded regular file"));
    }
    decode_guest_input(&std::fs::read(path).map_err(crate::error::Failure::from)?)
}

/// Fresh starts over an absent node directory; recovery reopens an existing one.
fn data_root(launch: &GuestLaunch) -> crate::error::Result<std::path::PathBuf> {
    if !std::fs::symlink_metadata(&launch.data).map_err(crate::error::Failure::from)?.is_dir() {
        return Err(crate::error::Failure::invalid_harness("guest data path must be a directory"));
    }
    let root = launch.data.join(DATA_SUBDIRECTORY);
    let is_present = root.try_exists().map_err(crate::error::Failure::from)?;
    match (launch.mode, is_present) {
        (GuestMode::Fresh, false) | (GuestMode::Recover, true) => Ok(root),
        (GuestMode::Fresh, true) => Err(crate::error::Failure::invalid_harness("fresh guest found retained state")),
        (GuestMode::Recover, false) => Err(crate::error::Failure::invalid_harness("recovering guest has no state")),
    }
}

/// Start or reopen the admitted node, emitting `ready` (and `reopen`) before peer ingress.
pub(super) async fn start(
    admitted: Admitted,
    emitter: &mut Emitter<impl std::io::Write>,
) -> crate::error::Result<(Node, GuestInput, GuestLaunch)> {
    let group = crate::fabric_consistency::raft::tests::active_group();
    let is_recovery = admitted.launch.mode == GuestMode::Recover;
    std::fs::create_dir_all(&admitted.root).map_err(crate::error::Failure::from)?;
    let endpoint_ref = admitted.listener.handoff().handoff_ref.clone();
    let node = setup::build_explicit_node_at_root(
        &group,
        &admitted.node_id,
        admitted.listener,
        &admitted.endpoints,
        &admitted.root,
        (&admitted.explicit, is_recovery),
    )
    .await?;
    let plan = chaoscontrol_smr::admit_profile(&admitted.input.workload)
        .map_err(|error| crate::error::Failure::invalid_harness(format!("guest workload profile: {error}")))?;
    emitter.emit(&GuestRecord::Ready {
        node_id: admitted.node_id,
        guest_id: admitted.launch.guest_id,
        mode: admitted.launch.mode.as_str().to_string(),
        input_ref: admitted.input_ref,
        endpoint_ref,
        workload_profile_ref: plan.profile_ref,
        profile: admitted.input.protocol.clone(),
    })?;
    if is_recovery {
        let state = node.service.state();
        emitter.emit(&GuestRecord::Reopen {
            recovery_ref: node.recovery_ref.clone(),
            term: state.current_term,
            commit_index: state.commit_index,
            last_applied: state.last_applied,
            is_rejoining: matches!(state.rejoin, ReplicaRejoin::Recovering(_)),
        })?;
    }
    Ok((node, admitted.input, admitted.launch))
}

pub(super) const fn event_bound() -> u64 {
    MAX_GUEST_EVENTS
}
