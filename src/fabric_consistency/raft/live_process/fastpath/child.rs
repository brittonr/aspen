//! One child process: its base listener and, when the run admits the fast path, its fast-path
//! listener; the endpoint exchange through the run directory; the live replica over its durable
//! root; and the supervised fast-path service beside it over the fast-path wire, the replica's
//! storage namespace, and the fixed route (or, for the benchmark's adaptive arm, the adaptive
//! loopback route). A run without a service starts none.

use super::*;

pub(super) type Node = crate::fabric_consistency::raft::live_cluster::Node;
pub(super) type Ports = crate::fabric_consistency::fastpath::shell::FastPathBindings<
    super::support::wire::IrohChannel,
    super::bench::route::ArmSelector,
    crate::fabric_consistency::fastpath::shell::FifoProposals,
>;
pub(super) type Factory = Box<dyn FnMut() -> crate::failures::Result<Ports>>;
pub(super) type Supervisor = crate::fabric_consistency::fastpath::shell::FastPathOverseer<
    super::support::wire::IrohChannel,
    super::bench::route::ArmSelector,
    crate::fabric_consistency::fastpath::shell::FifoProposals,
    Factory,
>;

/// The base listener keys of the five voters, distinct from the other live suites' keys.
const BASE_SECRET_BYTES: [u8; FIVE_STATIC_VOTERS] = [131, 137, 139, 149, 151];
const SAMPLE_INTERVAL: std::time::Duration = std::time::Duration::from_millis(100);

pub(super) async fn run(
    node_id: String,
    run_directory: std::path::PathBuf,
    mode: ChildMode,
) -> crate::failures::Result<()> {
    let config = super::codec::script::read_config(&run_directory)?;
    let voters = config.voters();
    let position = voters
        .iter()
        .position(|voter| *voter == node_id)
        .ok_or_else(|| crate::failures::Failure::invalid_harness("fast-path live child is outside static membership"))?;
    let peers = crate::fabric_transport::cross_process::tests::admitted_test_peers(voters);
    let listener =
        crate::fabric_transport::cross_process::tests::listener_admitting(BASE_SECRET_BYTES[position], peers).await?;
    write_value(&endpoint_path(&run_directory, &node_id), &listener.handoff().value)?;
    let is_admitted = matches!(config.shell, super::codec::script::Shell::Admitted | super::codec::script::Shell::Adaptive);
    let fast_listener = if is_admitted {
        let fast = super::support::wire::bind(position, voters).await?;
        write_value(&super::node_file(&run_directory, &node_id, super::NodeFileKind::FastEndpoint), &fast.handoff().value)?;
        Some(fast)
    } else {
        None
    };
    let endpoints = read_endpoints(&run_directory, voters, endpoint_path)?;
    let mut node = build(&config, &node_id, listener, &endpoints, (&run_directory, mode)).await?;
    let wire = match fast_listener {
        Some(fast) => {
            let fast_endpoints = read_endpoints(&run_directory, voters, |dir, id| {
                super::node_file(dir, id, super::NodeFileKind::FastEndpoint)
            })?;
            super::support::wire::IrohChannel::bound(&node_id, fast, &fast_endpoints)?
        }
        None => super::support::wire::IrohChannel::default(),
    };
    let storage = molten_node_host::node_state::DirectoryRoot::open(&run_directory.join(format!("{node_id}-fastpath")))?;
    let shell = start_shell(config.shell, &node, &wire, &storage)?;
    let listener = node
        .listener
        .take()
        .ok_or_else(|| crate::failures::Failure::invalid_harness("fast-path live child listener is absent"))?;
    let ingress = ReplicaIngressPump::spawn(listener, ReplicaIngressConfig {
        session_ref: node.session_ref.clone(),
        accept_timeout: std::time::Duration::from_secs(CHILD_TIMEOUT_SECONDS),
        event_cap: INGRESS_EVENT_CAPACITY,
        delivery_cap: INGRESS_DELIVERY_LIMIT,
        delivery_window: INGRESS_DELIVERY_WINDOW,
    })?;
    let parts = super::turn::Parts {
        node,
        ingress,
        wire,
        storage,
        shell,
    };
    debug_assert!(!node_id.is_empty());
    debug_assert!(!voters.is_empty());
    super::turn::Replica::new(node_id, run_directory, parts).run().await
}

fn read_endpoints(
    run_directory: &std::path::Path,
    voters: &[&str],
    path_of: fn(&std::path::Path, &str) -> std::path::PathBuf,
) -> crate::failures::Result<std::collections::BTreeMap<String, crate::fabric_transport::Endpoint>> {
    voters
        .iter()
        .map(|voter| {
            let path = path_of(run_directory, voter);
            wait_for_file(&path)?;
            Ok(((*voter).to_owned(), crate::fabric_transport::parse_endpoint(&read_value(&path)?)?))
        })
        .collect()
}

/// The live replica over this node's durable root: the fast-path variant (whose application also
/// admits recovery markers) under an admitted run, the unmodified base node otherwise.
async fn build(
    config: &super::codec::script::RunConfig,
    node_id: &str,
    listener: crate::fabric_transport::Listener,
    endpoints: &std::collections::BTreeMap<String, crate::fabric_transport::Endpoint>,
    (run_directory, mode): (&std::path::Path, ChildMode),
) -> crate::failures::Result<Node> {
    let group = if config.voters == FIVE_STATIC_VOTERS {
        super::super::super::tests::five_voter_group()
    } else {
        super::super::super::tests::active_group()
    };
    let root = durability_path(run_directory, node_id);
    std::fs::create_dir_all(&root).map_err(crate::failures::Failure::from)?;
    debug_assert!(root.is_dir());
    debug_assert!(!node_id.is_empty());
    let is_recover = mode == ChildMode::Recover;
    if matches!(config.shell, super::codec::script::Shell::Admitted | super::codec::script::Shell::Adaptive) {
        return crate::fabric_consistency::raft::live_cluster::setup::build_fastpath_node_at_root(
            &group, node_id, listener, endpoints, &root, is_recover,
        )
        .await;
    }
    if is_recover {
        return crate::fabric_consistency::raft::live_cluster::setup::recover_node_at_root(
            &group, node_id, listener, endpoints, &root,
        )
        .await;
    }
    crate::fabric_consistency::raft::live_cluster::setup::build_node_at_root(&group, node_id, listener, endpoints, &root)
        .await
}

/// Start the supervised service the run selects beside `node`; every restart binds the same wire
/// and storage namespace again.
fn start_shell(
    shell: super::codec::script::Shell,
    node: &Node,
    wire: &super::support::wire::IrohChannel,
    storage: &molten_node_host::node_state::DirectoryRoot,
) -> crate::failures::Result<Option<Supervisor>> {
    let is_enabled = match shell {
        super::codec::script::Shell::Absent => return Ok(None),
        super::codec::script::Shell::Admitted | super::codec::script::Shell::Adaptive => true,
        super::codec::script::Shell::Disabled => false,
    };
    let (decision, descriptor) = super::support::profile::decision(node.service.state(), is_enabled)?;
    let service_profile_ref = super::super::super::tests::test_ref("fastpath-live-service-profile");
    debug_assert!(!service_profile_ref.is_empty());
    debug_assert!(!descriptor.non_claims.is_empty());
    let (wire, storage) = (wire.clone(), storage.clone());
    let factory: Factory = Box::new(move || {
        Ok(crate::fabric_consistency::fastpath::shell::FastPathBindings {
            descriptor: descriptor.clone(),
            service_profile_ref: service_profile_ref.clone(),
            storage: storage.namespace(molten_node_host::node_state::NamespaceKind::Storage)?,
            transport: wire.clone(),
            router: super::bench::route::ArmSelector::for_shell(shell)?,
            buffer: crate::fabric_consistency::fastpath::shell::FifoProposals::default(),
            clock: std::time::Instant::now,
            sample_interval: SAMPLE_INTERVAL,
        })
    });
    Supervisor::start(&decision, &node.service, super::support::profile::policy(), factory).map(Some)
}
