use std::collections::BTreeSet;

use molten::compute_capacity::Allocation;
use molten::compute_capacity::AllocationKind;
use molten::compute_capacity::Claim;
use molten::compute_capacity::ComputeBackendPort as _;
use molten::compute_capacity::EnforcementStrength;
use molten::compute_capacity::LiveComputeActuator;
use molten::compute_capacity::MAX_ITEMS;
use molten::compute_capacity::RESERVATION_SCHEMA;
use molten::compute_capacity::ReservationStatus;

use super::MAX_RESERVATION_TTL_SECS;
use super::args::ComputeReserveArgs;
use super::args::validate_cli_id;
use super::ledger::PersistedClaim;
use super::ledger::PersistedReservation;
use super::ledger::load_live_reservations_readonly;
use super::ledger::persist_live_reservations;
use super::ledger::persisted_to_allocation;
use super::probe_live_host_readonly;

pub(super) fn run_reserve(args: &ComputeReserveArgs) -> molten::failures::Result<()> {
    if args.ttl_secs == 0 || args.ttl_secs > MAX_RESERVATION_TTL_SECS {
        return Err(molten::failures::Failure::invalid_harness(format!(
            "reserve --ttl-secs must be within 1..={MAX_RESERVATION_TTL_SECS}"
        )));
    }
    validate_cli_id(&args.view, "--view")?;
    validate_cli_id(&args.consumer, "--consumer")?;
    if let Some(op) = args.operation_id.as_deref() {
        validate_cli_id(op, "--operation-id")?;
    }

    let probed = probe_live_host_readonly(args.host_id.as_deref(), None)?;
    let claims = parse_pool_claims(&args.pools)?;
    let view = probed.offer.views.iter().find(|v| v.id == args.view).ok_or_else(|| {
        let known: Vec<&str> = probed.offer.views.iter().map(|v| v.id.as_str()).collect();
        molten::failures::Failure::invalid_harness(format!(
            "unknown compute view {}; available views: {}",
            args.view,
            known.join(", ")
        ))
    })?;

    // Validate every claimed pool belongs to the target view, and grouped views claim all backing
    // pools.
    for claim in &claims {
        if !view.backing_pools.contains(&claim.pool_id) {
            return Err(molten::failures::Failure::invalid_harness(format!(
                "pool {} is not a backing pool of view {}",
                claim.pool_id, view.id
            )));
        }
    }
    if view.is_grouping_enforced {
        for required_pool in &view.backing_pools {
            if !claims.iter().any(|claim| &claim.pool_id == required_pool) {
                return Err(molten::failures::Failure::invalid_harness(format!(
                    "grouped view {} requires claiming backing pool {required_pool}",
                    view.id
                )));
            }
        }
    }

    let now_epoch = probed.offer.observed_at;
    let valid_until = now_epoch
        .checked_add(args.ttl_secs)
        .ok_or_else(|| molten::failures::Failure::invalid_harness("reservation valid_until timestamp overflow"))?;
    let operation_id = args.operation_id.clone().unwrap_or_else(|| format!("op-{}-{}", args.consumer, now_epoch));
    validate_cli_id(&operation_id, "operation_id")?;
    let allocation_id = format!("alloc-{operation_id}");
    validate_cli_id(&allocation_id, "allocation_id")?;

    let mut authority_ids = Vec::with_capacity(claims.len());
    for claim in &claims {
        if let Some(pool) = probed.offer.pools.iter().find(|p| p.id == claim.pool_id)
            && !authority_ids.contains(&pool.authority_id)
        {
            authority_ids.push(pool.authority_id.clone());
        }
    }

    let allocation = Allocation {
        schema: String::from(RESERVATION_SCHEMA),
        id: allocation_id.clone(),
        host_id: probed.offer.host_id.clone(),
        host_incarnation: probed.offer.host_incarnation.clone(),
        device_incarnation: probed.offer.device_incarnation.clone(),
        offer_revision: probed.offer.revision,
        topology_generation: probed.offer.topology_generation,
        charge_cursor: 1,
        charge_at: now_epoch,
        valid_until,
        authority_ids,
        view_id: view.id.clone(),
        granularity: view.granularity,
        consumer_id: args.consumer.clone(),
        operation_id: operation_id.clone(),
        attempt_id: String::from("attempt-1"),
        owner_generation: 1,
        grant_ref: probed.inventory_ref.clone(),
        claims: claims.clone(),
        serving_allocation_id: None,
        kind: AllocationKind::Execution,
        status: ReservationStatus::Intent,
        enforcement: EnforcementStrength::LogicalFenceOnly,
        activation_backend_ref: None,
    };

    // Load durable active reservations from --state-root (reaping expired leases first) so
    // repeated CLI invocations enforce cross-invocation exclusion and capacity ceilings.
    let mut existing_live = if let Some(state_root) = args.state_root.as_deref() {
        load_live_reservations_readonly(state_root, now_epoch)?
    } else {
        Vec::new()
    };

    // Replay existing live reservations in an accounting-only actuator first so we do not
    // recreate already-materialized cgroup directories, then attach cgroup_root only if needed.
    let mut actuator = LiveComputeActuator::from_probed(&probed, None, now_epoch);
    for prior in &existing_live {
        if prior.host_id != probed.offer.host_id {
            continue;
        }
        let prior_alloc = persisted_to_allocation(prior, &probed);
        actuator.activate(&prior_alloc).map_err(|issue| {
            molten::failures::Failure::invalid_harness(format!(
                "failed to replay active reservation {}: {}",
                prior.allocation_id, issue.message
            ))
        })?;
    }

    // If cgroup_root is requested, validate isolation via actuator first, materialize cgroup, then
    // persist durable ledger atomically.
    let evidence = actuator
        .activate(&allocation)
        .map_err(|issue| molten::failures::Failure::invalid_harness(issue.message))?;
    let mut plan = actuator
        .active_plan(&allocation.id)
        .cloned()
        .ok_or_else(|| molten::failures::Failure::invalid_harness("activated reservation missing isolation plan"))?;

    if let Some(cgroup_root) = args.cgroup_root.as_deref() {
        let materialized = molten_node_host::compute_agent::host_fs::materialize_cgroup_v2(
            cgroup_root,
            &plan.cgroup_name,
            plan.cgroup_cpu_max.as_deref(),
            plan.cgroup_memory_max_bytes,
        )?;
        plan.materialized_cgroup_path = Some(materialized);
    }

    if let Some(state_root) = args.state_root.as_deref() {
        if !existing_live.iter().any(|r| r.allocation_id == allocation_id) {
            if existing_live.len() >= MAX_ITEMS {
                return Err(molten::failures::Failure::invalid_harness(
                    "compute reservation ledger reached maximum capacity",
                ));
            }
            existing_live.push(PersistedReservation {
                allocation_id: allocation_id.clone(),
                host_id: probed.offer.host_id.clone(),
                view_id: view.id.clone(),
                consumer_id: args.consumer.clone(),
                operation_id,
                valid_until,
                backend_ref: evidence.backend_ref.clone(),
                claims: claims
                    .iter()
                    .map(|c| PersistedClaim {
                        pool_id: c.pool_id.clone(),
                        quantity: c.quantity,
                    })
                    .collect(),
            });
        }
        persist_live_reservations(state_root, existing_live)?;
    }

    if args.json {
        let plan_json: serde_json::Value = serde_json::from_str(&plan.to_json_string())
            .map_err(|err| molten::failures::Failure::invalid_harness(err.to_string()))?;
        let payload = serde_json::json!({
            "schema": RESERVATION_SCHEMA,
            "allocation_id": evidence.allocation_id,
            "backend_ref": evidence.backend_ref,
            "is_active": evidence.is_active,
            "valid_until": valid_until,
            "isolation_plan": plan_json,
        });
        let rendered = serde_json::to_string_pretty(&payload)
            .map_err(|err| molten::failures::Failure::invalid_harness(err.to_string()))?;
        println!("{rendered}");
    } else {
        println!(
            "COMPUTE RESERVE OK | allocation={} | view={} | valid_until={} | backend_ref={}",
            evidence.allocation_id, plan.view_id, plan.valid_until, evidence.backend_ref
        );
        println!(
            "ISOLATION          | cgroup={} | cpu.max={} | memory.max={}",
            plan.cgroup_name,
            plan.cgroup_cpu_max.as_deref().unwrap_or("none"),
            plan.cgroup_memory_max_bytes.map_or_else(|| String::from("unbounded"), |b| format!("{b}B")),
        );
        if !plan.env_vars.is_empty() {
            let pairs: Vec<String> = plan.env_vars.iter().map(|(k, v)| format!("{k}={v}")).collect();
            println!("DEVICE ENV         | {}", pairs.join(" "));
        }
        if !plan.exclusive_device_locks.is_empty() {
            let locks: Vec<&str> = plan.exclusive_device_locks.iter().map(String::as_str).collect();
            println!("EXCLUSIVE LOCKS    | {}", locks.join(", "));
        }
    }
    Ok(())
}

pub(super) fn parse_pool_claims(raw_specs: &[String]) -> molten::failures::Result<Vec<Claim>> {
    if raw_specs.is_empty() || raw_specs.len() > MAX_ITEMS {
        return Err(molten::failures::Failure::invalid_harness(format!(
            "pool claims count must be within 1..={MAX_ITEMS}"
        )));
    }
    let mut claims = Vec::with_capacity(raw_specs.len());
    let mut seen = BTreeSet::new();
    for spec in raw_specs {
        let Some((pool_id, qty_str)) = spec.split_once('=') else {
            return Err(molten::failures::Failure::invalid_harness(format!(
                "invalid --pool specification '{spec}'; expected POOL_ID=QUANTITY"
            )));
        };
        let qty = qty_str.parse::<u64>().map_err(|_| {
            molten::failures::Failure::invalid_harness(format!("invalid quantity in --pool specification '{spec}'"))
        })?;
        if pool_id.is_empty() || qty == 0 {
            return Err(molten::failures::Failure::invalid_harness(format!(
                "invalid empty pool id or zero quantity in '{spec}'"
            )));
        }
        validate_cli_id(pool_id, "pool_id")?;
        if !seen.insert(pool_id.to_string()) {
            return Err(molten::failures::Failure::invalid_harness(format!("duplicate --pool claim for {pool_id}")));
        }
        claims.push(Claim {
            pool_id: pool_id.to_string(),
            quantity: qty,
        });
    }
    Ok(claims)
}
