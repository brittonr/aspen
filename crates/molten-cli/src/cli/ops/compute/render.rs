use std::fmt::Write as _;

use molten::compute_capacity::PoolKind;
use molten::compute_capacity::ProbedHostCapacity;

use super::ledger::PersistedReservation;

/// Maximum rendered size of a `molten compute top` report (64 KiB).
pub const MAX_COMPUTE_TOP_RENDER_BYTES: usize = 65_536;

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
