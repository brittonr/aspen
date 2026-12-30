use std::collections::BTreeSet;

use molten_transport_fabric::fabric::FabricPortError;
use molten_transport_fabric::fabric::FabricPortResult;

use super::super::AcceleratorDevice;
use super::super::AcceleratorKind;
use super::super::DisplayOutput;
use super::super::HardwareEncoder;
use super::super::HardwareEncoderKind;
use super::super::InterconnectKind;
use super::super::InterconnectLink;
use super::super::MemoryInventory;
use super::super::snapshot::HostSysfsSnapshot;

pub(super) fn parse_meminfo(text: &str) -> FabricPortResult<(MemoryInventory, u64)> {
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
        return Err(FabricPortError::malformed("host /proc/meminfo missing or reported zero MemTotal"));
    }
    if available_bytes == 0 && free_bytes > 0 {
        available_bytes = free_bytes;
    }
    let effective_avail = available_bytes.min(total_bytes);
    let effective_free = free_bytes.min(total_bytes);
    Ok((
        MemoryInventory {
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
    memory: &mut MemoryInventory,
    accelerators: &[AcceleratorDevice],
    raw_mem_total: u64,
) {
    let mut total = 0_u64;
    let mut used = 0_u64;
    for dev in accelerators {
        if matches!(dev.kind, AcceleratorKind::AmdRocmVulkanGpu | AcceleratorKind::AppleG14dGpu) {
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
    }
}

pub(super) fn collect_video_encoders(snapshot: &HostSysfsSnapshot) -> Vec<HardwareEncoder> {
    let mut encoders = Vec::with_capacity(snapshot.video_devices.len());
    for dev in &snapshot.video_devices {
        let lower = dev.name.to_ascii_lowercase();
        if lower.contains("avd") || lower.contains("macproavd") || lower.contains("apple-avd") {
            encoders.push(HardwareEncoder {
                kind: HardwareEncoderKind::Avd,
                device_path: dev.device_path.clone(),
                label: dev.name.clone(),
            });
        }
    }
    encoders
}

pub(super) fn parse_interconnects(snapshot: &HostSysfsSnapshot) -> Vec<InterconnectLink> {
    let mut links = Vec::with_capacity(snapshot.net_links.len().saturating_add(snapshot.infiniband_devices.len()));
    let mut seen = BTreeSet::new();
    for link in &snapshot.net_links {
        if link.name == "lo" {
            continue;
        }
        let kind = classify_interconnect(&link.name);
        let operstate = link.operstate.clone().unwrap_or_else(|| String::from("unknown"));
        let is_up = operstate.eq_ignore_ascii_case("up");
        seen.insert(link.name.clone());
        links.push(InterconnectLink {
            name: link.name.clone(),
            kind,
            mtu: link.mtu.unwrap_or(1500),
            operstate,
            is_up,
        });
    }
    for ib in &snapshot.infiniband_devices {
        if seen.insert(ib.name.clone()) {
            let (operstate, is_up) = match ib.state.as_deref() {
                Some(raw) if raw.to_ascii_uppercase().contains("ACTIVE") => (String::from("up"), true),
                Some(raw) if raw.to_ascii_uppercase().contains("DOWN") => (String::from("down"), false),
                Some(raw) if !raw.trim().is_empty() => (raw.trim().to_ascii_lowercase(), false),
                _ => (String::from("unknown"), false),
            };
            links.push(InterconnectLink {
                name: ib.name.clone(),
                kind: InterconnectKind::Rdma,
                mtu: ib.mtu.unwrap_or(0),
                operstate,
                is_up,
            });
        }
    }
    links.sort_by(|a, b| a.name.cmp(&b.name));
    links
}

fn classify_interconnect(name: &str) -> InterconnectKind {
    let lower = name.to_ascii_lowercase();
    if lower == "br-tbt" || lower.starts_with("tbt") || lower.contains("thunderbolt") {
        InterconnectKind::Thunderbolt
    } else if lower.starts_with("rdma") || lower.starts_with("ib") || lower.starts_with("roce") {
        InterconnectKind::Rdma
    } else if lower.starts_with("enp")
        || lower.starts_with("end")
        || lower.starts_with("eno")
        || lower.starts_with("ens")
        || lower.starts_with("eth")
    {
        InterconnectKind::Ethernet
    } else {
        InterconnectKind::Other
    }
}

pub(super) fn parse_display_outputs(snapshot: &HostSysfsSnapshot) -> Vec<DisplayOutput> {
    let mut outputs: Vec<DisplayOutput> = snapshot
        .drm_connectors
        .iter()
        .map(|(connector, status)| DisplayOutput {
            connector: connector.clone(),
            status: status.clone(),
            is_connected: status.eq_ignore_ascii_case("connected"),
        })
        .collect();
    outputs.sort_by(|a, b| a.connector.cmp(&b.connector));
    outputs
}
