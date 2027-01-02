pub(super) fn init(input: super::args::Init) -> molten::failures::Result<()> {
    if input.topology.is_some() {
        let receipt = init_from_topology(&input)?;
        if input.json {
            let encoded = serde_json::to_string_pretty(&receipt)
                .map_err(|err| molten::failures::Failure::invalid_harness(err.to_string()))?;
            println!("{encoded}");
        } else {
            println!(
                "cluster init ok schema={} cluster={} epoch={} nodes={} state_root={} digest={} authority_fabricated={}",
                receipt.schema,
                receipt.cluster_id,
                receipt.config_epoch,
                receipt.initialized_nodes.len(),
                receipt.state_root,
                receipt.topology_digest_blake3,
                receipt.authority_fabricated,
            );
        }
        return Ok(());
    }

    let state_root = input.state_root.ok_or_else(|| {
        molten::failures::Failure::invalid_harness("cluster init requires `<topology.ncl>` or `--state-root <dir>`")
    })?;
    let plan = molten::cluster::plan(&state_root, &input.nodes)?;
    super::super::prepare_init(&plan, input.force)?;
    let mut initialized_count = 0usize;
    for node in &plan.nodes {
        let init = molten::daemon_core::init_local(&molten::daemon_core::InitInput {
            state_root: &node.state_root,
            node_id: &node.node_id,
        })?;
        initialized_count = initialized_count.saturating_add(1);
        println!(
            "cluster node init node={} state_root={} config={} identity_receipt={}",
            node.node_id,
            node.state_root.display(),
            init.config_ref,
            init.identity_receipt_ref
        );
    }
    super::super::write_manifest(&plan)?;
    println!("cluster init nodes={} state_root={}", initialized_count, plan.state_root.display());
    debug_assert_eq!(initialized_count, plan.nodes.len());
    debug_assert!(molten::cluster::manifest_path(&plan.state_root).exists());
    Ok(())
}

/// Validate a bounded `<topology.ncl>` manifest fail-closed and initialize the planned cluster
/// nodes without fabricating any production authority.
// r[impl molten.operator_workflow.dev_cluster_and_embedded_nickel]
pub(crate) fn init_from_topology(
    input: &super::args::Init,
) -> molten::failures::Result<super::graph::ClusterTopologyInitReceipt> {
    let topology_path = input.topology.as_deref().ok_or_else(|| {
        molten::failures::Failure::invalid_harness("init_from_topology requires a `<topology.ncl>` path")
    })?;
    if !input.nodes.is_empty() {
        return Err(molten::failures::Failure::invalid_harness(
            "cluster init `<topology.ncl>` cannot be combined with explicit `--node` flags",
        ));
    }
    let validated = super::graph::load_bounded_topology(topology_path, input.max_topology_bytes)?;
    let state_root = input.state_root.clone().or(validated.state_root.clone()).ok_or_else(|| {
        molten::failures::Failure::invalid_harness(
            "cluster init `<topology.ncl>` requires `--state-root <dir>` or a `state_root` field in the topology",
        )
    })?;
    let node_ids: Vec<String> = validated.nodes.iter().map(|node| node.id.clone()).collect();
    let plan = molten::cluster::plan(&state_root, &node_ids)?;
    super::super::prepare_init(&plan, input.force)?;

    let mut initialized_nodes = Vec::with_capacity(plan.nodes.len());
    for node in &plan.nodes {
        let _init = molten::daemon_core::init_local(&molten::daemon_core::InitInput {
            state_root: &node.state_root,
            node_id: &node.node_id,
        })?;
        initialized_nodes.push(node.node_id.clone());
    }
    super::super::write_manifest(&plan)?;

    let receipt = super::graph::ClusterTopologyInitReceipt {
        schema: String::from(super::graph::CLUSTER_TOPOLOGY_RECEIPT_SCHEMA),
        cluster_id: validated.cluster_id,
        config_epoch: validated.config_epoch,
        algorithm_profile: validated.algorithm_profile,
        quorum_nodes: validated.quorum_nodes,
        state_root: plan.state_root.display().to_string(),
        topology_digest_blake3: validated.topology_digest_blake3,
        initialized_nodes,
        authority_fabricated: false,
    };
    super::graph::write_topology_receipt(&plan.state_root, &receipt)?;
    debug_assert_eq!(receipt.initialized_nodes.len(), plan.nodes.len());
    debug_assert!(!receipt.authority_fabricated);
    Ok(receipt)
}

pub(super) fn start(input: super::args::Root) -> molten::failures::Result<()> {
    let plan = super::super::read_plan(&input.state_root)?;
    let mut started_or_running = 0usize;
    for node in &plan.nodes {
        if let Some(status) = super::super::current_running_status(&node.state_root)? {
            println!(
                "cluster node start node={} state_root={} already_running=yes health={} control_receipt={}",
                node.node_id,
                node.state_root.display(),
                status.health_ref,
                status.control_receipt_ref
            );
            started_or_running = started_or_running.saturating_add(1);
            continue;
        }
        let run = molten::daemon_core::run_local(&molten::daemon_core::RunInput {
            state_root: &node.state_root,
        })?;
        started_or_running = started_or_running.saturating_add(1);
        println!(
            "cluster node start node={} state_root={} startup={} adapters={}",
            node.node_id,
            node.state_root.display(),
            run.startup_ref,
            run.adapter_receipt_refs.len()
        );
    }
    println!("cluster start nodes={} state_root={}", plan.nodes.len(), plan.state_root.display());
    debug_assert_eq!(started_or_running, plan.nodes.len());
    debug_assert!(!plan.nodes.is_empty());
    Ok(())
}

pub(super) fn status(input: super::args::Root) -> molten::failures::Result<()> {
    let plan = super::super::read_plan(&input.state_root)?;
    for node in &plan.nodes {
        let status = molten::daemon_core::status_local(&molten::daemon_core::StatusInput {
            state_root: &node.state_root,
        })?;
        println!(
            "cluster node status node={} state_root={} status={} health={} control_receipt={}",
            node.node_id,
            node.state_root.display(),
            status.status,
            status.health_ref,
            status.control_receipt_ref
        );
    }
    println!("cluster status nodes={} state_root={}", plan.nodes.len(), plan.state_root.display());
    Ok(())
}

pub(super) fn stop(input: super::args::Root) -> molten::failures::Result<()> {
    let plan = super::super::read_plan(&input.state_root)?;
    for node in plan.nodes.iter().rev() {
        let stop = molten::daemon_core::stop_local(&molten::daemon_core::StopInput {
            state_root: &node.state_root,
        })?;
        println!(
            "cluster node stop node={} state_root={} shutdown={} control_receipt={}",
            node.node_id,
            node.state_root.display(),
            stop.shutdown_ref,
            stop.control_receipt_ref
        );
    }
    println!("cluster stop nodes={} state_root={}", plan.nodes.len(), plan.state_root.display());
    Ok(())
}
