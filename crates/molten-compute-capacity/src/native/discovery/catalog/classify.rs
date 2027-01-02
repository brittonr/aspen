//! Device/link classification and public token sanitization helpers for fleet GRES offers.

pub(super) fn device_kind(dev: &crate::live_probe::AcceleratorDevice) -> (super::FleetAcceleratorKind, bool, u64, u64) {
    match dev.kind {
        crate::live_probe::AcceleratorKind::AmdRocmVulkanGpu => {
            if dev.gtt_total_bytes > 0 {
                let total = dev.vram_total_bytes.saturating_add(dev.gtt_total_bytes);
                let used = dev.vram_used_bytes.saturating_add(dev.gtt_used_bytes).min(total);
                (super::FleetAcceleratorKind::AmdRocmGpu, true, total, used)
            } else {
                let used = dev.vram_used_bytes.min(dev.vram_total_bytes);
                (super::FleetAcceleratorKind::AmdRocmGpu, false, dev.vram_total_bytes, used)
            }
        }
        crate::live_probe::AcceleratorKind::TenstorrentBlackhole => {
            let used = dev.vram_used_bytes.min(dev.vram_total_bytes);
            (super::FleetAcceleratorKind::TenstorrentBlackhole, false, dev.vram_total_bytes, used)
        }
        crate::live_probe::AcceleratorKind::AmdXdna2Npu => {
            let used = dev.vram_used_bytes.min(dev.vram_total_bytes);
            (super::FleetAcceleratorKind::AmdXdnaNpu, false, dev.vram_total_bytes, used)
        }
        crate::live_probe::AcceleratorKind::NvidiaEgpu => {
            let is_gb10 = dev.model.to_ascii_lowercase().contains("gb10");
            let kind = if is_gb10 {
                super::FleetAcceleratorKind::NvidiaGb10
            } else {
                super::FleetAcceleratorKind::NvidiaCudaGpu
            };
            let is_unified = is_gb10 || dev.gtt_total_bytes > 0;
            let total = dev.vram_total_bytes.saturating_add(dev.gtt_total_bytes);
            let used = dev.vram_used_bytes.saturating_add(dev.gtt_used_bytes).min(total);
            (kind, is_unified, total, used)
        }
        crate::live_probe::AcceleratorKind::AppleG14dGpu => {
            let total = dev.vram_total_bytes.saturating_add(dev.gtt_total_bytes);
            let used = dev.vram_used_bytes.saturating_add(dev.gtt_used_bytes).min(total);
            (super::FleetAcceleratorKind::AppleG14dGpu, true, total, used)
        }
    }
}

pub(super) fn peer_link_transport(
    kind: crate::live_probe::InterconnectKind,
    name: &str,
) -> Option<(super::FleetInterconnectKind, u32, u32)> {
    match kind {
        crate::live_probe::InterconnectKind::Thunderbolt => {
            Some((super::FleetInterconnectKind::Thunderbolt, 65_520, 40))
        }
        crate::live_probe::InterconnectKind::Rdma => {
            let lower = name.to_ascii_lowercase();
            let transport = if lower.starts_with("roce") {
                super::FleetInterconnectKind::RoceV2
            } else if lower.starts_with("ib") {
                super::FleetInterconnectKind::InfiniBand
            } else {
                super::FleetInterconnectKind::Rdma
            };
            Some((transport, 4_096, 100))
        }
        crate::live_probe::InterconnectKind::Ethernet => Some((super::FleetInterconnectKind::Ethernet, 1_500, 10)),
        crate::live_probe::InterconnectKind::Other => None,
    }
}

pub(super) struct FallbackToken<'a> {
    pub(super) raw: &'a str,
    pub(super) fallback: &'a str,
}

pub(super) fn sanitize_public_token(input: FallbackToken<'_>) -> String {
    let mut cleaned = String::new();
    let mut is_prev_dot = false;
    for ch in input.raw.trim().chars() {
        if cleaned.len() >= super::MAX_FLEET_TOKEN_BYTES {
            break;
        }
        let mapped = if ch.is_ascii_alphanumeric() || matches!(ch, '-' | '_' | '.' | ':' | '@' | '+') {
            ch
        } else if ch.is_control() {
            continue;
        } else {
            '-'
        };
        if mapped == '.' && is_prev_dot {
            continue;
        }
        is_prev_dot = mapped == '.';
        cleaned.push(mapped);
    }
    debug_assert!(cleaned.len() <= super::MAX_FLEET_TOKEN_BYTES);
    debug_assert!(!input.fallback.is_empty());
    if cleaned.is_empty() {
        String::from(input.fallback)
    } else {
        cleaned
    }
}

pub(super) fn sanitize_label(raw: &str) -> Option<String> {
    let mut cleaned = String::new();
    for ch in raw.trim().chars() {
        if ch.is_control() {
            continue;
        }
        if cleaned.len().saturating_add(ch.len_utf8()) > super::MAX_FLEET_TOKEN_BYTES {
            break;
        }
        cleaned.push(ch);
    }
    if cleaned.is_empty() { None } else { Some(cleaned) }
}
