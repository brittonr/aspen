//! Operator commands for live hardware compute offers, durable reservations, periodic offer
//! serving, and strictly read-only compute capacity inspection (`molten compute offers`,
//! `molten compute reserve`, `molten compute serve`, `molten compute top`).

mod args;
mod ledger;
mod render;
mod reserve;
mod serve;
#[cfg(test)]
mod tests;

use molten::compute_capacity::LiveHostComputeProbe;
use molten::compute_capacity::ProbeConfig;
use molten::compute_capacity::ProbedHostCapacity;
use molten::compute_capacity::to_fleet_gres_offer_json;

pub(crate) use self::args::ComputeCommand;
use self::args::ComputeOffersArgs;
use self::args::ComputeOffersFormat;
use self::args::ComputeTopArgs;
use self::args::validate_cli_id;
pub use self::ledger::PersistedReservation;
pub use self::ledger::load_live_reservations_readonly;
use self::ledger::persisted_to_allocation;
pub use self::render::MAX_COMPUTE_TOP_RENDER_BYTES;
pub use self::render::render_compute_top;
pub use self::render::render_offers_json;
pub use self::render::render_offers_text;
use self::reserve::run_reserve;
pub use self::serve::ComputeServeSummary;

/// Maximum allowed reservation lease TTL via operator CLI (24 hours).
pub const MAX_RESERVATION_TTL_SECS: u64 = 86_400;
/// Durable compute reservation ledger filename stored under `--state-root`.
pub const COMPUTE_LEDGER_FILENAME: &str = "compute-reservations.json";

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
