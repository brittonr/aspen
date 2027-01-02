//! Operator commands for live hardware compute offers, durable reservations, lease-scoped
//! execution, immediate release, periodic offer serving, and strictly read-only compute capacity
//! inspection (`molten compute offers`, `molten compute reserve`, `molten compute exec`,
//! `molten compute release`, `molten compute serve`, `molten compute top`).

mod actions;
#[path = "ledger.rs"]
mod book;
#[path = "serve.rs"]
mod daemon;
#[path = "render.rs"]
mod format;
#[path = "args.rs"]
pub(crate) mod input;
#[cfg(test)]
mod tests;

pub use self::actions::launch::ComputeExecReceipt;
pub use self::actions::teardown::ComputeReleaseReceipt;
pub use self::book::PersistedReservation;
pub use self::book::load_live_reservations_readonly;
pub use self::daemon::ComputeServeSummary;
pub use self::format::ComputeStoreState;
pub use self::format::MAX_COMPUTE_TOP_RENDER_BYTES;
pub use self::format::render_compute_top;
pub use self::format::render_offers_json;
pub use self::format::render_offers_text;

/// Maximum allowed reservation lease TTL via operator CLI (24 hours).
pub(crate) const MAX_RESERVATION_TTL_SECS: u64 = 86_400;
/// Durable compute reservation ledger filename stored under `--state-root`.
pub(crate) const COMPUTE_LEDGER_FILENAME: &str = "compute-reservations.json";

pub(crate) fn run(command: input::ComputeCommand) -> molten::failures::Result<()> {
    match command {
        input::ComputeCommand::Offers(args) => run_offers(&args),
        input::ComputeCommand::Reserve(args) => self::actions::claim::run_reserve(&args),
        input::ComputeCommand::Exec(args) => self::actions::launch::run_exec(&args),
        input::ComputeCommand::Release(args) => self::actions::teardown::run_release(&args),
        input::ComputeCommand::Serve(args) => daemon::run_serve(&args),
        input::ComputeCommand::Top(args) => run_top(&args),
    }
}

/// Probe the live host strictly read-only and build a canonical offer + inventory bundle.
pub fn probe_live_host_readonly(
    host_id: Option<&str>,
    authority_id: Option<&str>,
) -> molten::failures::Result<molten::compute_capacity::ProbedHostResources> {
    let resolved_host = host_id
        .filter(|id| !id.is_empty())
        .map(String::from)
        .unwrap_or_else(molten_node_host::compute_agent::host_fs::read_hostname);
    let resolved_authority = authority_id
        .filter(|id| !id.is_empty())
        .map(String::from)
        .unwrap_or_else(|| format!("authority:{resolved_host}"));
    let mut probe = molten::compute_capacity::LiveHostHardwareProbe::new(
        molten::compute_capacity::ProbeConfig::new(resolved_authority),
        Some(resolved_host),
    );
    probe.probe_now().map_err(|err| molten::failures::Failure::invalid_harness(err.to_string()))
}

fn run_offers(args: &self::input::ComputeOffersArgs) -> molten::failures::Result<()> {
    let probed = probe_live_host_readonly(args.host_id.as_deref(), args.authority_id.as_deref())?;
    debug_assert!(!probed.offer.host_id.is_empty());
    debug_assert!(!probed.inventory_ref.is_empty());
    match args.format {
        self::input::ComputeOffersFormat::FleetGres => {
            let observed_at_ms = molten_node_host::compute_agent::host_fs::now_epoch_millis();
            let rendered = molten::compute_capacity::to_fleet_gres_offer_json(
                &probed.inventory,
                &probed.offer.views,
                molten_node_host::compute_agent::ReservationDeductions {
                    reserved_cpu_cores: 0,
                    reserved_memory_mib: 0,
                },
                molten::compute_capacity::FleetGresOfferEpoch {
                    revision: probed.offer.revision,
                    topology_generation: probed.offer.topology_generation,
                    observed_at_ms,
                },
            )?;
            println!("{rendered}");
        }
        self::input::ComputeOffersFormat::Default => {
            if args.json {
                println!("{}", render_offers_json(&probed)?);
            } else {
                print!("{}", render_offers_text(&probed));
            }
        }
    }
    Ok(())
}

fn run_top(args: &self::input::ComputeTopArgs) -> molten::failures::Result<()> {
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
        let store_state = if has_store_db {
            ComputeStoreState::Present
        } else {
            ComputeStoreState::Stateless
        };
        print!("{}", render_compute_top(&probed, store_state, &active_reservations));
    }
    debug_assert!(!probed.offer.host_id.is_empty());
    debug_assert!(has_store_db || active_reservations.is_empty());
    Ok(())
}
