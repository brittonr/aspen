const BLACKHOLE_P150A_VRAM_BYTES: u64 = 32 * 1024 * 1024 * 1024;

fn parse_amd_drm_card(
    idx: usize,
    card: &super::super::snapshot::DrmCardSnapshot,
    dev_l: &str,
    has_kfd: bool,
) -> (super::super::AcceleratorDevice, super::super::HardwareEncoder) {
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
    let device = super::super::AcceleratorDevice {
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
        has_kfd,
    };
    let encoder = super::super::HardwareEncoder {
        kind: super::super::HardwareEncoderKind::Vcn,
        device_path: card.render_node.clone().unwrap_or(device_path),
        label: String::from("AMD VCN"),
    };
    debug_assert!(!device.id.is_empty());
    debug_assert!(!encoder.device_path.is_empty());
    (device, encoder)
}

struct AppleCompat<'a> {
    card: &'a str,
    device_tree: &'a str,
}

fn build_apple_drm_device(
    idx: usize,
    card: &super::super::snapshot::DrmCardSnapshot,
    compat: AppleCompat<'_>,
    raw_mem_total: u64,
) -> super::super::AcceleratorDevice {
    let unified_budget = raw_mem_total.saturating_mul(3) / 4;
    let model = if compat.card.contains("t6022") || compat.device_tree.contains("t6022") || compat.card.contains("g14d")
    {
        String::from("Apple G14D GPU (M2 Ultra)")
    } else {
        String::from("Apple Silicon AGX GPU")
    };
    debug_assert!(unified_budget <= raw_mem_total);
    debug_assert!(!model.is_empty());
    super::super::AcceleratorDevice {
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
    }
}

fn parse_drm_cards(
    snapshot: &super::super::snapshot::HostSysfsSnapshot,
    raw_mem_total: u64,
) -> (Vec<super::super::AcceleratorDevice>, Vec<super::super::HardwareEncoder>) {
    let mut devices = Vec::with_capacity(snapshot.drm_cards.len());
    let mut encoders = Vec::with_capacity(snapshot.drm_cards.len());
    let dt_l = snapshot.device_tree_compatible.as_deref().unwrap_or("").to_ascii_lowercase();
    for (idx, card) in snapshot.drm_cards.iter().enumerate() {
        let vendor_l = card.vendor_hex.as_deref().unwrap_or("").to_ascii_lowercase();
        let dev_l = card.device_hex.as_deref().unwrap_or("").to_ascii_lowercase();
        let drv_l = card.driver_name.as_deref().unwrap_or("").to_ascii_lowercase();
        let compat_l = card.compatible.as_deref().unwrap_or("").to_ascii_lowercase();

        if vendor_l == "0x1002" || drv_l == "amdgpu" {
            let (device, encoder) = parse_amd_drm_card(idx, card, &dev_l, snapshot.has_kfd);
            devices.push(device);
            encoders.push(encoder);
        } else if drv_l.contains("asahi") || compat_l.contains("apple,agx") || compat_l.contains("g14") {
            devices.push(build_apple_drm_device(
                idx,
                card,
                AppleCompat {
                    card: &compat_l,
                    device_tree: &dt_l,
                },
                raw_mem_total,
            ));
        }
    }
    debug_assert!(devices.len() <= snapshot.drm_cards.len());
    debug_assert!(encoders.len() <= devices.len());
    (devices, encoders)
}

fn build_tenstorrent_device(chip: &super::super::snapshot::TenstorrentChipSnapshot) -> super::super::AcceleratorDevice {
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
    debug_assert!(!model.is_empty());
    debug_assert!(arch_target.is_some());
    super::super::AcceleratorDevice {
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
    }
}

fn build_xdna_device(
    idx: usize,
    accel: &super::super::snapshot::AccelDeviceSnapshot,
) -> super::super::AcceleratorDevice {
    super::super::AcceleratorDevice {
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
    }
}

fn parse_tenstorrent_and_xdna(
    snapshot: &super::super::snapshot::HostSysfsSnapshot,
) -> Vec<super::super::AcceleratorDevice> {
    let mut devices = Vec::with_capacity(snapshot.tenstorrent_chips.len().saturating_add(snapshot.accel_devices.len()));
    for chip in &snapshot.tenstorrent_chips {
        devices.push(build_tenstorrent_device(chip));
    }

    for (idx, accel) in snapshot.accel_devices.iter().enumerate() {
        let is_xdna = accel.driver_name.as_deref().is_some_and(|drv| drv.eq_ignore_ascii_case("amdxdna"));
        if !is_xdna {
            continue;
        }
        devices.push(build_xdna_device(idx, accel));
    }
    devices
}

fn build_nvidia_device_and_encoder(
    gpu: &super::super::snapshot::NvidiaGpuSnapshot,
) -> (super::super::AcceleratorDevice, super::super::HardwareEncoder) {
    let model = parse_nvidia_model(gpu.information_text.as_deref()).unwrap_or_else(|| String::from("NVIDIA GPU"));
    let vram = gpu.vram_total_bytes.unwrap_or_else(|| infer_nvidia_vram_bytes(&model));
    let device = super::super::AcceleratorDevice {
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
    };
    let encoder = super::super::HardwareEncoder {
        kind: super::super::HardwareEncoderKind::Nvenc,
        device_path: gpu.device_path.clone(),
        label: format!("NVENC ({model})"),
    };
    debug_assert!(device.is_hotplug);
    debug_assert!(!encoder.label.is_empty());
    (device, encoder)
}

fn parse_nvidia_gpus(
    gpus: &[super::super::snapshot::NvidiaGpuSnapshot],
) -> (Vec<super::super::AcceleratorDevice>, Vec<super::super::HardwareEncoder>) {
    let mut devices = Vec::with_capacity(gpus.len());
    let mut encoders = Vec::with_capacity(gpus.len());
    for gpu in gpus {
        let (device, encoder) = build_nvidia_device_and_encoder(gpu);
        devices.push(device);
        encoders.push(encoder);
    }
    (devices, encoders)
}

pub(super) fn parse_devices(
    snapshot: &super::super::snapshot::HostSysfsSnapshot,
    raw_mem_total: u64,
) -> (Vec<super::super::AcceleratorDevice>, Vec<super::super::HardwareEncoder>) {
    let (mut devices, mut encoders) = parse_drm_cards(snapshot, raw_mem_total);
    devices.extend(parse_tenstorrent_and_xdna(snapshot));
    let (nv_devices, nv_encoders) = parse_nvidia_gpus(&snapshot.nvidia_gpus);
    devices.extend(nv_devices);
    encoders.extend(nv_encoders);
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
