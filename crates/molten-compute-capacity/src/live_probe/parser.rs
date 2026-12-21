//! Pure deterministic parser converting [`super::snapshot::HostSysfsSnapshot`] into a canonical
//! `molten.compute.offer.v1` and extended [`super::HostAcceleratorInventory`].

use std::collections::BTreeMap;
use std::collections::BTreeSet;

use molten_core::compute_capacity::Compatibility;
use molten_core::compute_capacity::Granularity;
use molten_core::compute_capacity::Health;
use molten_core::compute_capacity::OFFER_SCHEMA;
use molten_core::compute_capacity::Offer;
use molten_core::compute_capacity::Pool;
use molten_core::compute_capacity::PoolKind;
use molten_core::compute_capacity::View;
use molten_transport_fabric::fabric::FabricPortError;
use molten_transport_fabric::fabric::FabricPortResult;

use super::AcceleratorDevice;
use super::AcceleratorKind;
use super::CpuCoreBank;
use super::CpuCoreKind;
use super::CpuTopology;
use super::DisplayOutput;
use super::HardwareEncoder;
use super::HardwareEncoderKind;
use super::HostAcceleratorInventory;
use super::INVENTORY_SCHEMA;
use super::InterconnectKind;
use super::InterconnectLink;
use super::MemoryInventory;
use super::ProbeConfig;
use super::ProbedHostCapacity;
use super::snapshot::CpuSysfsEntry;
use super::snapshot::HostSysfsSnapshot;

const BLACKHOLE_P150A_VRAM_BYTES: u64 = 32 * 1024 * 1024 * 1024;

/// Deterministically parse a [`HostSysfsSnapshot`] into a validated canonical
/// `molten.compute.offer.v1` and [`HostAcceleratorInventory`].
///
/// Pure function: performs zero filesystem, network, or ambient clock operations.
pub fn probe_from_snapshot(
    snapshot: &HostSysfsSnapshot,
    config: &ProbeConfig,
    revision: u64,
    observed_at: u64,
) -> FabricPortResult<ProbedHostCapacity> {
    if revision == 0 || config.offer_ttl_ticks == 0 || config.topology_generation == 0 {
        return Err(FabricPortError::malformed(
            "probe requires positive revision, topology_generation, and offer_ttl_ticks",
        ));
    }
    let host_id = sanitize_token(&snapshot.host_id, "unknown-host");
    let cpu = parse_cpu_topology(snapshot);
    let (mut memory, raw_mem_total) = parse_meminfo(&snapshot.meminfo)?;
    let (accelerators, mut hardware_encoders) = parse_accelerators(snapshot, raw_mem_total);
    update_unified_memory(&mut memory, &accelerators, raw_mem_total);
    append_video_encoders(snapshot, &mut hardware_encoders);
    let interconnects = parse_interconnects(snapshot);
    let display_outputs = parse_display_outputs(snapshot);

    let inventory = HostAcceleratorInventory {
        schema: String::from(INVENTORY_SCHEMA),
        host_id: host_id.clone(),
        observed_at,
        cpu,
        memory,
        accelerators,
        interconnects,
        display_outputs,
        hardware_encoders,
    };

    let inventory_record = inventory.to_preserves().map_err(FabricPortError::from)?;
    let inventory_ref = inventory_record.reference;
    let offer = build_canonical_offer(&inventory, &inventory_ref, config, revision, observed_at)?;

    Ok(ProbedHostCapacity {
        offer,
        inventory,
        inventory_ref,
    })
}

fn parse_cpu_topology(snapshot: &HostSysfsSnapshot) -> CpuTopology {
    let architecture = sanitize_token(&snapshot.architecture, "unknown-linux");
    let (cpuinfo_procs, cpuinfo_model, cpuinfo_flags, cpuinfo_parts, is_apple_impl) = parse_cpuinfo(&snapshot.cpuinfo);
    let logical_cores = u32::try_from(snapshot.cpu_entries.len()).unwrap_or(u32::MAX).max(cpuinfo_procs).max(1);
    let physical_cores = count_physical_cores(&snapshot.cpu_entries, logical_cores);
    let dt_compat = snapshot.device_tree_compatible.as_deref().unwrap_or("");
    let is_apple_silicon = is_apple_impl || dt_compat.to_ascii_lowercase().contains("apple,");
    let model_name = resolve_cpu_model(&cpuinfo_model, dt_compat, &architecture);
    let has_amx = detect_amx(&architecture, &cpuinfo_flags, is_apple_silicon);
    let banks = build_cpu_banks(&snapshot.cpu_entries, &cpuinfo_parts, logical_cores);

    CpuTopology {
        architecture,
        logical_cores,
        physical_cores,
        model_name,
        banks,
        has_amx,
    }
}

fn parse_cpuinfo(text: &str) -> (u32, String, BTreeSet<String>, BTreeMap<u32, String>, bool) {
    let mut processors = 0_u32;
    let mut current_proc: Option<u32> = None;
    let mut model = String::new();
    let mut flags = BTreeSet::new();
    let mut parts = BTreeMap::new();
    let mut is_apple_impl = false;

    for line in text.lines() {
        let Some((raw_key, raw_val)) = line.split_once(':') else {
            continue;
        };
        let key = raw_key.trim();
        let val = raw_val.trim();
        match key {
            "processor" => {
                processors = processors.saturating_add(1);
                current_proc = val.parse::<u32>().ok();
            }
            "model name" | "Model" | "Hardware" if model.is_empty() && !val.is_empty() => {
                model = val.to_string();
            }
            "flags" | "Features" => {
                for tok in val.split_whitespace() {
                    flags.insert(tok.to_ascii_lowercase());
                }
            }
            "CPU implementer" if val.eq_ignore_ascii_case("0x61") => {
                is_apple_impl = true;
            }
            "CPU part" => {
                if let Some(pid) = current_proc {
                    parts.insert(pid, val.to_ascii_lowercase());
                }
            }
            _ => {}
        }
    }
    (processors, model, flags, parts, is_apple_impl)
}

fn count_physical_cores(entries: &[CpuSysfsEntry], logical_cores: u32) -> u32 {
    let mut distinct_cores = BTreeSet::new();
    for entry in entries {
        if let Some(list) = entry.core_cpus_list.as_deref()
            && !list.is_empty()
        {
            distinct_cores.insert(list);
        }
    }
    if distinct_cores.is_empty() {
        logical_cores
    } else {
        u32::try_from(distinct_cores.len()).unwrap_or(logical_cores)
    }
}

fn resolve_cpu_model(cpuinfo_model: &str, dt_compat: &str, arch: &str) -> String {
    if !cpuinfo_model.is_empty() {
        return cpuinfo_model.to_string();
    }
    let dt_lower = dt_compat.to_ascii_lowercase();
    if dt_lower.contains("t6022") || dt_lower.contains("m2-ultra") {
        return String::from("Apple M2 Ultra");
    }
    if dt_lower.contains("apple,") {
        return String::from("Apple Silicon");
    }
    format!("Generic {arch} CPU")
}

fn detect_amx(arch: &str, flags: &BTreeSet<String>, is_apple_silicon: bool) -> bool {
    if flags.contains("amx_tile") || flags.contains("amx_bf16") || flags.contains("amx_int8") || flags.contains("amx") {
        return true;
    }
    arch.starts_with("aarch64") && is_apple_silicon
}

fn build_cpu_banks(
    entries: &[CpuSysfsEntry],
    cpuinfo_parts: &BTreeMap<u32, String>,
    logical_cores: u32,
) -> Vec<CpuCoreBank> {
    if entries.is_empty() {
        return vec![CpuCoreBank {
            kind: CpuCoreKind::Homogeneous,
            cluster_id: Some(0),
            cpu_ids: (0..logical_cores).collect(),
            max_freq_khz: None,
            capacity: None,
        }];
    }

    let max_cap = entries.iter().filter_map(|e| e.cpu_capacity).max();
    let min_cap = entries.iter().filter_map(|e| e.cpu_capacity).min();
    let has_asymmetric_cap = matches!((min_cap, max_cap), (Some(lo), Some(hi)) if lo < hi);

    let max_freq = entries.iter().filter_map(|e| e.max_freq_khz).max();
    let min_freq = entries.iter().filter_map(|e| e.max_freq_khz).min();
    let has_asymmetric_freq = matches!((min_freq, max_freq), (Some(lo), Some(hi)) if lo < hi);

    let mut banks: Vec<CpuCoreBank> = Vec::new();
    for entry in entries {
        let kind = classify_core_kind(entry, cpuinfo_parts, has_asymmetric_cap, max_cap, has_asymmetric_freq, max_freq);
        let should_merge = banks.last().is_some_and(|prev| {
            prev.kind == kind
                && prev.cluster_id == entry.cluster_id
                && prev.cpu_ids.last().is_some_and(|&last_id| last_id.saturating_add(1) == entry.cpu_id)
        });
        if should_merge {
            if let Some(prev) = banks.last_mut() {
                prev.cpu_ids.push(entry.cpu_id);
            }
        } else {
            banks.push(CpuCoreBank {
                kind,
                cluster_id: entry.cluster_id,
                cpu_ids: vec![entry.cpu_id],
                max_freq_khz: entry.max_freq_khz,
                capacity: entry.cpu_capacity,
            });
        }
    }
    banks
}

fn classify_core_kind(
    entry: &CpuSysfsEntry,
    cpuinfo_parts: &BTreeMap<u32, String>,
    has_asymmetric_cap: bool,
    max_cap: Option<u32>,
    has_asymmetric_freq: bool,
    max_freq: Option<u64>,
) -> CpuCoreKind {
    if has_asymmetric_cap && let (Some(cap), Some(hi)) = (entry.cpu_capacity, max_cap) {
        return if cap < hi {
            CpuCoreKind::Efficiency
        } else {
            CpuCoreKind::Performance
        };
    }
    if has_asymmetric_freq && let (Some(freq), Some(hi)) = (entry.max_freq_khz, max_freq) {
        return if freq < hi {
            CpuCoreKind::Efficiency
        } else {
            CpuCoreKind::Performance
        };
    }
    if let Some(part) = cpuinfo_parts.get(&entry.cpu_id) {
        if matches!(part.as_str(), "0x022" | "0x024" | "0x028" | "0x032" | "0x038" | "0x048") {
            return CpuCoreKind::Efficiency;
        }
        if matches!(part.as_str(), "0x023" | "0x025" | "0x029" | "0x033" | "0x039" | "0x049") {
            return CpuCoreKind::Performance;
        }
    }
    CpuCoreKind::Homogeneous
}

fn parse_meminfo(text: &str) -> FabricPortResult<(MemoryInventory, u64)> {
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

fn parse_accelerators(
    snapshot: &HostSysfsSnapshot,
    raw_mem_total: u64,
) -> (Vec<AcceleratorDevice>, Vec<HardwareEncoder>) {
    let mut devices = Vec::new();
    let mut encoders = Vec::new();

    for (idx, card) in snapshot.drm_cards.iter().enumerate() {
        let vendor_l = card.vendor_hex.as_deref().unwrap_or("").to_ascii_lowercase();
        let dev_l = card.device_hex.as_deref().unwrap_or("").to_ascii_lowercase();
        let drv_l = card.driver_name.as_deref().unwrap_or("").to_ascii_lowercase();
        let compat_l = card.compatible.as_deref().unwrap_or("").to_ascii_lowercase();
        let dt_l = snapshot.device_tree_compatible.as_deref().unwrap_or("").to_ascii_lowercase();

        if vendor_l == "0x1002" || drv_l == "amdgpu" {
            let is_strix_halo = dev_l == "0x1586" || card.kfd_gfx_target.as_deref() == Some("gfx1151");
            let arch_target = if is_strix_halo {
                Some(String::from("gfx1151"))
            } else {
                card.kfd_gfx_target.clone()
            };
            let model = if is_strix_halo {
                String::from("AMD Radeon 8060S (gfx1151)")
            } else if !dev_l.is_empty() {
                format!("AMD ROCm/Vulkan GPU ({dev_l})")
            } else {
                String::from("AMD ROCm/Vulkan GPU")
            };
            let device_path = format!("/dev/dri/{}", card.card_name);
            devices.push(AcceleratorDevice {
                id: format!("amd-gpu-{idx}"),
                kind: AcceleratorKind::AmdRocmVulkanGpu,
                vendor: String::from("AMD"),
                model,
                arch_target,
                device_path: device_path.clone(),
                render_node: card.render_node.clone(),
                vram_total_bytes: card.vram_total_bytes.unwrap_or(0),
                vram_used_bytes: card.vram_used_bytes.unwrap_or(0),
                gtt_total_bytes: card.gtt_total_bytes.unwrap_or(0),
                gtt_used_bytes: card.gtt_used_bytes.unwrap_or(0),
                is_exclusive: false,
                is_hotplug: false,
                has_kfd: snapshot.has_kfd,
            });
            encoders.push(HardwareEncoder {
                kind: HardwareEncoderKind::Vcn,
                device_path: card.render_node.clone().unwrap_or(device_path),
                label: String::from("AMD VCN"),
            });
        } else if drv_l.contains("asahi") || compat_l.contains("apple,agx") || compat_l.contains("g14") {
            let unified_budget = raw_mem_total.saturating_mul(3) / 4;
            let model = if compat_l.contains("t6022") || dt_l.contains("t6022") || compat_l.contains("g14d") {
                String::from("Apple G14D GPU (M2 Ultra)")
            } else {
                String::from("Apple Silicon AGX GPU")
            };
            devices.push(AcceleratorDevice {
                id: format!("apple-gpu-{idx}"),
                kind: AcceleratorKind::AppleG14dGpu,
                vendor: String::from("Apple"),
                model,
                arch_target: Some(String::from("apple-g14d")),
                device_path: format!("/dev/dri/{}", card.card_name),
                render_node: card.render_node.clone(),
                vram_total_bytes: card.vram_total_bytes.unwrap_or(0),
                vram_used_bytes: card.vram_used_bytes.unwrap_or(0),
                gtt_total_bytes: card.gtt_total_bytes.unwrap_or(unified_budget),
                gtt_used_bytes: card.gtt_used_bytes.unwrap_or(0),
                is_exclusive: false,
                is_hotplug: false,
                has_kfd: false,
            });
        }
    }

    for chip in &snapshot.tenstorrent_chips {
        let dev_l = chip.device_hex.as_deref().unwrap_or("").to_ascii_lowercase();
        let card_l = chip.card_type.as_deref().unwrap_or("").to_ascii_lowercase();
        let is_blackhole = dev_l == "0xb140" || card_l.contains("p150") || card_l.contains("blackhole");
        let (model, arch_target, vram) = if is_blackhole {
            (
                String::from("Tenstorrent Blackhole P150a"),
                Some(String::from("blackhole-p150a")),
                BLACKHOLE_P150A_VRAM_BYTES,
            )
        } else {
            (String::from("Tenstorrent Accelerator"), Some(String::from("tenstorrent")), 0)
        };
        devices.push(AcceleratorDevice {
            id: format!("tenstorrent-{}", chip.index),
            kind: AcceleratorKind::TenstorrentBlackhole,
            vendor: String::from("Tenstorrent"),
            model,
            arch_target,
            device_path: chip.device_path.clone(),
            render_node: None,
            vram_total_bytes: vram,
            vram_used_bytes: 0,
            gtt_total_bytes: 0,
            gtt_used_bytes: 0,
            is_exclusive: true,
            is_hotplug: false,
            has_kfd: false,
        });
    }

    for (idx, accel) in snapshot.accel_devices.iter().enumerate() {
        let is_xdna = accel.driver_name.as_deref().is_some_and(|drv| drv.eq_ignore_ascii_case("amdxdna"));
        if !is_xdna {
            continue;
        }
        devices.push(AcceleratorDevice {
            id: format!("amd-xdna-{idx}"),
            kind: AcceleratorKind::AmdXdna2Npu,
            vendor: String::from("AMD"),
            model: String::from("AMD XDNA 2 NPU"),
            arch_target: Some(String::from("xdna2")),
            device_path: accel.device_path.clone(),
            render_node: None,
            vram_total_bytes: 0,
            vram_used_bytes: 0,
            gtt_total_bytes: 0,
            gtt_used_bytes: 0,
            is_exclusive: true,
            is_hotplug: false,
            has_kfd: false,
        });
    }

    for gpu in &snapshot.nvidia_gpus {
        let model = parse_nvidia_model(gpu.information_text.as_deref()).unwrap_or_else(|| String::from("NVIDIA GPU"));
        let vram = gpu.vram_total_bytes.unwrap_or_else(|| infer_nvidia_vram_bytes(&model));
        devices.push(AcceleratorDevice {
            id: format!("nvidia-{}", gpu.index),
            kind: AcceleratorKind::NvidiaEgpu,
            vendor: String::from("NVIDIA"),
            model: model.clone(),
            arch_target: Some(String::from("cuda")),
            device_path: gpu.device_path.clone(),
            render_node: None,
            vram_total_bytes: vram,
            vram_used_bytes: 0,
            gtt_total_bytes: 0,
            gtt_used_bytes: 0,
            is_exclusive: false,
            is_hotplug: true,
            has_kfd: false,
        });
        encoders.push(HardwareEncoder {
            kind: HardwareEncoderKind::Nvenc,
            device_path: gpu.device_path.clone(),
            label: format!("NVENC ({model})"),
        });
    }

    (devices, encoders)
}

fn parse_nvidia_model(info: Option<&str>) -> Option<String> {
    let text = info?;
    for line in text.lines() {
        if let Some((key, val)) = line.split_once(':')
            && key.trim().eq_ignore_ascii_case("Model")
        {
            let trimmed = val.trim();
            if !trimmed.is_empty() {
                return Some(trimmed.to_string());
            }
        }
    }
    None
}

fn infer_nvidia_vram_bytes(model: &str) -> u64 {
    let lower = model.to_ascii_lowercase();
    if lower.contains("5090") {
        32 * 1024 * 1024 * 1024
    } else if lower.contains("5080") || lower.contains("4080") {
        16 * 1024 * 1024 * 1024
    } else if lower.contains("4090") {
        24 * 1024 * 1024 * 1024
    } else {
        0
    }
}

fn update_unified_memory(memory: &mut MemoryInventory, accelerators: &[AcceleratorDevice], raw_mem_total: u64) {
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

fn append_video_encoders(snapshot: &HostSysfsSnapshot, encoders: &mut Vec<HardwareEncoder>) {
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
}

fn parse_interconnects(snapshot: &HostSysfsSnapshot) -> Vec<InterconnectLink> {
    let mut links = Vec::new();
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

fn parse_display_outputs(snapshot: &HostSysfsSnapshot) -> Vec<DisplayOutput> {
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

fn build_canonical_offer(
    inv: &HostAcceleratorInventory,
    inventory_ref: &str,
    config: &ProbeConfig,
    revision: u64,
    observed_at: u64,
) -> FabricPortResult<Offer> {
    let authority_id = sanitize_token(&config.authority_id, "authority:local");
    let mut pools = Vec::new();
    let mut views = Vec::new();

    let has_unified = inv
        .accelerators
        .iter()
        .any(|a| matches!(a.kind, AcceleratorKind::AmdRocmVulkanGpu | AcceleratorKind::AppleG14dGpu));
    let ram_kind = if has_unified {
        PoolKind::UnifiedMemoryBytes
    } else {
        PoolKind::DedicatedMemoryBytes
    };
    let ram_total = inv.memory.total_bytes.max(1);
    let ram_free = inv.memory.available_bytes.min(ram_total);
    let ram_used = ram_total.saturating_sub(ram_free);
    pools.push(Pool {
        id: String::from("pool:host-ram"),
        kind: ram_kind,
        authority_id: authority_id.clone(),
        total: ram_total,
        allocatable: ram_total,
        observed_used: Some(ram_used),
        observed_free: Some(ram_free),
        is_observation_debited: false,
    });
    views.push(View {
        id: String::from("view:host-cpu-ram"),
        device_id: sanitize_token(&format!("host:{}", inv.host_id), "host:unknown"),
        partition_id: None,
        granularity: Granularity::Partition,
        backing_pools: vec![String::from("pool:host-ram")],
        is_grouping_enforced: true,
    });

    let mut tt_pool_ids = Vec::new();
    for dev in &inv.accelerators {
        match dev.kind {
            AcceleratorKind::TenstorrentBlackhole => {
                let pool_id = format!("pool:{}", dev.id);
                pools.push(Pool {
                    id: pool_id.clone(),
                    kind: PoolKind::Chips,
                    authority_id: authority_id.clone(),
                    total: 1,
                    allocatable: 1,
                    observed_used: Some(0),
                    observed_free: Some(1),
                    is_observation_debited: false,
                });
                views.push(View {
                    id: format!("view:{}", dev.id),
                    device_id: dev.id.clone(),
                    partition_id: None,
                    granularity: Granularity::Chip,
                    backing_pools: vec![pool_id.clone()],
                    is_grouping_enforced: true,
                });
                tt_pool_ids.push(pool_id);
            }
            AcceleratorKind::AmdXdna2Npu => {
                let pool_id = format!("pool:{}", dev.id);
                pools.push(Pool {
                    id: pool_id.clone(),
                    kind: PoolKind::Chips,
                    authority_id: authority_id.clone(),
                    total: 1,
                    allocatable: 1,
                    observed_used: Some(0),
                    observed_free: Some(1),
                    is_observation_debited: false,
                });
                views.push(View {
                    id: format!("view:{}", dev.id),
                    device_id: dev.id.clone(),
                    partition_id: None,
                    granularity: Granularity::Chip,
                    backing_pools: vec![pool_id],
                    is_grouping_enforced: true,
                });
            }
            AcceleratorKind::AmdRocmVulkanGpu | AcceleratorKind::AppleG14dGpu => {
                let total = dev.vram_total_bytes.saturating_add(dev.gtt_total_bytes).max(1);
                let used = dev.vram_used_bytes.saturating_add(dev.gtt_used_bytes).min(total);
                let free = total.saturating_sub(used);
                let pool_id = format!("pool:{}-memory", dev.id);
                pools.push(Pool {
                    id: pool_id.clone(),
                    kind: PoolKind::UnifiedMemoryBytes,
                    authority_id: authority_id.clone(),
                    total,
                    allocatable: total,
                    observed_used: Some(used),
                    observed_free: Some(free),
                    is_observation_debited: false,
                });
                views.push(View {
                    id: format!("view:{}", dev.id),
                    device_id: dev.id.clone(),
                    partition_id: None,
                    granularity: Granularity::Partition,
                    backing_pools: vec![pool_id],
                    is_grouping_enforced: true,
                });
            }
            AcceleratorKind::NvidiaEgpu => {
                let chip_pool = format!("pool:{}-chip", dev.id);
                pools.push(Pool {
                    id: chip_pool.clone(),
                    kind: PoolKind::Chips,
                    authority_id: authority_id.clone(),
                    total: 1,
                    allocatable: 1,
                    observed_used: Some(0),
                    observed_free: Some(1),
                    is_observation_debited: false,
                });
                let mut backing = vec![chip_pool];
                if dev.vram_total_bytes > 0 {
                    let vram_pool = format!("pool:{}-vram", dev.id);
                    let used = dev.vram_used_bytes.min(dev.vram_total_bytes);
                    let free = dev.vram_total_bytes.saturating_sub(used);
                    pools.push(Pool {
                        id: vram_pool.clone(),
                        kind: PoolKind::DedicatedMemoryBytes,
                        authority_id: authority_id.clone(),
                        total: dev.vram_total_bytes,
                        allocatable: dev.vram_total_bytes,
                        observed_used: Some(used),
                        observed_free: Some(free),
                        is_observation_debited: false,
                    });
                    backing.push(vram_pool);
                }
                views.push(View {
                    id: format!("view:{}", dev.id),
                    device_id: dev.id.clone(),
                    partition_id: None,
                    granularity: Granularity::Chip,
                    backing_pools: backing,
                    is_grouping_enforced: true,
                });
            }
        }
    }

    if tt_pool_ids.len() >= 2 {
        views.push(View {
            id: String::from("view:tenstorrent-mesh"),
            device_id: String::from("tenstorrent-mesh"),
            partition_id: None,
            granularity: Granularity::Mesh,
            backing_pools: tt_pool_ids,
            is_grouping_enforced: true,
        });
    }

    let (backend, topology) = summarize_compatibility(inv);
    let offer = Offer {
        schema: String::from(OFFER_SCHEMA),
        host_id: inv.host_id.clone(),
        host_incarnation: sanitize_token(&config.host_incarnation, "host-inc-1"),
        device_incarnation: sanitize_token(&config.device_incarnation, "dev-inc-1"),
        provider_profile_ref: inventory_ref.to_string(),
        source_profile_ref: inventory_ref.to_string(),
        revision,
        topology_generation: config.topology_generation,
        observed_at,
        observation_charge_cursor: None,
        expires_at: observed_at.saturating_add(config.offer_ttl_ticks),
        health: Health::Healthy,
        label_authority: config.label_authority,
        compatibility: Compatibility {
            backend: Some(backend),
            runtime: Some(String::from("linux-native")),
            architecture: Some(inv.cpu.architecture.clone()),
            topology: Some(topology),
            qualification_refs: vec![inventory_ref.to_string()],
        },
        pools,
        views,
    };

    molten_core::compute_capacity::validate_offer(&offer)
        .map_err(|issue| FabricPortError::malformed(format!("probed offer failed validation: {issue:?}")))?;
    Ok(offer)
}

fn summarize_compatibility(inv: &HostAcceleratorInventory) -> (String, String) {
    let tt_count = inv.accelerators.iter().filter(|a| a.kind == AcceleratorKind::TenstorrentBlackhole).count();
    let has_amd = inv.accelerators.iter().any(|a| a.kind == AcceleratorKind::AmdRocmVulkanGpu);
    let has_xdna = inv.accelerators.iter().any(|a| a.kind == AcceleratorKind::AmdXdna2Npu);
    let has_nvidia = inv.accelerators.iter().any(|a| a.kind == AcceleratorKind::NvidiaEgpu);
    let has_apple = inv.accelerators.iter().any(|a| a.kind == AcceleratorKind::AppleG14dGpu);

    let backend = if tt_count > 0 {
        String::from("tenstorrent")
    } else if has_nvidia && has_amd {
        String::from("rocm-cuda-hybrid")
    } else if has_nvidia {
        String::from("cuda")
    } else if has_amd {
        String::from("rocm-vulkan")
    } else if has_apple {
        String::from("apple-g14d")
    } else {
        String::from("cpu-only")
    };

    let topology = if tt_count > 0 {
        format!("p150a-x{tt_count}")
    } else if has_amd && has_nvidia && has_xdna {
        String::from("strix-halo-xdna2-egpu")
    } else if has_amd && has_nvidia {
        String::from("strix-halo-egpu")
    } else if has_amd {
        String::from("strix-halo-unified")
    } else if has_apple {
        String::from("m2-ultra-pe-banks")
    } else {
        String::from("homogeneous-cpu")
    };

    (backend, topology)
}

fn sanitize_token(raw: &str, fallback: &str) -> String {
    let mut cleaned = String::new();
    for ch in raw.trim().chars() {
        if ch.is_ascii_control() {
            continue;
        }
        if cleaned.len().saturating_add(ch.len_utf8()) > molten_core::compute_capacity::MAX_TEXT {
            break;
        }
        cleaned.push(ch);
    }
    if cleaned.is_empty() {
        String::from(fallback)
    } else {
        cleaned
    }
}
