use molten::compute_capacity::ComputeBackendPort as _;

fn validate_reserve_request<'a>(
    args: &super::super::input::ComputeReserveArgs,
    probed: &'a molten::compute_capacity::ProbedHostResources,
    claims: &[molten::compute_capacity::Claim],
) -> molten::failures::Result<&'a molten::compute_capacity::View> {
    let view = probed.offer.views.iter().find(|v| v.id == args.view).ok_or_else(|| {
        let known: Vec<&str> = probed.offer.views.iter().map(|v| v.id.as_str()).collect();
        molten::failures::Failure::invalid_harness(format!(
            "unknown compute view {}; available views: {}",
            args.view,
            known.join(", ")
        ))
    })?;
    for claim in claims {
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
    debug_assert_eq!(view.id, args.view);
    debug_assert!(claims.iter().all(|claim| view.backing_pools.contains(&claim.pool_id)));
    Ok(view)
}

fn build_reservation_allocation(
    args: &super::super::input::ComputeReserveArgs,
    probed: &molten::compute_capacity::ProbedHostResources,
    view: &molten::compute_capacity::View,
    claims: &[molten::compute_capacity::Claim],
) -> molten::failures::Result<molten::compute_capacity::Allocation> {
    let now_epoch = probed.offer.observed_at;
    let valid_until = now_epoch
        .checked_add(args.ttl_secs)
        .ok_or_else(|| molten::failures::Failure::invalid_harness("reservation valid_until timestamp overflow"))?;
    let operation_id = args.operation_id.clone().unwrap_or_else(|| format!("op-{}-{}", args.consumer, now_epoch));
    super::super::input::validate_identifier(&operation_id, super::super::input::FieldName("operation_id"))?;
    let allocation_id = format!("alloc-{operation_id}");
    super::super::input::validate_identifier(&allocation_id, super::super::input::FieldName("allocation_id"))?;
    debug_assert!(valid_until >= now_epoch);
    debug_assert!(allocation_id.starts_with("alloc-"));

    let mut authority_ids = Vec::with_capacity(claims.len());
    for claim in claims {
        if let Some(pool) = probed.offer.pools.iter().find(|p| p.id == claim.pool_id)
            && !authority_ids.contains(&pool.authority_id)
        {
            authority_ids.push(pool.authority_id.clone());
        }
    }

    Ok(molten::compute_capacity::Allocation {
        schema: String::from(molten::compute_capacity::RESERVATION_SCHEMA),
        id: allocation_id,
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
        operation_id,
        attempt_id: String::from("attempt-1"),
        owner_generation: 1,
        grant_ref: probed.inventory_ref.clone(),
        claims: claims.to_vec(),
        serving_allocation_id: None,
        kind: molten::compute_capacity::AllocationKind::Execution,
        status: molten::compute_capacity::ReservationStatus::Intent,
        enforcement: molten::compute_capacity::EnforcementStrength::LogicalFenceOnly,
        activation_backend_ref: None,
    })
}

fn replay_and_activate_reservation(
    probed: &molten::compute_capacity::ProbedHostResources,
    existing_live: &[super::super::book::PersistedReservation],
    allocation: &molten::compute_capacity::Allocation,
    cgroup_root: Option<&std::path::Path>,
) -> molten::failures::Result<(
    molten::compute_capacity::ActivationEvidence,
    molten::compute_capacity::ReservationIsolationPlan,
)> {
    let mut actuator = molten::compute_capacity::LiveHostActuator::from_probed(probed, None, probed.offer.observed_at);
    for prior in existing_live {
        if prior.host_id != probed.offer.host_id {
            continue;
        }
        let prior_alloc = super::super::book::persisted_to_allocation(prior, probed);
        actuator.activate(&prior_alloc).map_err(|issue| {
            molten::failures::Failure::invalid_harness(format!(
                "failed to replay active reservation {}: {}",
                prior.allocation_id, issue.message
            ))
        })?;
    }
    let evidence = actuator
        .activate(allocation)
        .map_err(|issue| molten::failures::Failure::invalid_harness(issue.message))?;
    let mut plan = actuator
        .active_plan(&allocation.id)
        .cloned()
        .ok_or_else(|| molten::failures::Failure::invalid_harness("activated reservation missing isolation plan"))?;
    if let Some(root) = cgroup_root {
        let materialized = molten_node_host::compute_agent::host_fs::materialize_cgroup_v2(
            root,
            &plan.cgroup_name,
            plan.cgroup_cpu_max.as_deref(),
            plan.cgroup_memory_max_bytes,
        )?;
        plan.materialized_cgroup_path = Some(materialized);
    }
    debug_assert_eq!(evidence.allocation_id, allocation.id);
    debug_assert!(!plan.cgroup_name.is_empty());
    Ok((evidence, plan))
}

fn persist_reservation_ledger(
    state_root: &std::path::Path,
    mut existing_live: Vec<super::super::book::PersistedReservation>,
    allocation: &molten::compute_capacity::Allocation,
    backend_ref: &str,
    plan: &molten::compute_capacity::ReservationIsolationPlan,
) -> molten::failures::Result<()> {
    debug_assert!(!backend_ref.is_empty());
    if !existing_live.iter().any(|r| r.allocation_id == allocation.id) {
        if existing_live.len() >= molten::compute_capacity::MAX_ITEMS {
            return Err(molten::failures::Failure::invalid_harness(
                "compute reservation ledger reached maximum capacity",
            ));
        }
        existing_live.push(super::super::book::PersistedReservation {
            allocation_id: allocation.id.clone(),
            host_id: allocation.host_id.clone(),
            view_id: allocation.view_id.clone(),
            consumer_id: allocation.consumer_id.clone(),
            operation_id: allocation.operation_id.clone(),
            valid_until: allocation.valid_until,
            backend_ref: String::from(backend_ref),
            cgroup_name: Some(plan.cgroup_name.clone()),
            env_vars: plan.env_vars.clone(),
            claims: allocation
                .claims
                .iter()
                .map(|c| super::super::book::PersistedClaim {
                    pool_id: c.pool_id.clone(),
                    quantity: c.quantity,
                })
                .collect(),
        });
    }
    debug_assert!(existing_live.iter().any(|r| r.allocation_id == allocation.id));
    super::super::book::persist_live_reservations(state_root, existing_live)
}

fn print_reserve_output(
    evidence: &molten::compute_capacity::ActivationEvidence,
    plan: &molten::compute_capacity::ReservationIsolationPlan,
    valid_until: u64,
    as_json: bool,
) -> molten::failures::Result<()> {
    debug_assert!(!evidence.allocation_id.is_empty());
    debug_assert!(!plan.cgroup_name.is_empty());
    if as_json {
        let plan_json: serde_json::Value = serde_json::from_str(&plan.to_json_string())
            .map_err(|err| molten::failures::Failure::invalid_harness(err.to_string()))?;
        let payload = serde_json::json!({
            "schema": molten::compute_capacity::RESERVATION_SCHEMA,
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

pub(in super::super) fn run_reserve(args: &super::super::input::ComputeReserveArgs) -> molten::failures::Result<()> {
    if args.ttl_secs == 0 || args.ttl_secs > super::super::MAX_RESERVATION_TTL_SECS {
        return Err(molten::failures::Failure::invalid_harness(format!(
            "reserve --ttl-secs must be within 1..={}",
            super::super::MAX_RESERVATION_TTL_SECS
        )));
    }
    super::super::input::validate_identifier(&args.view, super::super::input::FieldName("--view"))?;
    super::super::input::validate_identifier(&args.consumer, super::super::input::FieldName("--consumer"))?;
    if let Some(op) = args.operation_id.as_deref() {
        super::super::input::validate_identifier(op, super::super::input::FieldName("--operation-id"))?;
    }

    let probed = super::super::probe_live_host_readonly(args.host_id.as_deref(), None)?;
    let claims = parse_pool_claims(&args.pools)?;
    let view = validate_reserve_request(args, &probed, &claims)?;
    let allocation = build_reservation_allocation(args, &probed, view, &claims)?;
    let existing_live = if let Some(state_root) = args.state_root.as_deref() {
        super::super::book::load_live_reservations_readonly(state_root, probed.offer.observed_at)?
    } else {
        Vec::new()
    };
    let (evidence, plan) =
        replay_and_activate_reservation(&probed, &existing_live, &allocation, args.cgroup_root.as_deref())?;
    if let Some(state_root) = args.state_root.as_deref() {
        persist_reservation_ledger(state_root, existing_live, &allocation, &evidence.backend_ref, &plan)?;
    }
    debug_assert!(args.ttl_secs >= 1 && args.ttl_secs <= super::super::MAX_RESERVATION_TTL_SECS);
    debug_assert!(!claims.is_empty());
    print_reserve_output(&evidence, &plan, allocation.valid_until, args.json)
}

fn parse_single_pool_spec(spec: &str) -> molten::failures::Result<(&str, u64)> {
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
    super::super::input::validate_identifier(pool_id, super::super::input::FieldName("pool_id"))?;
    Ok((pool_id, qty))
}

fn build_pool_request(pool_id: &str, quantity: u64) -> molten::compute_capacity::Claim {
    molten::compute_capacity::Claim {
        pool_id: pool_id.to_string(),
        quantity,
    }
}

pub(in super::super) fn parse_pool_claims(
    raw_specs: &[String],
) -> molten::failures::Result<Vec<molten::compute_capacity::Claim>> {
    if raw_specs.is_empty() || raw_specs.len() > molten::compute_capacity::MAX_ITEMS {
        return Err(molten::failures::Failure::invalid_harness(format!(
            "pool claims count must be within 1..={}",
            molten::compute_capacity::MAX_ITEMS
        )));
    }
    let mut claims = Vec::with_capacity(raw_specs.len());
    let mut seen = std::collections::BTreeSet::new();
    for spec in raw_specs {
        let (pool_id, qty) = parse_single_pool_spec(spec)?;
        if !seen.insert(pool_id) {
            return Err(molten::failures::Failure::invalid_harness(format!("duplicate --pool claim for {pool_id}")));
        }
        claims.push(build_pool_request(pool_id, qty));
    }
    Ok(claims)
}
