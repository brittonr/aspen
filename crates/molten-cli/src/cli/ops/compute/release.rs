//! Immediate lease release and symlink-safe cgroup v2 teardown for `molten compute release`.

use molten::compute_capacity::ComputeBackendPort as _;

/// Structured receipt emitted by `molten compute release --json`.
#[derive(Debug)]
#[derive(Clone)]
#[derive(PartialEq)]
#[derive(Eq)]
#[derive(serde::Serialize)]
#[derive(serde::Deserialize)]
pub struct ComputeReleaseReceipt {
    pub schema: String,
    pub allocation_id: String,
    pub host_id: String,
    pub view_id: String,
    pub released: bool,
    pub cgroup_name: String,
    pub cgroup_removed: bool,
    pub backend_ref: String,
}

pub(super) fn execute_release(
    args: &super::input::ComputeReleaseArgs,
) -> molten::failures::Result<ComputeReleaseReceipt> {
    super::input::validate_cli_id(&args.lease, "--lease")?;
    if let Some(host_id) = args.host_id.as_deref() {
        super::input::validate_cli_id(host_id, "--host-id")?;
    }

    let probed = super::probe_live_host_readonly(args.host_id.as_deref(), None)?;
    let now_epoch = probed.offer.observed_at;
    let existing_live = super::book::load_live_reservations_readonly(&args.state_root, now_epoch)?;

    let target = existing_live
        .iter()
        .find(|rec| rec.allocation_id == args.lease)
        .ok_or_else(|| {
            molten::failures::Failure::invalid_harness(format!(
                "compute lease {} not found or already expired in {}",
                args.lease,
                args.state_root.display()
            ))
        })?
        .clone();

    if target.host_id != probed.offer.host_id {
        return Err(molten::failures::Failure::invalid_harness(format!(
            "compute lease {} belongs to host {}, refusing release on host {}",
            target.allocation_id, target.host_id, probed.offer.host_id
        )));
    }

    let mut actuator = molten::compute_capacity::LiveComputeActuator::from_probed(&probed, None, now_epoch);
    for prior in &existing_live {
        if prior.host_id != probed.offer.host_id {
            continue;
        }
        let prior_alloc = super::book::persisted_to_allocation(prior, &probed);
        actuator.activate(&prior_alloc).map_err(|issue| {
            molten::failures::Failure::invalid_harness(format!(
                "failed to replay active reservation {} before release: {}",
                prior.allocation_id, issue.message
            ))
        })?;
    }

    let plan = actuator
        .active_plan(&target.allocation_id)
        .cloned()
        .ok_or_else(|| molten::failures::Failure::invalid_harness("replayed lease missing active isolation plan"))?;

    if let Some(persisted_cgroup) = target.cgroup_name.as_deref() {
        if !molten_node_host::compute_agent::host_fs::is_valid_cgroup_leaf(persisted_cgroup) {
            return Err(molten::failures::Failure::invalid_harness(format!(
                "persisted cgroup_name {persisted_cgroup} for lease {} is invalid",
                target.allocation_id
            )));
        }
        if persisted_cgroup != plan.cgroup_name {
            return Err(molten::failures::Failure::invalid_harness(format!(
                "persisted cgroup_name {persisted_cgroup} does not match expected leaf {}",
                plan.cgroup_name
            )));
        }
    }

    if let Some(root) = args.cgroup_root.as_ref() {
        actuator.set_cgroup_root(Some(root.clone()));
    }

    let target_alloc = super::book::persisted_to_allocation(&target, &probed);
    let (evidence, cgroup_removed) = actuator
        .release_with_cgroup_status(&target_alloc)
        .map_err(|issue| molten::failures::Failure::invalid_harness(issue.message))?;

    let remaining: Vec<super::book::PersistedReservation> =
        existing_live.into_iter().filter(|rec| rec.allocation_id != target.allocation_id).collect();
    super::book::persist_live_reservations(&args.state_root, remaining)?;

    Ok(ComputeReleaseReceipt {
        schema: String::from(molten::compute_capacity::RESERVATION_SCHEMA),
        allocation_id: evidence.allocation_id,
        host_id: target.host_id,
        view_id: target.view_id,
        released: evidence.is_released,
        cgroup_name: plan.cgroup_name,
        cgroup_removed,
        backend_ref: evidence.backend_ref,
    })
}

pub(super) fn run_release(args: &super::input::ComputeReleaseArgs) -> molten::failures::Result<()> {
    let receipt = execute_release(args)?;
    if args.json {
        let rendered = serde_json::to_string_pretty(&receipt)
            .map_err(|err| molten::failures::Failure::invalid_harness(err.to_string()))?;
        println!("{rendered}");
    } else {
        println!(
            "COMPUTE RELEASE OK | allocation={} | view={} | cgroup={} | cgroup_removed={} | backend_ref={}",
            receipt.allocation_id, receipt.view_id, receipt.cgroup_name, receipt.cgroup_removed, receipt.backend_ref
        );
    }
    Ok(())
}
