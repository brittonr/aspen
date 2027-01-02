/// Maximum rendered size of a `molten compute top` report (64 KiB).
pub const MAX_COMPUTE_TOP_RENDER_BYTES: usize = 65_536;

/// Render `molten compute offers --json` output deterministically.
pub fn render_offers_json(probed: &molten::compute_capacity::ProbedHostResources) -> molten::failures::Result<String> {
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
    debug_assert_eq!(pools.len(), probed.offer.pools.len());
    debug_assert_eq!(views.len(), probed.offer.views.len());
    serde_json::to_string_pretty(&root).map_err(|err| molten::failures::Failure::invalid_harness(err.to_string()))
}

/// Render human-readable `molten compute offers` output.
#[must_use]
pub fn render_offers_text(probed: &molten::compute_capacity::ProbedHostResources) -> String {
    let inv = &probed.inventory;
    let mut out = String::with_capacity(1_024);
    out.push_str(&format!(
        "COMPUTE OFFER | host={} | schema={} | backend={} | topology={} | ref={}\n",
        probed.offer.host_id,
        probed.offer.schema,
        probed.offer.compatibility.backend.as_deref().unwrap_or("unknown"),
        probed.offer.compatibility.topology.as_deref().unwrap_or("unknown"),
        probed.inventory_ref,
    ));
    out.push_str(&format!(
        "CPU           | arch={} | logical={} | physical={} | amx={} | model={}\n",
        inv.cpu.architecture,
        inv.cpu.logical_cores,
        inv.cpu.physical_cores,
        if inv.cpu.has_amx { "yes" } else { "no" },
        inv.cpu.model_name,
    ));
    out.push_str(&format!(
        "MEMORY        | total={}MiB | available={}MiB | unified_gpu_headroom={}MiB\n",
        bytes_to_mib(inv.memory.total_bytes),
        bytes_to_mib(inv.memory.available_bytes),
        bytes_to_mib(inv.memory.unified_gpu_headroom_bytes),
    ));
    for pool in &probed.offer.pools {
        out.push_str(&format!(
            "  POOL {:<28} kind={:<18} total={} free={}\n",
            pool.id,
            pool_kind_label(pool.kind),
            pool.total,
            pool.observed_free.unwrap_or(0),
        ));
    }
    for view in &probed.offer.views {
        out.push_str(&format!(
            "  VIEW {:<28} device={:<20} pools=[{}]\n",
            view.id,
            view.device_id,
            view.backing_pools.join(","),
        ));
    }
    debug_assert!(!out.is_empty());
    debug_assert!(out.contains(&probed.offer.host_id));
    out
}

/// Presence of the local compute reservation store backing a top snapshot.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum ComputeStoreState {
    Present,
    Stateless,
}

fn append_top_hardware_details(out: &mut String, probed: &molten::compute_capacity::ProbedHostResources) {
    let inv = &probed.inventory;
    out.push_str(&format!("ACCELERATORS      | count={}\n", inv.accelerators.len()));
    for dev in &inv.accelerators {
        out.push_str(&format!(
            "  - {:<18} kind={:<22} path={:<22} exclusive={} hotplug={} model={}\n",
            dev.id,
            dev.kind.as_str(),
            dev.device_path,
            if dev.is_exclusive { "yes" } else { "no" },
            if dev.is_hotplug { "yes" } else { "no" },
            dev.model,
        ));
    }
    out.push_str(&format!("INTERCONNECTS     | count={}\n", inv.interconnects.len()));
    for link in &inv.interconnects {
        out.push_str(&format!(
            "  - {:<16} kind={:<12} mtu={:<6} state={}\n",
            link.name,
            link.kind.as_str(),
            link.mtu,
            link.operstate,
        ));
    }
    if !inv.hardware_encoders.is_empty() {
        let labels: Vec<String> =
            inv.hardware_encoders.iter().map(|e| format!("{}({})", e.kind.as_str(), e.device_path)).collect();
        out.push_str(&format!("ENCODERS          | {}\n", labels.join(", ")));
    }
    debug_assert!(!out.is_empty());
    debug_assert!(out.contains("ACCELERATORS"));
}

/// Render a crisp, bounded, strictly read-only `molten compute top` dashboard.
#[must_use]
pub fn render_compute_top(
    probed: &molten::compute_capacity::ProbedHostResources,
    store_state: ComputeStoreState,
    active_reservations: &[super::book::PersistedReservation],
) -> String {
    let inv = &probed.inventory;
    let mut out = String::with_capacity(1_024);
    out.push_str(&format!(
        "ASPEN COMPUTE TOP | host={} | arch={} | backend={} | topology={} | store={}\n",
        inv.host_id,
        inv.cpu.architecture,
        probed.offer.compatibility.backend.as_deref().unwrap_or("unknown"),
        probed.offer.compatibility.topology.as_deref().unwrap_or("unknown"),
        match store_state {
            ComputeStoreState::Present => "present",
            ComputeStoreState::Stateless => "stateless",
        },
    ));
    out.push_str(&format!(
        "CPU               | {} ({} logical / {} physical, banks={}, amx={})\n",
        inv.cpu.model_name,
        inv.cpu.logical_cores,
        inv.cpu.physical_cores,
        inv.cpu.banks.len(),
        if inv.cpu.has_amx { "yes" } else { "no" },
    ));
    out.push_str(&format!(
        "MEMORY            | host={}MiB avail={}MiB | unified_gpu={}MiB headroom={}MiB\n",
        bytes_to_mib(inv.memory.total_bytes),
        bytes_to_mib(inv.memory.available_bytes),
        bytes_to_mib(inv.memory.unified_gpu_total_bytes),
        bytes_to_mib(inv.memory.unified_gpu_headroom_bytes),
    ));
    append_top_hardware_details(&mut out, probed);
    out.push_str(&format!("RESERVATIONS      | active={}\n", active_reservations.len()));
    for res in active_reservations {
        out.push_str(&format!(
            "  - {:<24} view={:<20} consumer={:<16} valid_until={}\n",
            res.allocation_id, res.view_id, res.consumer_id, res.valid_until,
        ));
    }
    if out.len() > MAX_COMPUTE_TOP_RENDER_BYTES {
        let mut end = MAX_COMPUTE_TOP_RENDER_BYTES;
        while end > 0 && !out.is_char_boundary(end) {
            end = end.saturating_sub(1);
        }
        out.truncate(end);
    }
    debug_assert!(out.len() <= MAX_COMPUTE_TOP_RENDER_BYTES);
    debug_assert!(!out.is_empty());
    out
}

const fn bytes_to_mib(bytes: u64) -> u64 {
    bytes >> 20
}

const fn pool_kind_label(kind: molten::compute_capacity::PoolKind) -> &'static str {
    match kind {
        molten::compute_capacity::PoolKind::DedicatedMemoryBytes => "dedicated_memory",
        molten::compute_capacity::PoolKind::UnifiedMemoryBytes => "unified_memory",
        molten::compute_capacity::PoolKind::Chips => "chips",
    }
}
