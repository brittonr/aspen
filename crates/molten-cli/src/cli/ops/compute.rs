//! Operator commands for live hardware compute offers, durable reservations, periodic offer
//! serving, and strictly read-only compute capacity inspection (`molten compute offers`,
//! `molten compute reserve`, `molten compute serve`, `molten compute top`).

mod serve;

use std::collections::BTreeSet;
use std::fmt::Write as _;
use std::path::Path;
use std::path::PathBuf;

use molten::compute_capacity::Allocation;
use molten::compute_capacity::AllocationKind;
use molten::compute_capacity::Claim;
use molten::compute_capacity::ComputeBackendPort as _;
use molten::compute_capacity::EnforcementStrength;
use molten::compute_capacity::Granularity;
use molten::compute_capacity::LiveComputeActuator;
use molten::compute_capacity::LiveHostComputeProbe;
use molten::compute_capacity::MAX_ITEMS;
use molten::compute_capacity::MAX_TEXT;
use molten::compute_capacity::PoolKind;
use molten::compute_capacity::ProbeConfig;
use molten::compute_capacity::ProbedHostCapacity;
use molten::compute_capacity::RESERVATION_SCHEMA;
use molten::compute_capacity::ReservationStatus;
use molten::compute_capacity::to_fleet_gres_offer_json;

pub(crate) use self::serve::ComputeServeArgs;
pub use self::serve::ComputeServeSummary;

/// Maximum rendered size of a `molten compute top` report (64 KiB).
pub const MAX_COMPUTE_TOP_RENDER_BYTES: usize = 65_536;
/// Maximum allowed reservation lease TTL via operator CLI (24 hours).
pub const MAX_RESERVATION_TTL_SECS: u64 = 86_400;
/// Durable compute reservation ledger filename stored under `--state-root`.
pub const COMPUTE_LEDGER_FILENAME: &str = "compute-reservations.json";
/// Maximum ledger file size admitted during read/write (1 MiB).
const MAX_COMPUTE_LEDGER_BYTES: u64 = 1_048_576;

/// Subcommands under `molten compute`.
#[derive(Debug, clap::Subcommand)]
pub(crate) enum ComputeCommand {
    /// Probe live host hardware and emit canonical compute offers (strictly read-only).
    Offers(ComputeOffersArgs),
    /// Reserve host compute capacity and compute a fail-closed isolation plan.
    Reserve(ComputeReserveArgs),
    /// Periodically probe live host hardware and atomically emit Kiln-compatible offer JSON.
    Serve(ComputeServeArgs),
    /// Strictly read-only live compute capacity and accelerator dashboard.
    Top(ComputeTopArgs),
}

/// Output wire format for `molten compute offers`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, clap::ValueEnum)]
pub(crate) enum ComputeOffersFormat {
    /// Existing canonical Aspen offer + extended inventory output (100% backward compatible).
    #[default]
    Default,
    /// Kiln-compatible `molten.compute.offer.v1` GRES JSON projection.
    FleetGres,
}

/// CLI arguments for `molten compute offers`.
#[derive(Debug, clap::Args)]
pub(crate) struct ComputeOffersArgs {
    /// Emit structured JSON instead of human-readable output.
    #[arg(long)]
    pub(crate) json: bool,
    /// Offer projection format (`default` or `fleet-gres`).
    #[arg(long, value_enum, default_value_t = ComputeOffersFormat::Default)]
    pub(crate) format: ComputeOffersFormat,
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
    /// Lease duration in seconds (bounded to `1..=86400`).
    #[arg(long, default_value_t = 60)]
    pub(crate) ttl_secs: u64,
    /// Optional node state directory for durable cross-invocation reservation enforcement.
    #[arg(long)]
    pub(crate) state_root: Option<PathBuf>,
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

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
struct PersistedClaim {
    pool_id: String,
    quantity: u64,
}

/// Durable reservation record persisted under `<state-root>/compute-reservations.json`.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct PersistedReservation {
    pub allocation_id: String,
    pub host_id: String,
    pub view_id: String,
    pub consumer_id: String,
    pub operation_id: String,
    pub valid_until: u64,
    pub backend_ref: String,
    claims: Vec<PersistedClaim>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
struct PersistedLedger {
    schema: String,
    reservations: Vec<PersistedReservation>,
}

pub(crate) fn run(command: ComputeCommand) -> molten::failures::Result<()> {
    match command {
        ComputeCommand::Offers(args) => run_offers(&args),
        ComputeCommand::Reserve(args) => run_reserve(&args),
        ComputeCommand::Serve(args) => serve::run_serve(&args),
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
    match args.format {
        ComputeOffersFormat::FleetGres => {
            let observed_at_ms = molten_node_host::compute_agent::host_fs::now_epoch_millis();
            let rendered = to_fleet_gres_offer_json(
                &probed.inventory,
                probed.offer.revision,
                probed.offer.topology_generation,
                observed_at_ms,
            )?;
            println!("{rendered}");
        }
        ComputeOffersFormat::Default => {
            if args.json {
                println!("{}", render_offers_json(&probed)?);
            } else {
                print!("{}", render_offers_text(&probed));
            }
        }
    }
    Ok(())
}

fn validate_cli_id(value: &str, field: &str) -> molten::failures::Result<()> {
    if value.is_empty() || value.len() > MAX_TEXT || value.bytes().any(|b| b.is_ascii_control()) {
        return Err(molten::failures::Failure::invalid_harness(format!(
            "invalid {field}: must be non-empty, <= {MAX_TEXT} bytes, and contain no control characters"
        )));
    }
    Ok(())
}

fn run_reserve(args: &ComputeReserveArgs) -> molten::failures::Result<()> {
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
        let _ = actuator.activate(&prior_alloc);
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

fn persisted_to_allocation(rec: &PersistedReservation, probed: &ProbedHostCapacity) -> Allocation {
    let granularity = probed
        .offer
        .views
        .iter()
        .find(|v| v.id == rec.view_id)
        .map_or(Granularity::Partition, |v| v.granularity);
    Allocation {
        schema: String::from(RESERVATION_SCHEMA),
        id: rec.allocation_id.clone(),
        host_id: rec.host_id.clone(),
        host_incarnation: probed.offer.host_incarnation.clone(),
        device_incarnation: probed.offer.device_incarnation.clone(),
        offer_revision: probed.offer.revision,
        topology_generation: probed.offer.topology_generation,
        charge_cursor: 1,
        charge_at: probed.offer.observed_at,
        valid_until: rec.valid_until,
        authority_ids: vec![probed.offer.host_id.clone()],
        view_id: rec.view_id.clone(),
        granularity,
        consumer_id: rec.consumer_id.clone(),
        operation_id: rec.operation_id.clone(),
        attempt_id: String::from("attempt-1"),
        owner_generation: 1,
        grant_ref: probed.inventory_ref.clone(),
        claims: rec
            .claims
            .iter()
            .map(|c| Claim {
                pool_id: c.pool_id.clone(),
                quantity: c.quantity,
            })
            .collect(),
        serving_allocation_id: None,
        kind: AllocationKind::Execution,
        status: ReservationStatus::Active,
        enforcement: EnforcementStrength::BackendFenced,
        activation_backend_ref: Some(rec.backend_ref.clone()),
    }
}

/// Strictly read-only load of unexpired reservations from `<state-root>/compute-reservations.json`.
///
/// Never creates files, directories, or lockfiles inside `state_root`.
pub fn load_live_reservations_readonly(
    state_root: &Path,
    now_epoch: u64,
) -> molten::failures::Result<Vec<PersistedReservation>> {
    let root = molten_node_host::node_state::DirectoryRoot::open_existing(state_root)?;
    let rel = molten_node_host::node_state::RelativePath::parse(COMPUTE_LEDGER_FILENAME)?;
    if !root.try_exists(&rel)? {
        return Ok(Vec::new());
    }
    let bytes = root.read(&rel, MAX_COMPUTE_LEDGER_BYTES)?;
    let ledger: PersistedLedger = serde_json::from_slice(&bytes)
        .map_err(|err| molten::failures::Failure::invalid_harness(format!("corrupt compute ledger: {err}")))?;
    if ledger.reservations.len() > MAX_ITEMS {
        return Err(molten::failures::Failure::invalid_harness("compute reservation ledger exceeds MAX_ITEMS bound"));
    }
    Ok(ledger.reservations.into_iter().filter(|r| r.valid_until > now_epoch).collect())
}

fn persist_live_reservations(
    state_root: &Path,
    reservations: Vec<PersistedReservation>,
) -> molten::failures::Result<()> {
    let root = molten_node_host::node_state::DirectoryRoot::open_existing(state_root)?;
    let rel = molten_node_host::node_state::RelativePath::parse(COMPUTE_LEDGER_FILENAME)?;
    let ledger = PersistedLedger {
        schema: String::from("molten.compute.ledger.v1"),
        reservations,
    };
    let bytes = serde_json::to_vec_pretty(&ledger)
        .map_err(|err| molten::failures::Failure::invalid_harness(err.to_string()))?;
    if u64::try_from(bytes.len()).unwrap_or(u64::MAX) > MAX_COMPUTE_LEDGER_BYTES {
        return Err(molten::failures::Failure::invalid_harness("serialized compute ledger exceeds maximum size bound"));
    }
    root.publish(&rel, &bytes)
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
    let (has_store_db, active_reservations) = if let Some(root) = args.state_root.as_deref() {
        let has_redb = root.join("compute-capacity.redb").is_file();
        let live = load_live_reservations_readonly(root, probed.offer.observed_at)?;
        (has_redb || !live.is_empty(), live)
    } else {
        (false, Vec::new())
    };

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
            "active_reservations": active_reservations,
            "inventory": inv_val,
        });
        let rendered = serde_json::to_string_pretty(&payload)
            .map_err(|err| molten::failures::Failure::invalid_harness(err.to_string()))?;
        println!("{rendered}");
    } else {
        print!("{}", render_compute_top(&probed, has_store_db, &active_reservations));
    }
    Ok(())
}

fn parse_pool_claims(raw_specs: &[String]) -> molten::failures::Result<Vec<Claim>> {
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
pub fn render_compute_top(
    probed: &ProbedHostCapacity,
    has_store_db: bool,
    active_reservations: &[PersistedReservation],
) -> String {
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
    let _ = writeln!(&mut out, "RESERVATIONS      | active={}", active_reservations.len());
    for res in active_reservations {
        let _ = writeln!(
            &mut out,
            "  - {:<24} view={:<20} consumer={:<16} valid_until={}",
            res.allocation_id, res.view_id, res.consumer_id, res.valid_until,
        );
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

        let top_text = render_compute_top(&probed, false, &[]);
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
    fn compute_reserve_persists_across_invocations_and_validates_views_and_bounds() {
        let state_dir = tempfile::tempdir().expect("state tempdir");
        let probed = probe_live_host_readonly(None, None).expect("live probe");
        let ram_pool = probed.offer.pools.iter().find(|p| p.id == "pool:host-ram").expect("host-ram pool");
        let over_half = (ram_pool.allocatable / 2).saturating_add(1024);

        // First durable reservation claiming >50% of host RAM succeeds and persists to state_root.
        run_reserve(&ComputeReserveArgs {
            view: String::from("view:host-cpu-ram"),
            pools: vec![format!("pool:host-ram={over_half}")],
            consumer: String::from("test-op"),
            operation_id: Some(String::from("op-cli-durable-1")),
            ttl_secs: 60,
            state_root: Some(state_dir.path().to_path_buf()),
            cgroup_root: None,
            host_id: None,
            json: true,
        })
        .expect("first durable host-ram reservation");

        // Strictly read-only top sees the active reservation from state_root.
        let loaded = load_live_reservations_readonly(state_dir.path(), probed.offer.observed_at).expect("load");
        assert_eq!(loaded.len(), 1);
        assert_eq!(loaded[0].allocation_id, "alloc-op-cli-durable-1");
        let rendered = render_compute_top(&probed, true, &loaded);
        assert!(rendered.contains("RESERVATIONS      | active=1"));
        assert!(rendered.contains("alloc-op-cli-durable-1"));

        // Second invocation attempting to reserve >50% again MUST fail closed (cross-invocation
        // accounting!).
        let oversub = run_reserve(&ComputeReserveArgs {
            view: String::from("view:host-cpu-ram"),
            pools: vec![format!("pool:host-ram={over_half}")],
            consumer: String::from("test-op-2"),
            operation_id: Some(String::from("op-cli-durable-2")),
            ttl_secs: 60,
            state_root: Some(state_dir.path().to_path_buf()),
            cgroup_root: None,
            host_id: None,
            json: false,
        });
        assert!(oversub.is_err(), "cross-invocation oversubscription must be denied");

        // B1: Duplicate pool claims rejected.
        assert!(parse_pool_claims(&[String::from("pool:host-ram=1024"), String::from("pool:host-ram=1024"),]).is_err());

        // B6: Pool not belonging to target view rejected fail-closed.
        let wrong_pool = run_reserve(&ComputeReserveArgs {
            view: String::from("view:host-cpu-ram"),
            pools: vec![String::from("pool:nonexistent-gpu=1")],
            consumer: String::from("test-op"),
            operation_id: Some(String::from("op-wrong-pool")),
            ttl_secs: 30,
            state_root: None,
            cgroup_root: None,
            host_id: None,
            json: false,
        });
        assert!(wrong_pool.is_err());

        // B6: Zero TTL, >86400 TTL, and control-character consumer rejected fail-closed.
        for bad_ttl in [0_u64, MAX_RESERVATION_TTL_SECS + 1] {
            let err = run_reserve(&ComputeReserveArgs {
                view: String::from("view:host-cpu-ram"),
                pools: vec![String::from("pool:host-ram=1048576")],
                consumer: String::from("test-op"),
                operation_id: None,
                ttl_secs: bad_ttl,
                state_root: None,
                cgroup_root: None,
                host_id: None,
                json: false,
            });
            assert!(err.is_err());
        }
        assert!(validate_cli_id("bad\nconsumer", "--consumer").is_err());
        assert!(parse_pool_claims(&[String::from("missing_equals")]).is_err());
    }
}
