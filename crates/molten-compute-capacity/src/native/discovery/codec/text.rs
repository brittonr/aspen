//! Deterministic canonical JSON renderer and buffer for host hardware inventories.

fn render_cpu_and_memory(out: &mut JsonBuffer, inv: &super::super::HostAcceleratorInventory) {
    out.push_str(",\"cpu\":{");
    out.push_kv_str(JsonKey("architecture"), &inv.cpu.architecture, true);
    out.push_kv_u64("logical_cores", u64::from(inv.cpu.logical_cores), false);
    out.push_kv_u64("physical_cores", u64::from(inv.cpu.physical_cores), false);
    out.push_kv_str(JsonKey("model_name"), &inv.cpu.model_name, false);
    out.push_kv_bool("has_amx", inv.cpu.has_amx);
    out.push_str(",\"banks\":[");
    for (idx, bank) in inv.cpu.banks.iter().enumerate() {
        if idx > 0 {
            out.push(',');
        }
        out.push('{');
        out.push_kv_str(JsonKey("kind"), bank.kind.as_str(), true);
        out.push_kv_opt_u64("cluster_id", bank.cluster_id.map(u64::from), false);
        out.push_kv_opt_u64("max_freq_khz", bank.max_freq_khz, false);
        out.push_kv_opt_u64("capacity", bank.capacity.map(u64::from), false);
        out.push_str(",\"cpu_ids\":[");
        for (cidx, &cid) in bank.cpu_ids.iter().enumerate() {
            if cidx > 0 {
                out.push(',');
            }
            out.push_u64(u64::from(cid));
        }
        out.push_str("]}");
    }
    out.push_str("]}");

    out.push_str(",\"memory\":{");
    out.push_kv_u64("total_bytes", inv.memory.total_bytes, true);
    out.push_kv_u64("available_bytes", inv.memory.available_bytes, false);
    out.push_kv_u64("free_bytes", inv.memory.free_bytes, false);
    out.push_kv_u64("unified_gpu_total_bytes", inv.memory.unified_gpu_total_bytes, false);
    out.push_kv_u64("unified_gpu_used_bytes", inv.memory.unified_gpu_used_bytes, false);
    out.push_kv_u64("unified_gpu_headroom_bytes", inv.memory.unified_gpu_headroom_bytes, false);
    out.push('}');
    debug_assert!(!inv.cpu.architecture.is_empty());
    debug_assert!(inv.memory.available_bytes <= inv.memory.total_bytes);
}

fn render_accelerators(out: &mut JsonBuffer, accelerators: &[super::super::AcceleratorDevice]) {
    out.push_str(",\"accelerators\":[");
    for (idx, dev) in accelerators.iter().enumerate() {
        if idx > 0 {
            out.push(',');
        }
        out.push('{');
        out.push_kv_str(JsonKey("id"), &dev.id, true);
        out.push_kv_str(JsonKey("kind"), dev.kind.as_str(), false);
        out.push_kv_str(JsonKey("vendor"), &dev.vendor, false);
        out.push_kv_str(JsonKey("model"), &dev.model, false);
        out.push_kv_opt_str("arch_target", dev.arch_target.as_deref(), false);
        out.push_kv_str(JsonKey("device_path"), &dev.device_path, false);
        out.push_kv_opt_str("render_node", dev.render_node.as_deref(), false);
        out.push_kv_u64("vram_total_bytes", dev.vram_total_bytes, false);
        out.push_kv_u64("vram_used_bytes", dev.vram_used_bytes, false);
        out.push_kv_u64("gtt_total_bytes", dev.gtt_total_bytes, false);
        out.push_kv_u64("gtt_used_bytes", dev.gtt_used_bytes, false);
        out.push_kv_bool("is_exclusive", dev.is_exclusive);
        out.push_kv_bool("is_hotplug", dev.is_hotplug);
        out.push_kv_bool("has_kfd", dev.has_kfd);
        out.push('}');
    }
    out.push(']');
    debug_assert!(accelerators.iter().all(|dev| !dev.id.is_empty()));
    debug_assert!(accelerators.iter().all(|dev| !dev.vendor.is_empty()));
}

fn render_io_and_encoders(out: &mut JsonBuffer, inv: &super::super::HostAcceleratorInventory) {
    out.push_str(",\"interconnects\":[");
    for (idx, link) in inv.interconnects.iter().enumerate() {
        if idx > 0 {
            out.push(',');
        }
        out.push('{');
        out.push_kv_str(JsonKey("name"), &link.name, true);
        out.push_kv_str(JsonKey("kind"), link.kind.as_str(), false);
        out.push_kv_u64("mtu", u64::from(link.mtu), false);
        out.push_kv_str(JsonKey("operstate"), &link.operstate, false);
        out.push_kv_bool("is_up", link.is_up);
        out.push('}');
    }
    out.push(']');

    out.push_str(",\"display_outputs\":[");
    for (idx, disp) in inv.display_outputs.iter().enumerate() {
        if idx > 0 {
            out.push(',');
        }
        out.push('{');
        out.push_kv_str(JsonKey("connector"), &disp.connector, true);
        out.push_kv_str(JsonKey("status"), &disp.status, false);
        out.push_kv_bool("is_connected", disp.is_connected);
        out.push('}');
    }
    out.push(']');

    out.push_str(",\"hardware_encoders\":[");
    for (idx, enc) in inv.hardware_encoders.iter().enumerate() {
        if idx > 0 {
            out.push(',');
        }
        out.push('{');
        out.push_kv_str(JsonKey("kind"), enc.kind.as_str(), true);
        out.push_kv_str(JsonKey("device_path"), &enc.device_path, false);
        out.push_kv_str(JsonKey("label"), &enc.label, false);
        out.push('}');
    }
    out.push_str("],\"free_storage_mib\":");
    out.push_str(&inv.free_storage_mib.to_string());
    out.push_kv_bool("cgroup_v2_delegated", inv.cgroup_v2_delegated);
    out.push('}');
    debug_assert!(!inv.schema.is_empty());
    debug_assert!(!inv.host_id.is_empty());
}

/// Render a deterministic canonical JSON representation of
/// [`super::super::HostAcceleratorInventory`].
#[must_use]
pub(crate) fn render_inventory_json(inv: &super::super::HostAcceleratorInventory) -> String {
    let mut out = JsonBuffer::with_capacity(1_024);
    out.push('{');
    out.push_kv_str(JsonKey("schema"), &inv.schema, true);
    out.push_kv_str(JsonKey("host_id"), &inv.host_id, false);
    out.push_kv_u64("observed_at", inv.observed_at, false);
    render_cpu_and_memory(&mut out, inv);
    render_accelerators(&mut out, &inv.accelerators);
    render_io_and_encoders(&mut out, inv);
    out.into_string()
}

pub(crate) struct JsonKey<'a>(pub(crate) &'a str);

pub(crate) struct JsonBuffer {
    inner: String,
}

impl JsonBuffer {
    pub(crate) fn with_capacity(capacity_bytes: usize) -> Self {
        Self {
            inner: String::with_capacity(capacity_bytes),
        }
    }

    pub(crate) fn push(&mut self, ch: char) {
        self.inner.push(ch);
    }

    pub(crate) fn push_str(&mut self, s: &str) {
        self.inner.push_str(s);
    }

    pub(crate) fn push_u64(&mut self, value: u64) {
        match std::fmt::Write::write_fmt(&mut self.inner, format_args!("{value}")) {
            Ok(()) | Err(std::fmt::Error) => {}
        }
    }

    pub(crate) fn into_string(self) -> String {
        self.inner
    }

    pub(crate) fn push_escaped(&mut self, raw: &str) {
        for ch in raw.chars() {
            match ch {
                '\\' => self.inner.push_str("\\\\"),
                '"' => self.inner.push_str("\\\""),
                '\n' => self.inner.push_str("\\n"),
                '\r' => self.inner.push_str("\\r"),
                '\t' => self.inner.push_str("\\t"),
                c if c.is_control() => {
                    self.inner.push_str(&format!("\\u{:04x}", u32::from(c)));
                }
                other => self.inner.push(other),
            }
        }
    }

    pub(crate) fn push_kv_str(&mut self, key: JsonKey<'_>, value: &str, is_first: bool) {
        if !is_first {
            self.inner.push(',');
        }
        self.inner.push('"');
        self.push_escaped(key.0);
        self.inner.push_str("\":\"");
        self.push_escaped(value);
        self.inner.push('"');
    }

    pub(crate) fn push_kv_opt_str(&mut self, key: &str, value: Option<&str>, is_first: bool) {
        if !is_first {
            self.inner.push(',');
        }
        self.inner.push('"');
        self.push_escaped(key);
        self.inner.push_str("\":");
        match value {
            Some(v) => {
                self.inner.push('"');
                self.push_escaped(v);
                self.inner.push('"');
            }
            None => self.inner.push_str("null"),
        }
    }

    pub(crate) fn push_kv_u64(&mut self, key: &str, value: u64, is_first: bool) {
        if !is_first {
            self.inner.push(',');
        }
        self.inner.push('"');
        self.push_escaped(key);
        self.inner.push_str("\":");
        self.inner.push_str(&value.to_string());
    }

    pub(crate) fn push_kv_opt_u64(&mut self, key: &str, value: Option<u64>, is_first: bool) {
        if !is_first {
            self.inner.push(',');
        }
        self.inner.push('"');
        self.push_escaped(key);
        self.inner.push_str("\":");
        match value {
            Some(v) => {
                self.inner.push_str(&v.to_string());
            }
            None => self.inner.push_str("null"),
        }
    }

    pub(crate) fn push_kv_bool(&mut self, key: &str, value: bool) {
        self.inner.push(',');
        self.inner.push('"');
        self.push_escaped(key);
        self.inner.push_str("\":");
        self.inner.push_str(if value { "true" } else { "false" });
    }
}
