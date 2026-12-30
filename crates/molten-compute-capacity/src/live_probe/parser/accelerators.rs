const BLACKHOLE_P150A_VRAM_BYTES: u64 = 32 * 1024 * 1024 * 1024;

pub(super) fn parse_accelerators(
    snapshot: &super::super::snapshot::HostSysfsSnapshot,
    raw_mem_total: u64,
) -> (Vec<super::super::AcceleratorDevice>, Vec<super::super::HardwareEncoder>) {
    let max_devices = snapshot
        .drm_cards
        .len()
        .saturating_add(snapshot.tenstorrent_chips.len())
        .saturating_add(snapshot.accel_devices.len())
        .saturating_add(snapshot.nvidia_gpus.len());
    let max_encoders = snapshot.drm_cards.len().saturating_add(snapshot.nvidia_gpus.len());
    let mut devices = Vec::with_capacity(max_devices);
    let mut encoders = Vec::with_capacity(max_encoders);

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
            devices.push(super::super::AcceleratorDevice {
                id: format!("amd-gpu-{idx}"),
                kind: super::super::AcceleratorKind::AmdRocmVulkanGpu,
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
            encoders.push(super::super::HardwareEncoder {
                kind: super::super::HardwareEncoderKind::Vcn,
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
            devices.push(super::super::AcceleratorDevice {
                id: format!("apple-gpu-{idx}"),
                kind: super::super::AcceleratorKind::AppleG14dGpu,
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
        devices.push(super::super::AcceleratorDevice {
            id: format!("tenstorrent-{}", chip.index),
            kind: super::super::AcceleratorKind::TenstorrentBlackhole,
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
        devices.push(super::super::AcceleratorDevice {
            id: format!("amd-xdna-{idx}"),
            kind: super::super::AcceleratorKind::AmdXdna2Npu,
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
        devices.push(super::super::AcceleratorDevice {
            id: format!("nvidia-{}", gpu.index),
            kind: super::super::AcceleratorKind::NvidiaEgpu,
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
        encoders.push(super::super::HardwareEncoder {
            kind: super::super::HardwareEncoderKind::Nvenc,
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
