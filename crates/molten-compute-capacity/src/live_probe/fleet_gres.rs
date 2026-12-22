//! Pure projection from [`super::HostAcceleratorInventory`] into Kiln-compatible
//! `molten.compute.offer.v1` GRES JSON documents.
//!
//! Field names, enum snake_case wire tags, validation bounds, and byte limits match Kiln's strict
//! `#[serde(deny_unknown_fields)]` `ComputeOfferV1` parsers in `kiln-adapter-herdr` and
//! `kiln-adapter-lattice`.

use std::collections::BTreeSet;

use super::AcceleratorDevice;
use super::AcceleratorKind;
use super::HardwareEncoderKind;
use super::HostAcceleratorInventory;
use super::InterconnectKind;
use super::codec;

/// Canonical schema identifier for Kiln-compatible `molten.compute.offer.v1` fleet GRES offers.
pub const FLEET_COMPUTE_OFFER_V1_SCHEMA: &str = "molten.compute.offer.v1";
/// Maximum serialized byte size matching Kiln's `MAX_PRESSURE_PROBE_BYTES` /
/// `MAX_COMPUTE_OBSERVATION_BYTES` (64 KiB).
pub const MAX_FLEET_OFFER_BYTES: usize = 65_536;
/// Maximum accelerators accepted in one host offer.
pub const MAX_FLEET_ACCELERATORS: usize = 32;
/// Maximum warm Bao CAS model-weight digests accepted in one host offer.
pub const MAX_FLEET_WARM_MODEL_DIGESTS: usize = 128;
/// Maximum KV-cache prefix affinity keys accepted in one host offer.
pub const MAX_FLEET_KV_CACHE_PREFIXES: usize = 128;
/// Maximum peer interconnect links accepted in one host offer.
pub const MAX_FLEET_PEER_LINKS: usize = 32;
/// Maximum byte length for device IDs, labels, host IDs, and KV-cache prefix keys.
pub const MAX_FLEET_TOKEN_BYTES: usize = 128;
/// Maximum exact integer VRAM bound (`2^53 - 1`, matching Kiln `MAX_EXACT_VRAM_MIB`).
pub const MAX_FLEET_VRAM_MIB: u64 = 9_007_199_254_740_991;
/// Maximum utilization permille (`100.0%`).
pub const MAX_FLEET_UTIL_PERMILLE: u16 = 1_000;
/// Minimum valid interconnect MTU (bytes).
pub const MIN_FLEET_MTU_BYTES: u32 = 576;
/// Maximum valid interconnect MTU (bytes).
pub const MAX_FLEET_MTU_BYTES: u32 = 65_535;
/// Maximum valid interconnect bandwidth (Gbps).
pub const MAX_FLEET_BANDWIDTH_GBPS: u32 = 10_000;

const BYTES_PER_MIB: u64 = 1_024 * 1_024;
const BLAKE3_PREFIX: &str = "blake3:";
const BLAKE3_HEX_LEN: usize = 64;
const TOPOLOGY_FINGERPRINT_RECORD: &str = "compute-topology-fingerprint-v1";
const TOPOLOGY_ACCEL_RECORD: &str = "compute-topology-accel-v1";
const TOPOLOGY_LINK_RECORD: &str = "compute-topology-link-v1";

/// Strongly-typed accelerator hardware classes matching Kiln's `AcceleratorKind` wire tags.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum FleetAcceleratorKind {
    AmdRocmGpu,
    NvidiaCudaGpu,
    TenstorrentBlackhole,
    AmdXdnaNpu,
    AppleG14dGpu,
    AppleAmx,
    NvidiaGb10,
    AvdMediaEncoder,
}

impl FleetAcceleratorKind {
    /// Canonical snake_case wire label matching Kiln's `#[serde(rename_all = "snake_case")]`.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::AmdRocmGpu => "amd_rocm_gpu",
            Self::NvidiaCudaGpu => "nvidia_cuda_gpu",
            Self::TenstorrentBlackhole => "tenstorrent_blackhole",
            Self::AmdXdnaNpu => "amd_xdna_npu",
            Self::AppleG14dGpu => "apple_g14d_gpu",
            Self::AppleAmx => "apple_amx",
            Self::NvidiaGb10 => "nvidia_gb10",
            Self::AvdMediaEncoder => "avd_media_encoder",
        }
    }
}

/// Hot-plug lifecycle state matching Kiln's `HotplugState` wire tags.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum FleetHotplugState {
    Attached,
    Detaching,
    Detached,
    Faulted,
}

impl FleetHotplugState {
    /// Canonical snake_case wire label matching Kiln's `#[serde(rename_all = "snake_case")]`.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Attached => "attached",
            Self::Detaching => "detaching",
            Self::Detached => "detached",
            Self::Faulted => "faulted",
        }
    }
}

/// Peer interconnect transport matching Kiln's `InterconnectKind` wire tags.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum FleetInterconnectKind {
    Thunderbolt,
    Rdma,
    RoceV2,
    InfiniBand,
    Ethernet,
}

impl FleetInterconnectKind {
    /// Canonical snake_case wire label matching Kiln's `#[serde(rename_all = "snake_case")]`.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Thunderbolt => "thunderbolt",
            Self::Rdma => "rdma",
            Self::RoceV2 => "roce_v2",
            Self::InfiniBand => "infini_band",
            Self::Ethernet => "ethernet",
        }
    }
}

/// Directed peer interconnect link matching Kiln's `InterconnectLink`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FleetInterconnectLink {
    pub peer_host: String,
    pub transport: FleetInterconnectKind,
    pub mtu_bytes: u32,
    pub bandwidth_gbps: u32,
    pub healthy: bool,
}

/// One accelerator GRES descriptor matching Kiln's `AcceleratorGresDescriptor`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FleetAcceleratorGresDescriptor {
    pub device_id: String,
    pub kind: FleetAcceleratorKind,
    pub label: Option<String>,
    pub vram_total_mib: u64,
    pub vram_used_mib: u64,
    pub compute_util_permille: u16,
    pub unified_memory_pool: bool,
    pub hotplug_state: FleetHotplugState,
    pub generation_epoch: u64,
}

/// Kiln-compatible `molten.compute.offer.v1` host GRES offer projection.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FleetComputeOfferV1 {
    pub schema: String,
    pub host_id: String,
    pub revision: u64,
    pub topology_generation: u64,
    pub observed_at_ms: u64,
    pub accelerators: Vec<FleetAcceleratorGresDescriptor>,
    pub warm_model_digests: BTreeSet<String>,
    pub kv_cache_prefixes: BTreeSet<String>,
    pub peer_links: Vec<FleetInterconnectLink>,
}

impl FleetComputeOfferV1 {
    /// Validate every Kiln structural and numeric bound fail-closed.
    ///
    /// # Errors
    /// Returns [`molten_node_host::error::Failure`] if any field violates Kiln's strict
    /// `ComputeOfferV1::validate` invariants.
    pub fn validate(&self) -> molten_node_host::error::Result<()> {
        if self.schema != FLEET_COMPUTE_OFFER_V1_SCHEMA {
            return Err(invalid("unsupported fleet compute offer schema"));
        }
        if !is_bounded_text(&self.host_id, MAX_FLEET_TOKEN_BYTES) {
            return Err(invalid("invalid fleet compute offer host_id"));
        }
        if self.revision == 0 || self.topology_generation == 0 {
            return Err(invalid("fleet compute offer revision and topology_generation must be non-zero"));
        }
        if self.accelerators.len() > MAX_FLEET_ACCELERATORS {
            return Err(invalid("fleet compute offer exceeds max accelerators per host"));
        }
        if self.warm_model_digests.len() > MAX_FLEET_WARM_MODEL_DIGESTS {
            return Err(invalid("fleet compute offer exceeds max warm_model_digests"));
        }
        if self.kv_cache_prefixes.len() > MAX_FLEET_KV_CACHE_PREFIXES {
            return Err(invalid("fleet compute offer exceeds max kv_cache_prefixes"));
        }
        if self.peer_links.len() > MAX_FLEET_PEER_LINKS {
            return Err(invalid("fleet compute offer exceeds max peer_links"));
        }

        let mut seen_devices = BTreeSet::new();
        for accel in &self.accelerators {
            if !is_bounded_text(&accel.device_id, MAX_FLEET_TOKEN_BYTES) {
                return Err(invalid("invalid fleet accelerator device_id"));
            }
            if accel.label.as_deref().is_some_and(|label| !is_bounded_text(label, MAX_FLEET_TOKEN_BYTES)) {
                return Err(invalid("invalid fleet accelerator label"));
            }
            if accel.vram_total_mib > MAX_FLEET_VRAM_MIB || accel.vram_used_mib > MAX_FLEET_VRAM_MIB {
                return Err(invalid("fleet accelerator VRAM exceeds MAX_FLEET_VRAM_MIB"));
            }
            if accel.vram_used_mib > accel.vram_total_mib {
                return Err(invalid("fleet accelerator vram_used_mib exceeds vram_total_mib"));
            }
            if accel.compute_util_permille > MAX_FLEET_UTIL_PERMILLE {
                return Err(invalid("fleet accelerator compute_util_permille exceeds 1000"));
            }
            if accel.generation_epoch == 0 {
                return Err(invalid("fleet accelerator generation_epoch must be non-zero"));
            }
            if !seen_devices.insert(accel.device_id.as_str()) {
                return Err(invalid("duplicate fleet accelerator device_id"));
            }
        }

        for digest in &self.warm_model_digests {
            if !is_valid_bao_digest(digest) {
                return Err(invalid("invalid Bao CAS model digest in warm_model_digests"));
            }
        }
        for prefix in &self.kv_cache_prefixes {
            if !is_bounded_text(prefix, MAX_FLEET_TOKEN_BYTES) {
                return Err(invalid("invalid kv_cache_prefix token in fleet compute offer"));
            }
        }
        for link in &self.peer_links {
            if !is_bounded_text(&link.peer_host, MAX_FLEET_TOKEN_BYTES) {
                return Err(invalid("invalid interconnect peer_host in fleet compute offer"));
            }
            if link.peer_host == self.host_id {
                return Err(invalid("interconnect peer_host must not reference self"));
            }
            if link.mtu_bytes < MIN_FLEET_MTU_BYTES || link.mtu_bytes > MAX_FLEET_MTU_BYTES {
                return Err(invalid("interconnect mtu_bytes out of bounds"));
            }
            if link.bandwidth_gbps == 0 || link.bandwidth_gbps > MAX_FLEET_BANDWIDTH_GBPS {
                return Err(invalid("interconnect bandwidth_gbps out of bounds"));
            }
        }
        Ok(())
    }

    /// Render deterministic compact JSON strictly matching Kiln's `ComputeOfferV1` wire schema.
    #[must_use]
    pub fn to_json_string(&self) -> String {
        let mut out = String::with_capacity(512);
        out.push('{');
        codec::push_kv_str(&mut out, "schema", &self.schema, true);
        codec::push_kv_str(&mut out, "host_id", &self.host_id, false);
        codec::push_kv_u64(&mut out, "revision", self.revision, false);
        codec::push_kv_u64(&mut out, "topology_generation", self.topology_generation, false);
        codec::push_kv_u64(&mut out, "observed_at_ms", self.observed_at_ms, false);

        out.push_str(",\"accelerators\":[");
        for (idx, accel) in self.accelerators.iter().enumerate() {
            if idx > 0 {
                out.push(',');
            }
            out.push('{');
            codec::push_kv_str(&mut out, "device_id", &accel.device_id, true);
            codec::push_kv_str(&mut out, "kind", accel.kind.as_str(), false);
            if let Some(label) = accel.label.as_deref() {
                codec::push_kv_str(&mut out, "label", label, false);
            }
            codec::push_kv_u64(&mut out, "vram_total_mib", accel.vram_total_mib, false);
            codec::push_kv_u64(&mut out, "vram_used_mib", accel.vram_used_mib, false);
            codec::push_kv_u64(&mut out, "compute_util_permille", u64::from(accel.compute_util_permille), false);
            codec::push_kv_bool(&mut out, "unified_memory_pool", accel.unified_memory_pool, false);
            codec::push_kv_str(&mut out, "hotplug_state", accel.hotplug_state.as_str(), false);
            codec::push_kv_u64(&mut out, "generation_epoch", accel.generation_epoch, false);
            out.push('}');
        }
        out.push(']');

        out.push_str(",\"warm_model_digests\":[");
        for (idx, digest) in self.warm_model_digests.iter().enumerate() {
            if idx > 0 {
                out.push(',');
            }
            out.push('"');
            codec::push_json_escaped(&mut out, digest);
            out.push('"');
        }
        out.push(']');

        out.push_str(",\"kv_cache_prefixes\":[");
        for (idx, prefix) in self.kv_cache_prefixes.iter().enumerate() {
            if idx > 0 {
                out.push(',');
            }
            out.push('"');
            codec::push_json_escaped(&mut out, prefix);
            out.push('"');
        }
        out.push(']');

        out.push_str(",\"peer_links\":[");
        for (idx, link) in self.peer_links.iter().enumerate() {
            if idx > 0 {
                out.push(',');
            }
            out.push('{');
            codec::push_kv_str(&mut out, "peer_host", &link.peer_host, true);
            codec::push_kv_str(&mut out, "transport", link.transport.as_str(), false);
            codec::push_kv_u64(&mut out, "mtu_bytes", u64::from(link.mtu_bytes), false);
            codec::push_kv_u64(&mut out, "bandwidth_gbps", u64::from(link.bandwidth_gbps), false);
            codec::push_kv_bool(&mut out, "healthy", link.healthy, false);
            out.push('}');
        }
        out.push_str("]}");
        out
    }

    /// Validate and serialize to UTF-8 JSON bytes bounded to [`MAX_FLEET_OFFER_BYTES`] (65,536
    /// bytes).
    ///
    /// # Errors
    /// Returns [`molten_node_host::error::Failure`] if validation fails or the serialized JSON
    /// exceeds [`MAX_FLEET_OFFER_BYTES`].
    pub fn to_bounded_json_bytes(&self) -> molten_node_host::error::Result<Vec<u8>> {
        self.validate()?;
        let json = self.to_json_string();
        if json.len() > MAX_FLEET_OFFER_BYTES {
            return Err(invalid(format!(
                "serialized fleet compute offer ({} bytes) exceeds maximum {} bytes",
                json.len(),
                MAX_FLEET_OFFER_BYTES
            )));
        }
        Ok(json.into_bytes())
    }
}

/// Purely project a probed [`HostAcceleratorInventory`] into a Kiln-compatible
/// [`FleetComputeOfferV1`].
#[must_use]
pub fn project_fleet_gres_offer(
    inventory: &HostAcceleratorInventory,
    revision: u64,
    topology_generation: u64,
    observed_at_ms: u64,
) -> FleetComputeOfferV1 {
    let host_id = sanitize_public_token(&inventory.host_id, "unknown-host");
    let effective_revision = revision.max(1);
    let effective_generation = topology_generation.max(1);

    let mut accelerators = Vec::new();
    let mut seen_device_ids = BTreeSet::new();

    for (idx, dev) in inventory.accelerators.iter().enumerate() {
        if accelerators.len() >= MAX_FLEET_ACCELERATORS {
            break;
        }
        let fallback_id = format!("accel-{idx}");
        let device_id = sanitize_public_token(&dev.id, &fallback_id);
        if !seen_device_ids.insert(device_id.clone()) {
            continue;
        }
        let (kind, unified_memory_pool, total_bytes, used_bytes) = classify_device(dev);
        let vram_total_mib = (total_bytes / BYTES_PER_MIB).min(MAX_FLEET_VRAM_MIB);
        let vram_used_mib = (used_bytes / BYTES_PER_MIB).min(vram_total_mib);
        let label = sanitize_label(&dev.model);
        accelerators.push(FleetAcceleratorGresDescriptor {
            device_id,
            kind,
            label,
            vram_total_mib,
            vram_used_mib,
            compute_util_permille: 0,
            unified_memory_pool,
            hotplug_state: FleetHotplugState::Attached,
            generation_epoch: effective_generation,
        });
    }

    let is_apple_amx = inventory.cpu.has_amx
        && (inventory.cpu.architecture.starts_with("aarch64")
            || inventory.cpu.model_name.to_ascii_lowercase().contains("apple"));
    if is_apple_amx
        && accelerators.len() < MAX_FLEET_ACCELERATORS
        && seen_device_ids.insert(String::from("apple-amx-0"))
    {
        accelerators.push(FleetAcceleratorGresDescriptor {
            device_id: String::from("apple-amx-0"),
            kind: FleetAcceleratorKind::AppleAmx,
            label: Some(String::from("Apple AMX")),
            vram_total_mib: 0,
            vram_used_mib: 0,
            compute_util_permille: 0,
            unified_memory_pool: true,
            hotplug_state: FleetHotplugState::Attached,
            generation_epoch: effective_generation,
        });
    }

    for (idx, enc) in inventory.hardware_encoders.iter().filter(|enc| enc.kind == HardwareEncoderKind::Avd).enumerate()
    {
        if accelerators.len() >= MAX_FLEET_ACCELERATORS {
            break;
        }
        let device_id = format!("avd-encoder-{idx}");
        if !seen_device_ids.insert(device_id.clone()) {
            continue;
        }
        accelerators.push(FleetAcceleratorGresDescriptor {
            device_id,
            kind: FleetAcceleratorKind::AvdMediaEncoder,
            label: sanitize_label(&enc.label),
            vram_total_mib: 0,
            vram_used_mib: 0,
            compute_util_permille: 0,
            unified_memory_pool: false,
            hotplug_state: FleetHotplugState::Attached,
            generation_epoch: effective_generation,
        });
    }

    let mut peer_links = Vec::new();
    for link in &inventory.interconnects {
        if peer_links.len() >= MAX_FLEET_PEER_LINKS {
            break;
        }
        let Some((transport, default_mtu, bandwidth_gbps)) = classify_peer_link(link.kind, &link.name) else {
            continue;
        };
        let mtu_bytes = if link.mtu < MIN_FLEET_MTU_BYTES {
            default_mtu
        } else {
            link.mtu.min(MAX_FLEET_MTU_BYTES)
        };
        let sanitized_name = sanitize_public_token(&link.name, "link");
        let mut peer_host = sanitize_public_token(&format!("iface:{sanitized_name}"), "iface:link");
        if peer_host == host_id {
            peer_host = sanitize_public_token(&format!("peer:{sanitized_name}"), "peer:link");
        }
        if peer_host == host_id {
            continue;
        }
        peer_links.push(FleetInterconnectLink {
            peer_host,
            transport,
            mtu_bytes,
            bandwidth_gbps,
            healthy: link.is_up,
        });
    }

    FleetComputeOfferV1 {
        schema: String::from(FLEET_COMPUTE_OFFER_V1_SCHEMA),
        host_id,
        revision: effective_revision,
        topology_generation: effective_generation,
        observed_at_ms,
        accelerators,
        warm_model_digests: BTreeSet::new(),
        kv_cache_prefixes: BTreeSet::new(),
        peer_links,
    }
}

/// Purely convert a probed [`HostAcceleratorInventory`] into a validated, bounded Kiln-compatible
/// `molten.compute.offer.v1` JSON document (`<= 65,536` bytes).
///
/// # Errors
/// Returns [`molten_node_host::error::Failure`] if validation or byte bounds fail.
pub fn to_fleet_gres_offer_json(
    inventory: &HostAcceleratorInventory,
    revision: u64,
    topology_generation: u64,
    observed_at_ms: u64,
) -> molten_node_host::error::Result<String> {
    let offer = project_fleet_gres_offer(inventory, revision, topology_generation, observed_at_ms);
    let bytes = offer.to_bounded_json_bytes()?;
    String::from_utf8(bytes).map_err(|err| invalid(format!("fleet compute offer utf8 error: {err}")))
}

/// Compute a deterministic canonical BLAKE3 digest over the structural accelerator and interconnect
/// topology of `inventory`.
///
/// Intentionally excludes volatile telemetry (`observed_at`, `vram_used_bytes`, `gtt_used_bytes`,
/// free host RAM) so `topology_generation` bumps only when hardware devices or interconnect fabric
/// state actually change.
///
/// # Errors
/// Returns [`molten_node_host::error::Failure`] if canonical Preserves hashing fails.
pub fn compute_topology_digest(inventory: &HostAcceleratorInventory) -> molten_node_host::error::Result<String> {
    let accel_records: Vec<preserves::IOValue> = inventory
        .accelerators
        .iter()
        .map(|dev| {
            molten_preserves_shell::record(TOPOLOGY_ACCEL_RECORD, vec![
                molten_preserves_shell::string(&dev.id),
                molten_preserves_shell::string(dev.kind.as_str()),
                molten_preserves_shell::string(&dev.device_path),
                molten_preserves_shell::u64_value(dev.vram_total_bytes),
                molten_preserves_shell::u64_value(dev.gtt_total_bytes),
                molten_preserves_shell::bool_value(dev.is_hotplug),
                molten_preserves_shell::bool_value(dev.has_kfd),
            ])
        })
        .collect();

    let link_records: Vec<preserves::IOValue> = inventory
        .interconnects
        .iter()
        .filter(|link| link.kind != InterconnectKind::Other)
        .map(|link| {
            molten_preserves_shell::record(TOPOLOGY_LINK_RECORD, vec![
                molten_preserves_shell::string(&link.name),
                molten_preserves_shell::string(link.kind.as_str()),
                molten_preserves_shell::u64_value(u64::from(link.mtu)),
                molten_preserves_shell::bool_value(link.is_up),
            ])
        })
        .collect();

    let avd_paths: Vec<preserves::IOValue> = inventory
        .hardware_encoders
        .iter()
        .filter(|enc| enc.kind == HardwareEncoderKind::Avd)
        .map(|enc| molten_preserves_shell::string(&enc.device_path))
        .collect();

    let value = molten_preserves_shell::record(TOPOLOGY_FINGERPRINT_RECORD, vec![
        molten_preserves_shell::string(&inventory.host_id),
        molten_preserves_shell::bool_value(inventory.cpu.has_amx),
        molten_preserves_shell::sequence(accel_records),
        molten_preserves_shell::sequence(link_records),
        molten_preserves_shell::sequence(avd_paths),
    ]);
    molten_preserves_shell::canonical_hash(&value)
}

fn classify_device(dev: &AcceleratorDevice) -> (FleetAcceleratorKind, bool, u64, u64) {
    match dev.kind {
        AcceleratorKind::AmdRocmVulkanGpu => {
            if dev.gtt_total_bytes > 0 {
                let total = dev.vram_total_bytes.saturating_add(dev.gtt_total_bytes);
                let used = dev.vram_used_bytes.saturating_add(dev.gtt_used_bytes).min(total);
                (FleetAcceleratorKind::AmdRocmGpu, true, total, used)
            } else {
                let used = dev.vram_used_bytes.min(dev.vram_total_bytes);
                (FleetAcceleratorKind::AmdRocmGpu, false, dev.vram_total_bytes, used)
            }
        }
        AcceleratorKind::TenstorrentBlackhole => {
            let used = dev.vram_used_bytes.min(dev.vram_total_bytes);
            (FleetAcceleratorKind::TenstorrentBlackhole, false, dev.vram_total_bytes, used)
        }
        AcceleratorKind::AmdXdna2Npu => {
            let used = dev.vram_used_bytes.min(dev.vram_total_bytes);
            (FleetAcceleratorKind::AmdXdnaNpu, false, dev.vram_total_bytes, used)
        }
        AcceleratorKind::NvidiaEgpu => {
            let is_gb10 = dev.model.to_ascii_lowercase().contains("gb10");
            let kind = if is_gb10 {
                FleetAcceleratorKind::NvidiaGb10
            } else {
                FleetAcceleratorKind::NvidiaCudaGpu
            };
            let unified = is_gb10 || dev.gtt_total_bytes > 0;
            let total = dev.vram_total_bytes.saturating_add(dev.gtt_total_bytes);
            let used = dev.vram_used_bytes.saturating_add(dev.gtt_used_bytes).min(total);
            (kind, unified, total, used)
        }
        AcceleratorKind::AppleG14dGpu => {
            let total = dev.vram_total_bytes.saturating_add(dev.gtt_total_bytes);
            let used = dev.vram_used_bytes.saturating_add(dev.gtt_used_bytes).min(total);
            (FleetAcceleratorKind::AppleG14dGpu, true, total, used)
        }
    }
}

fn classify_peer_link(kind: InterconnectKind, name: &str) -> Option<(FleetInterconnectKind, u32, u32)> {
    match kind {
        InterconnectKind::Thunderbolt => Some((FleetInterconnectKind::Thunderbolt, 65_520, 40)),
        InterconnectKind::Rdma => {
            let lower = name.to_ascii_lowercase();
            let transport = if lower.starts_with("roce") {
                FleetInterconnectKind::RoceV2
            } else if lower.starts_with("ib") {
                FleetInterconnectKind::InfiniBand
            } else {
                FleetInterconnectKind::Rdma
            };
            Some((transport, 4_096, 100))
        }
        InterconnectKind::Ethernet => Some((FleetInterconnectKind::Ethernet, 1_500, 10)),
        InterconnectKind::Other => None,
    }
}

fn sanitize_public_token(raw: &str, fallback: &str) -> String {
    let mut cleaned = String::new();
    let mut prev_dot = false;
    for ch in raw.trim().chars() {
        if cleaned.len() >= MAX_FLEET_TOKEN_BYTES {
            break;
        }
        let mapped = if ch.is_ascii_alphanumeric() || matches!(ch, '-' | '_' | '.' | ':' | '@' | '+') {
            ch
        } else if ch.is_control() {
            continue;
        } else {
            '-'
        };
        if mapped == '.' && prev_dot {
            continue;
        }
        prev_dot = mapped == '.';
        cleaned.push(mapped);
    }
    if cleaned.is_empty() {
        String::from(fallback)
    } else {
        cleaned
    }
}

fn sanitize_label(raw: &str) -> Option<String> {
    let mut cleaned = String::new();
    for ch in raw.trim().chars() {
        if ch.is_control() {
            continue;
        }
        if cleaned.len().saturating_add(ch.len_utf8()) > MAX_FLEET_TOKEN_BYTES {
            break;
        }
        cleaned.push(ch);
    }
    if cleaned.is_empty() { None } else { Some(cleaned) }
}

fn is_bounded_text(value: &str, max_bytes: usize) -> bool {
    !value.is_empty() && value.len() <= max_bytes && !value.chars().any(char::is_control)
}

fn is_valid_bao_digest(value: &str) -> bool {
    let hex = value.strip_prefix(BLAKE3_PREFIX).unwrap_or(value);
    hex.len() == BLAKE3_HEX_LEN && hex.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

fn invalid(msg: impl Into<String>) -> molten_node_host::error::Failure {
    molten_node_host::error::Failure::invalid_harness(msg)
}
