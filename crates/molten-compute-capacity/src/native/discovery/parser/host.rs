pub(super) fn parse_meminfo(
    text: &str,
) -> molten_transport_fabric::fabric::BoundaryResult<(super::super::MemoryInventory, u64)> {
    let mut total_bytes = 0_u64;
    let mut available_bytes = 0_u64;
    let mut free_bytes = 0_u64;
    for line in text.lines() {
        let Some((key, rest)) = line.split_once(':') else {
            continue;
        };
        let value_kb = rest.split_whitespace().next().and_then(|tok| tok.parse::<u64>().ok()).unwrap_or(0);
        let bytes = value_kb.saturating_mul(1024);
        match key.trim() {
            "MemTotal" => total_bytes = bytes,
            "MemAvailable" => available_bytes = bytes,
            "MemFree" => free_bytes = bytes,
            _ => {}
        }
    }
    if total_bytes == 0 {
        return Err(molten_transport_fabric::fabric::BoundaryError::malformed(
            "host /proc/meminfo missing or reported zero MemTotal",
        ));
    }
    if available_bytes == 0 && free_bytes > 0 {
        available_bytes = free_bytes;
    }
    let effective_avail = available_bytes.min(total_bytes);
    let effective_free = free_bytes.min(total_bytes);
    debug_assert!(total_bytes > 0);
    debug_assert!(effective_avail <= total_bytes);
    Ok((
        super::super::MemoryInventory {
            total_bytes,
            available_bytes: effective_avail,
            free_bytes: effective_free,
            unified_gpu_total_bytes: 0,
            unified_gpu_used_bytes: 0,
            unified_gpu_headroom_bytes: 0,
        },
        total_bytes,
    ))
}

pub(super) fn update_unified_memory(
    memory: &mut super::super::MemoryInventory,
    accelerators: &[super::super::AcceleratorDevice],
    raw_mem_total: u64,
) {
    let mut total = 0_u64;
    let mut used = 0_u64;
    for dev in accelerators {
        if matches!(
            dev.kind,
            super::super::AcceleratorKind::AmdRocmVulkanGpu | super::super::AcceleratorKind::AppleG14dGpu
        ) {
            total = total.saturating_add(dev.vram_total_bytes.saturating_add(dev.gtt_total_bytes));
            used = used.saturating_add(dev.vram_used_bytes.saturating_add(dev.gtt_used_bytes));
        }
    }
    if total > 0 {
        let capped_total = if raw_mem_total > 0 {
            total.min(raw_mem_total.saturating_mul(2))
        } else {
            total
        };
        memory.unified_gpu_total_bytes = capped_total;
        memory.unified_gpu_used_bytes = used.min(capped_total);
        memory.unified_gpu_headroom_bytes = capped_total.saturating_sub(memory.unified_gpu_used_bytes);
        debug_assert!(memory.unified_gpu_used_bytes <= memory.unified_gpu_total_bytes);
        debug_assert_eq!(
            memory.unified_gpu_used_bytes.saturating_add(memory.unified_gpu_headroom_bytes),
            memory.unified_gpu_total_bytes
        );
    }
}

pub(super) fn collect_video_encoders(
    snapshot: &super::super::snapshot::HostSysfsSnapshot,
) -> Vec<super::super::HardwareEncoder> {
    let mut encoders = Vec::with_capacity(snapshot.video_devices.len());
    for dev in &snapshot.video_devices {
        let lower = dev.name.to_ascii_lowercase();
        if lower.contains("avd") || lower.contains("macproavd") || lower.contains("apple-avd") {
            encoders.push(super::super::HardwareEncoder {
                kind: super::super::HardwareEncoderKind::Avd,
                device_path: dev.device_path.clone(),
                label: dev.name.clone(),
            });
        }
    }
    encoders
}

fn build_net_interconnect(link: &super::super::snapshot::NetLinkSnapshot) -> super::super::InterconnectLink {
    let kind = classify_interconnect(&link.name);
    let operstate = link.operstate.clone().unwrap_or_else(|| String::from("unknown"));
    let is_up = operstate.eq_ignore_ascii_case("up");
    super::super::InterconnectLink {
        name: link.name.clone(),
        kind,
        mtu: link.mtu.unwrap_or(1500),
        operstate,
        is_up,
    }
}

fn build_infiniband_interconnect(
    ib: &super::super::snapshot::InfinibandDeviceSnapshot,
) -> super::super::InterconnectLink {
    let (operstate, is_up) = match ib.state.as_deref() {
        Some(raw) if raw.to_ascii_uppercase().contains("ACTIVE") => (String::from("up"), true),
        Some(raw) if raw.to_ascii_uppercase().contains("DOWN") => (String::from("down"), false),
        Some(raw) if !raw.trim().is_empty() => (raw.trim().to_ascii_lowercase(), false),
        Some(_) | None => (String::from("unknown"), false),
    };
    super::super::InterconnectLink {
        name: ib.name.clone(),
        kind: super::super::InterconnectKind::Rdma,
        mtu: ib.mtu.unwrap_or(0),
        operstate,
        is_up,
    }
}

pub(super) fn parse_interconnects(
    snapshot: &super::super::snapshot::HostSysfsSnapshot,
) -> Vec<super::super::InterconnectLink> {
    let mut links = Vec::with_capacity(snapshot.net_links.len().saturating_add(snapshot.infiniband_devices.len()));
    let mut seen = std::collections::BTreeSet::new();
    for link in &snapshot.net_links {
        if link.name == "lo" {
            continue;
        }
        seen.insert(link.name.clone());
        links.push(build_net_interconnect(link));
    }
    for ib in &snapshot.infiniband_devices {
        if seen.insert(ib.name.clone()) {
            links.push(build_infiniband_interconnect(ib));
        }
    }
    links.sort_by(|a, b| a.name.cmp(&b.name));
    links
}

fn classify_interconnect(name: &str) -> super::super::InterconnectKind {
    const ETHERNET_PREFIXES: [&str; 5] = ["enp", "end", "eno", "ens", "eth"];
    let lower = name.to_ascii_lowercase();
    if lower == "br-tbt" || lower.starts_with("tbt") || lower.contains("thunderbolt") {
        super::super::InterconnectKind::Thunderbolt
    } else if lower.starts_with("rdma") || lower.starts_with("ib") || lower.starts_with("roce") {
        super::super::InterconnectKind::Rdma
    } else if ETHERNET_PREFIXES.iter().any(|prefix| lower.starts_with(prefix)) {
        super::super::InterconnectKind::Ethernet
    } else {
        super::super::InterconnectKind::Other
    }
}

pub(super) fn parse_display_outputs(
    snapshot: &super::super::snapshot::HostSysfsSnapshot,
) -> Vec<super::super::DisplayOutput> {
    let mut outputs: Vec<super::super::DisplayOutput> = snapshot
        .drm_connectors
        .iter()
        .map(|(connector, status)| super::super::DisplayOutput {
            connector: connector.clone(),
            status: status.clone(),
            is_connected: status.eq_ignore_ascii_case("connected"),
        })
        .collect();
    outputs.sort_by(|a, b| a.connector.cmp(&b.connector));
    outputs
}
