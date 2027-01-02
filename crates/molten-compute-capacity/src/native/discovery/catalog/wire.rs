//! Fail-closed validation and canonical compact JSON encoding for [`FleetResourceOfferV1`].

const BLAKE3_PREFIX: &str = "blake3:";
const BLAKE3_HEX_LEN: usize = 64;

impl super::FleetResourceOfferV1 {
    /// Validate every Kiln structural and numeric bound fail-closed.
    ///
    /// # Errors
    /// Returns [`molten_node_host::error::Failure`] if any field violates Kiln's strict
    /// `ComputeOfferV1::validate` invariants.
    pub fn validate(&self) -> molten_node_host::error::Result<()> {
        self.validate_header()?;
        self.validate_accelerators()?;
        for digest in &self.warm_model_digests {
            if !is_valid_bao_digest(digest) {
                return Err(invalid("invalid Bao CAS model digest in warm_model_digests"));
            }
        }
        for prefix in &self.kv_cache_prefixes {
            if !is_bounded_text(prefix, super::MAX_FLEET_TOKEN_BYTES) {
                return Err(invalid("invalid kv_cache_prefix token in fleet compute offer"));
            }
        }
        self.validate_peer_links()?;
        self.validate_views()
    }

    fn validate_header(&self) -> molten_node_host::error::Result<()> {
        if self.schema != super::FLEET_COMPUTE_OFFER_V1_SCHEMA {
            return Err(invalid("unsupported fleet compute offer schema"));
        }
        if !is_bounded_text(&self.host_id, super::MAX_FLEET_TOKEN_BYTES) {
            return Err(invalid("invalid fleet compute offer host_id"));
        }
        if self.revision == 0 || self.topology_generation == 0 {
            return Err(invalid("fleet compute offer revision and topology_generation must be non-zero"));
        }
        if self.total_memory_mib > super::MAX_FLEET_VRAM_MIB {
            return Err(invalid("fleet compute offer total_memory_mib exceeds MAX_FLEET_VRAM_MIB"));
        }
        if self.free_memory_mib > self.total_memory_mib {
            return Err(invalid("fleet compute offer free_memory_mib exceeds total_memory_mib"));
        }
        if self.free_storage_mib > super::MAX_FLEET_VRAM_MIB {
            return Err(invalid("fleet compute offer free_storage_mib exceeds MAX_FLEET_VRAM_MIB"));
        }
        if self.accelerators.len() > super::MAX_FLEET_ACCELERATORS {
            return Err(invalid("fleet compute offer exceeds max accelerators per host"));
        }
        if self.views.len() > super::MAX_FLEET_ACCELERATORS {
            return Err(invalid("fleet compute offer exceeds max views per host"));
        }
        if self.warm_model_digests.len() > super::MAX_FLEET_WARM_MODEL_DIGESTS {
            return Err(invalid("fleet compute offer exceeds max warm_model_digests"));
        }
        if self.kv_cache_prefixes.len() > super::MAX_FLEET_KV_CACHE_PREFIXES {
            return Err(invalid("fleet compute offer exceeds max kv_cache_prefixes"));
        }
        if self.peer_links.len() > super::MAX_FLEET_PEER_LINKS {
            return Err(invalid("fleet compute offer exceeds max peer_links"));
        }
        debug_assert!(self.free_memory_mib <= self.total_memory_mib);
        debug_assert!(self.revision > 0);
        Ok(())
    }

    fn validate_accelerators(&self) -> molten_node_host::error::Result<()> {
        let mut seen_devices = std::collections::BTreeSet::new();
        for accel in &self.accelerators {
            if !is_bounded_text(&accel.device_id, super::MAX_FLEET_TOKEN_BYTES) {
                return Err(invalid("invalid fleet accelerator device_id"));
            }
            if accel.label.as_deref().is_some_and(|label| !is_bounded_text(label, super::MAX_FLEET_TOKEN_BYTES)) {
                return Err(invalid("invalid fleet accelerator label"));
            }
            if accel.vram_total_mib > super::MAX_FLEET_VRAM_MIB || accel.vram_used_mib > super::MAX_FLEET_VRAM_MIB {
                return Err(invalid("fleet accelerator VRAM exceeds MAX_FLEET_VRAM_MIB"));
            }
            if accel.vram_used_mib > accel.vram_total_mib {
                return Err(invalid("fleet accelerator vram_used_mib exceeds vram_total_mib"));
            }
            if accel.compute_util_permille > super::MAX_FLEET_UTIL_PERMILLE {
                return Err(invalid("fleet accelerator compute_util_permille exceeds 1000"));
            }
            if accel.generation_epoch == 0 {
                return Err(invalid("fleet accelerator generation_epoch must be non-zero"));
            }
            if !seen_devices.insert(accel.device_id.as_str()) {
                return Err(invalid("duplicate fleet accelerator device_id"));
            }
        }
        debug_assert_eq!(seen_devices.len(), self.accelerators.len());
        debug_assert!(self.accelerators.iter().all(|a| a.vram_used_mib <= a.vram_total_mib));
        Ok(())
    }

    fn validate_peer_links(&self) -> molten_node_host::error::Result<()> {
        for link in &self.peer_links {
            if !is_bounded_text(&link.peer_host, super::MAX_FLEET_TOKEN_BYTES) {
                return Err(invalid("invalid interconnect peer_host in fleet compute offer"));
            }
            if link.peer_host == self.host_id {
                return Err(invalid("interconnect peer_host must not reference self"));
            }
            if link.mtu_bytes < super::MIN_FLEET_MTU_BYTES || link.mtu_bytes > super::MAX_FLEET_MTU_BYTES {
                return Err(invalid("interconnect mtu_bytes out of bounds"));
            }
            if link.bandwidth_gbps == 0 || link.bandwidth_gbps > super::MAX_FLEET_BANDWIDTH_GBPS {
                return Err(invalid("interconnect bandwidth_gbps out of bounds"));
            }
        }
        Ok(())
    }

    fn validate_views(&self) -> molten_node_host::error::Result<()> {
        let mut seen_views = std::collections::BTreeSet::new();
        for view in &self.views {
            if !is_bounded_text(&view.id, super::MAX_FLEET_TOKEN_BYTES) {
                return Err(invalid("invalid view id in fleet compute offer"));
            }
            if !seen_views.insert(view.id.as_str()) {
                return Err(invalid("duplicate view id in fleet compute offer"));
            }
            if !is_valid_granularity(&view.granularity) {
                return Err(invalid("invalid view granularity in fleet compute offer"));
            }
            if view.backing_pools.is_empty() || view.backing_pools.len() > super::MAX_FLEET_ACCELERATORS {
                return Err(invalid("view backing_pools count out of bounds"));
            }
            let mut seen_pools = std::collections::BTreeSet::new();
            for pool_id in &view.backing_pools {
                if !is_bounded_text(pool_id, super::MAX_FLEET_TOKEN_BYTES) {
                    return Err(invalid("invalid view backing_pool id in fleet compute offer"));
                }
                if !seen_pools.insert(pool_id.as_str()) {
                    return Err(invalid("duplicate view backing_pool id in fleet compute offer"));
                }
            }
        }
        debug_assert_eq!(seen_views.len(), self.views.len());
        debug_assert!(self.views.iter().all(|v| !v.backing_pools.is_empty()));
        Ok(())
    }

    /// Render deterministic compact JSON strictly matching Kiln's `ComputeOfferV1` wire schema.
    #[must_use]
    pub fn to_json_string(&self) -> String {
        let mut out = crate::live_probe::codec::JsonBuffer::with_capacity(768);
        out.push('{');
        out.push_kv_str(crate::live_probe::codec::JsonKey("schema"), &self.schema, true);
        out.push_kv_str(crate::live_probe::codec::JsonKey("host_id"), &self.host_id, false);
        out.push_kv_u64("revision", self.revision, false);
        out.push_kv_u64("topology_generation", self.topology_generation, false);
        out.push_kv_u64("observed_at_ms", self.observed_at_ms, false);
        out.push_kv_u64("free_cpu_cores", u64::from(self.free_cpu_cores), false);
        out.push_kv_u64("free_memory_mib", self.free_memory_mib, false);
        out.push_kv_u64("total_memory_mib", self.total_memory_mib, false);
        out.push_kv_u64("free_storage_mib", self.free_storage_mib, false);
        out.push_kv_bool("cgroup_v2_delegated", self.cgroup_v2_delegated);
        self.push_accelerators_json(&mut out);
        push_str_array_field(&mut out, "warm_model_digests", &self.warm_model_digests);
        push_str_array_field(&mut out, "kv_cache_prefixes", &self.kv_cache_prefixes);
        self.push_peer_links_json(&mut out);
        self.push_views_json(&mut out);
        out.push('}');
        let rendered = out.into_string();
        debug_assert!(rendered.starts_with('{'));
        debug_assert!(rendered.ends_with('}'));
        rendered
    }

    fn push_accelerators_json(&self, out: &mut crate::live_probe::codec::JsonBuffer) {
        out.push_str(",\"accelerators\":[");
        for (idx, accel) in self.accelerators.iter().enumerate() {
            if idx > 0 {
                out.push(',');
            }
            out.push('{');
            out.push_kv_str(crate::live_probe::codec::JsonKey("device_id"), &accel.device_id, true);
            out.push_kv_str(crate::live_probe::codec::JsonKey("kind"), accel.kind.as_str(), false);
            if let Some(label) = accel.label.as_deref() {
                out.push_kv_str(crate::live_probe::codec::JsonKey("label"), label, false);
            }
            out.push_kv_u64("vram_total_mib", accel.vram_total_mib, false);
            out.push_kv_u64("vram_used_mib", accel.vram_used_mib, false);
            out.push_kv_u64("compute_util_permille", u64::from(accel.compute_util_permille), false);
            out.push_kv_bool("unified_memory_pool", accel.unified_memory_pool);
            out.push_kv_str(crate::live_probe::codec::JsonKey("hotplug_state"), accel.hotplug_state.as_str(), false);
            out.push_kv_u64("generation_epoch", accel.generation_epoch, false);
            out.push('}');
        }
        out.push(']');
        debug_assert!(self.accelerators.len() <= super::MAX_FLEET_ACCELERATORS);
        debug_assert!(!self.host_id.is_empty());
    }

    fn push_peer_links_json(&self, out: &mut crate::live_probe::codec::JsonBuffer) {
        out.push_str(",\"peer_links\":[");
        for (idx, link) in self.peer_links.iter().enumerate() {
            if idx > 0 {
                out.push(',');
            }
            out.push('{');
            out.push_kv_str(crate::live_probe::codec::JsonKey("peer_host"), &link.peer_host, true);
            out.push_kv_str(crate::live_probe::codec::JsonKey("transport"), link.transport.as_str(), false);
            out.push_kv_u64("mtu_bytes", u64::from(link.mtu_bytes), false);
            out.push_kv_u64("bandwidth_gbps", u64::from(link.bandwidth_gbps), false);
            out.push_kv_bool("healthy", link.healthy);
            out.push('}');
        }
        out.push(']');
    }

    fn push_views_json(&self, out: &mut crate::live_probe::codec::JsonBuffer) {
        out.push_str(",\"views\":[");
        for (idx, view) in self.views.iter().enumerate() {
            if idx > 0 {
                out.push(',');
            }
            out.push('{');
            out.push_kv_str(crate::live_probe::codec::JsonKey("id"), &view.id, true);
            out.push_kv_str(crate::live_probe::codec::JsonKey("granularity"), &view.granularity, false);
            push_str_array_field(out, "backing_pools", &view.backing_pools);
            out.push_kv_bool("is_grouping_enforced", view.is_grouping_enforced);
            out.push('}');
        }
        out.push(']');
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
        if json.len() > super::MAX_FLEET_OFFER_BYTES {
            return Err(invalid(format!(
                "serialized fleet compute offer ({} bytes) exceeds maximum {} bytes",
                json.len(),
                super::MAX_FLEET_OFFER_BYTES
            )));
        }
        Ok(json.into_bytes())
    }
}

fn push_str_array_field<'a>(
    out: &mut crate::live_probe::codec::JsonBuffer,
    key: &str,
    items: impl IntoIterator<Item = &'a String>,
) {
    out.push_str(",\"");
    out.push_str(key);
    out.push_str("\":[");
    for (idx, item) in items.into_iter().enumerate() {
        if idx > 0 {
            out.push(',');
        }
        out.push('"');
        out.push_escaped(item);
        out.push('"');
    }
    out.push(']');
}

fn is_bounded_text(value: &str, max_bytes: usize) -> bool {
    !value.is_empty() && value.len() <= max_bytes && !value.chars().any(char::is_control)
}

fn is_valid_granularity(value: &str) -> bool {
    matches!(value, "chip" | "mmio-bundle" | "tray" | "mesh" | "partition" | "alias")
}

fn is_valid_bao_digest(value: &str) -> bool {
    let hex = value.strip_prefix(BLAKE3_PREFIX).unwrap_or(value);
    hex.len() == BLAKE3_HEX_LEN && hex.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

pub(super) fn invalid(msg: impl Into<String>) -> molten_node_host::error::Failure {
    molten_node_host::error::Failure::invalid_harness(msg)
}
