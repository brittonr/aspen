//! Fail-closed validation and canonical compact JSON encoding for [`FleetComputeOfferV1`].

use std::collections::BTreeSet;

use super::FLEET_COMPUTE_OFFER_V1_SCHEMA;
use super::FleetComputeOfferV1;
use super::MAX_FLEET_ACCELERATORS;
use super::MAX_FLEET_BANDWIDTH_GBPS;
use super::MAX_FLEET_KV_CACHE_PREFIXES;
use super::MAX_FLEET_MTU_BYTES;
use super::MAX_FLEET_OFFER_BYTES;
use super::MAX_FLEET_PEER_LINKS;
use super::MAX_FLEET_TOKEN_BYTES;
use super::MAX_FLEET_UTIL_PERMILLE;
use super::MAX_FLEET_VRAM_MIB;
use super::MAX_FLEET_WARM_MODEL_DIGESTS;
use super::MIN_FLEET_MTU_BYTES;
use crate::live_probe::codec;

const BLAKE3_PREFIX: &str = "blake3:";
const BLAKE3_HEX_LEN: usize = 64;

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

fn is_bounded_text(value: &str, max_bytes: usize) -> bool {
    !value.is_empty() && value.len() <= max_bytes && !value.chars().any(char::is_control)
}

fn is_valid_bao_digest(value: &str) -> bool {
    let hex = value.strip_prefix(BLAKE3_PREFIX).unwrap_or(value);
    hex.len() == BLAKE3_HEX_LEN && hex.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

pub(super) fn invalid(msg: impl Into<String>) -> molten_node_host::error::Failure {
    molten_node_host::error::Failure::invalid_harness(msg)
}
