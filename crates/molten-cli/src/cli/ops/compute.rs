//! Operator commands for live hardware compute offers, reservations, and strictly read-only
//! compute capacity inspection (`molten compute offers`, `molten compute reserve`,
//! `molten compute top`).

use std::fmt::Write as _;
use std::path::PathBuf;

use molten::compute_capacity::Allocation;
use molten::compute_capacity::AllocationKind;
use molten::compute_capacity::Claim;
use molten::compute_capacity::ComputeBackendPort as _;
use molten::compute_capacity::EnforcementStrength;
use molten::compute_capacity::LiveComputeActuator;
use molten::compute_capacity::LiveHostComputeProbe;
use molten::compute_capacity::PoolKind;
use molten::compute_capacity::ProbeConfig;
use molten::compute_capacity::ProbedHostCapacity;
use molten::compute_capacity::RESERVATION_SCHEMA;
use molten::compute_capacity::ReservationStatus;

/// Maximum rendered size of a `molten compute top` report (64 KiB).
pub const MAX_COMPUTE_TOP_RENDER_BYTES: usize = 65_536;

/// Subcommands under `molten compute`.
#[derive(Debug, clap::Subcommand)]
pub(crate) enum ComputeCommand {
    /// Probe live host hardware and emit canonical compute offers (strictly read-only).
    Offers(ComputeOffersArgs),
    /// Reserve host compute capacity and compute a fail-closed isolation plan.
    Reserve(ComputeReserveArgs),
    /// Strictly read-only live compute capacity and accelerator dashboard.
    Top(ComputeTopArgs),
}

/// CLI arguments for `molten compute offers`.
#[derive(Debug, clap::Args)]
pub(crate) struct ComputeOffersArgs {
    /// Emit structured JSON instead of human-readable output.
    #[arg(long)]
    pub(crate) json: bool,
    /// Optional logical host identifier override.
    #[arg(long)]
    pub(crate) host_id: Option<String>,
    /// Optional authority identifier override.
    #[arg(long)]
    pub(crate) authority_id: Option<String>,
}

/// CLI arguments for `molten compute reserve`.
#[derive(Debug, clap::Args)]
pub(crate) struct ComputeReserveArgs {
    /// Advertised view ID to reserve (for example `view:tenstorrent-0` or `view:host-cpu-ram`).
    #[arg(long)]
    pub(crate) view: String,
    /// Pool claim in `POOL_ID=QUANTITY` format (repeatable).
    #[arg(long = "pool", required = true)]
    pub(crate) pools: Vec<String>,
    /// Consumer identity acquiring the reservation lease.
    #[arg(long, default_value = "operator-cli")]
    pub(crate) consumer: String,
    /// Optional explicit operation identifier.
    #[arg(long)]
    pub(crate) operation_id: Option<String>,
    /// Lease duration in seconds (must be >= 1).
    #[arg(long, default_value_t = 60)]
    pub(crate) ttl_secs: u64,
    /// Optional cgroup v2 directory for symlink-safe isolation materialization.
    #[arg(long)]
    pub(crate) cgroup_root: Option<PathBuf>,
    /// Optional logical host identifier override.
    #[arg(long)]
    pub(crate) host_id: Option<String>,
    /// Emit structured JSON instead of human-readable output.
    #[arg(long)]
    pub(crate) json: bool,
}

/// CLI arguments for `molten compute top`.
#[derive(Debug, clap::Args)]
pub(crate) struct ComputeTopArgs {
    /// Optional node state directory to inspect strictly read-only.
    #[arg(long)]
    pub(crate) state_root: Option<PathBuf>,
    /// Optional logical host identifier override.
    #[arg(long)]
    pub(crate) host_id: Option<String>,
    /// Emit structured JSON instead of human-readable output.
    #[arg(long)]
    pub(crate) json: bool,
}

pub(crate) fn run(command: ComputeCommand) -> molten::failures::Result<()> {
    match command {
        ComputeCommand::Offers(args) => run_offers(&args),
        ComputeCommand::Reserve(args) => run_reserve(&args),
        ComputeCommand::Top(args) => run_top(&args),
    }
}

/// Probe the live host strictly read-only and build a canonical offer + inventory bundle.
pub fn probe_live_host_readonly(
    host_id: Option<&str>,
    authority_id: Option<&str>,
) -> molten::failures::Result<ProbedHostCapacity> {
    let resolved_host = host_id
        .filter(|id| !id.is_empty())
        .map(String::from)
        .unwrap_or_else(molten_node_host::compute_agent::host_fs::read_hostname);
    let resolved_authority = authority_id
        .filter(|id| !id.is_empty())
        .map(String::from)
        .unwrap_or_else(|| format!("authority:{resolved_host}"));
    let mut probe = LiveHostComputeProbe::new(ProbeConfig::new(resolved_authority), Some(resolved_host));
    probe.probe_now().map_err(|err| molten::failures::Failure::invalid_harness(err.to_string()))
}

fn run_offers(args: &ComputeOffersArgs) -> molten::failures::Result<()> {
    let probed = probe_live_host_readonly(args.host_id.as_deref(), args.authority_id.as_deref())?;
    if args.json {
        println!("{}", render_offers_json(&probed)?);
    } else {
        print!("{}", render_offers_text(&probed));
    }
    Ok(())
}

fn run_reserve(args: &ComputeReserveArgs) -> molten::failures::Result<()> {
    if args.ttl_secs == 0 {
        return Err(molten::failures::Failure::invalid_harness("reserve --ttl-secs must be >= 1"));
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

    let now_epoch = probed.offer.observed_at;
    let valid_until = now_epoch.saturating_add(args.ttl_secs);
    let operation_id = args.operation_id.clone().unwrap_or_else(|| format!("op-{}-{}", args.consumer, now_epoch));
    let allocation_id = format!("alloc-{}", operation_id);

    let mut authority_ids = Vec::new();
    for claim in &claims {
        if let Some(pool) = probed.offer.pools.iter().find(|p| p.id == claim.pool_id)
            && !authority_ids.contains(&pool.authority_id)
        {
            authority_ids.push(pool.authority_id.clone());
        }
    }

    let allocation = Allocation {
        schema: String::from(RESERVATION_SCHEMA),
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
        claims,
        serving_allocation_id: None,
        kind: AllocationKind::Execution,
        status: ReservationStatus::Intent,
        enforcement: EnforcementStrength::LogicalFenceOnly,
        activation_backend_ref: None,
    };

    let mut actuator = LiveComputeActuator::from_probed(&probed, args.cgroup_root.clone(), now_epoch);
    let evidence = actuator
        .activate(&allocation)
        .map_err(|issue| molten::failures::Failure::invalid_harness(issue.message))?;
    let plan = actuator
        .active_plan(&allocation.id)
        .ok_or_else(|| molten::failures::Failure::invalid_harness("activated reservation missing isolation plan"))?;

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

fn run_top(args: &ComputeTopArgs) -> molten::failures::Result<()> {
    if let Some(root) = args.state_root.as_deref()
        && !root.is_dir()
    {
        return Err(molten::failures::Failure::invalid_harness(format!(
            "compute top state_root {} does not exist or is not a directory",
            root.display()
        )));
    }
    let probed = probe_live_host_readonly(args.host_id.as_deref(), None)?;
    let has_store_db = args.state_root.as_deref().is_some_and(|root| root.join("compute-capacity.redb").is_file());

    if args.json {
        let inv_val: serde_json::Value = serde_json::from_str(&probed.inventory.to_json_string())
            .map_err(|err| molten::failures::Failure::invalid_harness(err.to_string()))?;
        let payload = serde_json::json!({
            "host_id": probed.offer.host_id,
            "offer_schema": probed.offer.schema,
            "inventory_ref": probed.inventory_ref,
            "backend": probed.offer.compatibility.backend,
            "topology": probed.offer.compatibility.topology,
            "pools_count": probed.offer.pools.len(),
            "views_count": probed.offer.views.len(),
            "has_compute_store": has_store_db,
            "inventory": inv_val,
        });
        let rendered = serde_json::to_string_pretty(&payload)
            .map_err(|err| molten::failures::Failure::invalid_harness(err.to_string()))?;
        println!("{rendered}");
    } else {
        print!("{}", render_compute_top(&probed, has_store_db));
    }
    Ok(())
}

fn parse_pool_claims(raw_specs: &[String]) -> molten::failures::Result<Vec<Claim>> {
    let mut claims = Vec::with_capacity(raw_specs.len());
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
        claims.push(Claim {
            pool_id: pool_id.to_string(),
            quantity: qty,
        });
    }
    Ok(claims)
}

/// Render `molten compute offers --json` output deterministically.
pub fn render_offers_json(probed: &ProbedHostCapacity) -> molten::failures::Result<String> {
    let inv_json: serde_json::Value = serde_json::from_str(&probed.inventory.to_json_string())
        .map_err(|err| molten::failures::Failure::invalid_harness(err.to_string()))?;
    let pools: Vec<serde_json::Value> = probed
        .offer
        .pools
        .iter()
        .map(|p| {
            serde_json::json!({
                "id": p.id,
                "kind": pool_kind_label(p.kind),
                "authority_id": p.authority_id,
                "total": p.total,
                "allocatable": p.allocatable,
                "observed_used": p.observed_used,
                "observed_free": p.observed_free,
            })
        })
        .collect();
    let views: Vec<serde_json::Value> = probed
        .offer
        .views
        .iter()
        .map(|v| {
            serde_json::json!({
                "id": v.id,
                "device_id": v.device_id,
                "backing_pools": v.backing_pools,
                "is_grouping_enforced": v.is_grouping_enforced,
            })
        })
        .collect();
    let root = serde_json::json!({
        "offer": {
            "schema": probed.offer.schema,
            "host_id": probed.offer.host_id,
            "revision": probed.offer.revision,
            "observed_at": probed.offer.observed_at,
            "expires_at": probed.offer.expires_at,
            "backend": probed.offer.compatibility.backend,
            "runtime": probed.offer.compatibility.runtime,
            "architecture": probed.offer.compatibility.architecture,
            "topology": probed.offer.compatibility.topology,
            "inventory_ref": probed.inventory_ref,
            "pools": pools,
            "views": views,
        },
        "inventory": inv_json,
    });
    serde_json::to_string_pretty(&root).map_err(|err| molten::failures::Failure::invalid_harness(err.to_string()))
}

/// Render human-readable `molten compute offers` output.
#[must_use]
pub fn render_offers_text(probed: &ProbedHostCapacity) -> String {
    let inv = &probed.inventory;
    let mut out = String::with_capacity(1_024);
    let _ = writeln!(
        &mut out,
        "COMPUTE OFFER | host={} | schema={} | backend={} | topology={} | ref={}",
        probed.offer.host_id,
        probed.offer.schema,
        probed.offer.compatibility.backend.as_deref().unwrap_or("unknown"),
        probed.offer.compatibility.topology.as_deref().unwrap_or("unknown"),
        probed.inventory_ref,
    );
    let _ = writeln!(
        &mut out,
        "CPU           | arch={} | logical={} | physical={} | amx={} | model={}",
        inv.cpu.architecture,
        inv.cpu.logical_cores,
        inv.cpu.physical_cores,
        if inv.cpu.has_amx { "yes" } else { "no" },
        inv.cpu.model_name,
    );
    let _ = writeln!(
        &mut out,
        "MEMORY        | total={}MiB | available={}MiB | unified_gpu_headroom={}MiB",
        inv.memory.total_bytes / (1024 * 1024),
        inv.memory.available_bytes / (1024 * 1024),
        inv.memory.unified_gpu_headroom_bytes / (1024 * 1024),
    );
    for pool in &probed.offer.pools {
        let _ = writeln!(
            &mut out,
            "  POOL {:<28} kind={:<18} total={} free={}",
            pool.id,
            pool_kind_label(pool.kind),
            pool.total,
            pool.observed_free.unwrap_or(0),
        );
    }
    for view in &probed.offer.views {
        let _ = writeln!(
            &mut out,
            "  VIEW {:<28} device={:<20} pools=[{}]",
            view.id,
            view.device_id,
            view.backing_pools.join(","),
        );
    }
    out
}

/// Render a crisp, bounded, strictly read-only `molten compute top` dashboard.
#[must_use]
pub fn render_compute_top(probed: &ProbedHostCapacity, has_store_db: bool) -> String {
    let inv = &probed.inventory;
    let mut out = String::with_capacity(1_024);
    let _ = writeln!(
        &mut out,
        "ASPEN COMPUTE TOP | host={} | arch={} | backend={} | topology={} | store={}",
        inv.host_id,
        inv.cpu.architecture,
        probed.offer.compatibility.backend.as_deref().unwrap_or("unknown"),
        probed.offer.compatibility.topology.as_deref().unwrap_or("unknown"),
        if has_store_db { "present" } else { "stateless" },
    );
    let _ = writeln!(
        &mut out,
        "CPU               | {} ({} logical / {} physical, banks={}, amx={})",
        inv.cpu.model_name,
        inv.cpu.logical_cores,
        inv.cpu.physical_cores,
        inv.cpu.banks.len(),
        if inv.cpu.has_amx { "yes" } else { "no" },
    );
    let _ = writeln!(
        &mut out,
        "MEMORY            | host={}MiB avail={}MiB | unified_gpu={}MiB headroom={}MiB",
        inv.memory.total_bytes / (1024 * 1024),
        inv.memory.available_bytes / (1024 * 1024),
        inv.memory.unified_gpu_total_bytes / (1024 * 1024),
        inv.memory.unified_gpu_headroom_bytes / (1024 * 1024),
    );
    let _ = writeln!(&mut out, "ACCELERATORS      | count={}", inv.accelerators.len());
    for dev in &inv.accelerators {
        let _ = writeln!(
            &mut out,
            "  - {:<18} kind={:<22} path={:<22} exclusive={} hotplug={} model={}",
            dev.id,
            dev.kind.as_str(),
            dev.device_path,
            if dev.is_exclusive { "yes" } else { "no" },
            if dev.is_hotplug { "yes" } else { "no" },
            dev.model,
        );
    }
    let _ = writeln!(&mut out, "INTERCONNECTS     | count={}", inv.interconnects.len());
    for link in &inv.interconnects {
        let _ = writeln!(
            &mut out,
            "  - {:<16} kind={:<12} mtu={:<6} state={}",
            link.name,
            link.kind.as_str(),
            link.mtu,
            link.operstate,
        );
    }
    if !inv.hardware_encoders.is_empty() {
        let labels: Vec<String> =
            inv.hardware_encoders.iter().map(|e| format!("{}({})", e.kind.as_str(), e.device_path)).collect();
        let _ = writeln!(&mut out, "ENCODERS          | {}", labels.join(", "));
    }
    if out.len() > MAX_COMPUTE_TOP_RENDER_BYTES {
        let mut end = MAX_COMPUTE_TOP_RENDER_BYTES;
        while end > 0 && !out.is_char_boundary(end) {
            end -= 1;
        }
        out.truncate(end);
    }
    out
}

const fn pool_kind_label(kind: PoolKind) -> &'static str {
    match kind {
        PoolKind::DedicatedMemoryBytes => "dedicated_memory",
        PoolKind::UnifiedMemoryBytes => "unified_memory",
        PoolKind::Chips => "chips",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compute_offers_and_top_are_strictly_readonly_on_live_host() {
        let dir = tempfile::tempdir().expect("tempdir");
        assert!(std::fs::read_dir(dir.path()).expect("read_dir").next().is_none());

        let probed = probe_live_host_readonly(None, None).expect("live probe");
        let json = render_offers_json(&probed).expect("offers json");
        let parsed: serde_json::Value = serde_json::from_str(&json).expect("parse offers json");
        assert_eq!(parsed["offer"]["schema"], "molten.compute.offer.v1");

        let top_text = render_compute_top(&probed, false);
        assert!(top_text.contains("ASPEN COMPUTE TOP"));
        assert!(top_text.len() <= MAX_COMPUTE_TOP_RENDER_BYTES);

        // Run top command against empty state_root and prove zero mutation.
        run_top(&ComputeTopArgs {
            state_root: Some(dir.path().to_path_buf()),
            host_id: None,
            json: false,
        })
        .expect("run compute top");
        assert!(
            std::fs::read_dir(dir.path()).expect("read_dir after").next().is_none(),
            "molten compute top must never create or mutate files in state_root"
        );
    }

    #[test]
    fn compute_reserve_activates_host_ram_and_rejects_invalid_claims() {
        run_reserve(&ComputeReserveArgs {
            view: String::from("view:host-cpu-ram"),
            pools: vec![String::from("pool:host-ram=1048576")],
            consumer: String::from("test-op"),
            operation_id: Some(String::from("op-cli-test-1")),
            ttl_secs: 30,
            cgroup_root: None,
            host_id: None,
            json: true,
        })
        .expect("valid host-ram reservation");

        // Zero TTL rejected fail-closed.
        let err = run_reserve(&ComputeReserveArgs {
            view: String::from("view:host-cpu-ram"),
            pools: vec![String::from("pool:host-ram=1048576")],
            consumer: String::from("test-op"),
            operation_id: None,
            ttl_secs: 0,
            cgroup_root: None,
            host_id: None,
            json: false,
        });
        assert!(err.is_err());

        // Malformed pool claim rejected fail-closed.
        assert!(parse_pool_claims(&[String::from("missing_equals")]).is_err());
    }
}
