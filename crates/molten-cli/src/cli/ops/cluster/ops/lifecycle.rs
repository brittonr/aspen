use super::super::current_running_status;
use super::super::prepare_init;
use super::super::read_plan;
use super::super::write_manifest;
use super::args::Init;
use super::args::Root;

pub(super) fn init(input: Init) -> molten::failures::Result<()> {
    let plan = molten::cluster::plan(&input.state_root, &input.nodes)?;
    prepare_init(&plan, input.force)?;
    let mut initialized_count = 0usize;
    for node in &plan.nodes {
        let init = molten::daemon_core::init_local(&molten::daemon_core::InitInput {
            state_root: &node.state_root,
            node_id: &node.node_id,
        })?;
        initialized_count += 1;
        println!(
            "cluster node init node={} state_root={} config={} identity_receipt={}",
            node.node_id,
            node.state_root.display(),
            init.config_ref,
            init.identity_receipt_ref
        );
    }
    write_manifest(&plan)?;
    println!("cluster init nodes={} state_root={}", initialized_count, plan.state_root.display());
    Ok(())
}

pub(super) fn start(input: Root) -> molten::failures::Result<()> {
    let plan = read_plan(&input.state_root)?;
    for node in &plan.nodes {
        if let Some(status) = current_running_status(&node.state_root)? {
            println!(
                "cluster node start node={} state_root={} already_running=yes health={} control_receipt={}",
                node.node_id,
                node.state_root.display(),
                status.health_ref,
                status.control_receipt_ref
            );
            continue;
        }
        let run = molten::daemon_core::run_local(&molten::daemon_core::RunInput {
            state_root: &node.state_root,
        })?;
        println!(
            "cluster node start node={} state_root={} startup={} adapters={}",
            node.node_id,
            node.state_root.display(),
            run.startup_ref,
            run.adapter_receipt_refs.len()
        );
    }
    println!("cluster start nodes={} state_root={}", plan.nodes.len(), plan.state_root.display());
    Ok(())
}

pub(super) fn status(input: Root) -> molten::failures::Result<()> {
    let plan = read_plan(&input.state_root)?;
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

pub(super) fn stop(input: Root) -> molten::failures::Result<()> {
    let plan = read_plan(&input.state_root)?;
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
