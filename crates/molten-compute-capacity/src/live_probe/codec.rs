//! Canonical JSON and Preserves serialization for [`super::HostAcceleratorInventory`].

use super::AcceleratorDevice;
use super::AcceleratorKind;
use super::CpuCoreBank;
use super::CpuCoreKind;
use super::CpuTopology;
use super::DisplayOutput;
use super::HardwareEncoder;
use super::HardwareEncoderKind;
use super::HostAcceleratorInventory;
use super::InterconnectKind;
use super::InterconnectLink;
use super::MemoryInventory;

const INVENTORY_RECORD: &str = "compute-host-inventory-v1";
const CPU_RECORD: &str = "compute-cpu-topology-v1";
const CPU_BANK_RECORD: &str = "compute-cpu-bank-v1";
const MEMORY_RECORD: &str = "compute-memory-inventory-v1";
const ACCEL_RECORD: &str = "compute-accelerator-v1";
const LINK_RECORD: &str = "compute-interconnect-v1";
const DISPLAY_RECORD: &str = "compute-display-output-v1";
const ENCODER_RECORD: &str = "compute-hardware-encoder-v1";

type Result<T, E = molten_node_host::error::Failure> = std::result::Result<T, E>;
type Field = preserves::Value<preserves::IOValue>;

fn invalid(msg: impl Into<String>) -> molten_node_host::error::Failure {
    molten_node_host::error::Failure::invalid_harness(msg)
}

pub(super) fn encode_preserves(inv: &HostAcceleratorInventory) -> Result<crate::canonical::Record> {
    let value = molten_preserves_shell::record(INVENTORY_RECORD, vec![
        molten_preserves_shell::string(&inv.schema),
        molten_preserves_shell::string(&inv.host_id),
        molten_preserves_shell::u64_value(inv.observed_at),
        encode_cpu(&inv.cpu),
        encode_memory(&inv.memory),
        molten_preserves_shell::sequence(inv.accelerators.iter().map(encode_accel).collect()),
        molten_preserves_shell::sequence(inv.interconnects.iter().map(encode_link).collect()),
        molten_preserves_shell::sequence(inv.display_outputs.iter().map(encode_display).collect()),
        molten_preserves_shell::sequence(inv.hardware_encoders.iter().map(encode_encoder).collect()),
    ]);
    let reference = molten_preserves_shell::canonical_hash(&value)?;
    Ok(crate::canonical::Record { value, reference })
}

pub(super) fn decode_preserves(value: &preserves::IOValue) -> Result<HostAcceleratorInventory> {
    let f = molten_preserves_shell::simple_record_fields(value.as_ref().into(), INVENTORY_RECORD, 9)?;
    Ok(HostAcceleratorInventory {
        schema: text(&f[0], "inventory schema")?,
        host_id: text(&f[1], "host_id")?,
        observed_at: num_u64(&f[2], "observed_at")?,
        cpu: decode_cpu(&f[3])?,
        memory: decode_memory(&f[4])?,
        accelerators: seq(&f[5], "accelerators", decode_accel)?,
        interconnects: seq(&f[6], "interconnects", decode_link)?,
        display_outputs: seq(&f[7], "display_outputs", decode_display)?,
        hardware_encoders: seq(&f[8], "hardware_encoders", decode_encoder)?,
    })
}

fn encode_cpu(cpu: &CpuTopology) -> preserves::IOValue {
    molten_preserves_shell::record(CPU_RECORD, vec![
        molten_preserves_shell::string(&cpu.architecture),
        molten_preserves_shell::u64_value(u64::from(cpu.logical_cores)),
        molten_preserves_shell::u64_value(u64::from(cpu.physical_cores)),
        molten_preserves_shell::string(&cpu.model_name),
        molten_preserves_shell::sequence(cpu.banks.iter().map(encode_bank).collect()),
        molten_preserves_shell::bool_value(cpu.has_amx),
    ])
}

fn decode_cpu(value: &Field) -> Result<CpuTopology> {
    let f = molten_preserves_shell::simple_record_fields(value.into(), CPU_RECORD, 6)?;
    Ok(CpuTopology {
        architecture: text(&f[0], "architecture")?,
        logical_cores: num_u32(&f[1], "logical_cores")?,
        physical_cores: num_u32(&f[2], "physical_cores")?,
        model_name: text(&f[3], "model_name")?,
        banks: seq(&f[4], "banks", decode_bank)?,
        has_amx: boolean(&f[5], "has_amx")?,
    })
}

fn encode_bank(bank: &CpuCoreBank) -> preserves::IOValue {
    molten_preserves_shell::record(CPU_BANK_RECORD, vec![
        molten_preserves_shell::string(bank.kind.as_str()),
        opt_val(bank.cluster_id.map(u64::from), molten_preserves_shell::u64_value),
        molten_preserves_shell::sequence(
            bank.cpu_ids.iter().map(|&id| molten_preserves_shell::u64_value(u64::from(id))).collect(),
        ),
        opt_val(bank.max_freq_khz, molten_preserves_shell::u64_value),
        opt_val(bank.capacity.map(u64::from), molten_preserves_shell::u64_value),
    ])
}

fn decode_bank(value: &Field) -> Result<CpuCoreBank> {
    let f = molten_preserves_shell::simple_record_fields(value.into(), CPU_BANK_RECORD, 5)?;
    Ok(CpuCoreBank {
        kind: CpuCoreKind::parse(&text(&f[0], "bank kind")?).ok_or_else(|| invalid("unknown cpu core kind"))?,
        cluster_id: opt(&f[1], |v| num_u32(v, "cluster_id"))?,
        cpu_ids: seq_bounded(&f[2], "cpu_ids", super::snapshot::MAX_SCANNED_CPUS, |v| num_u32(v, "cpu_id"))?,
        max_freq_khz: opt(&f[3], |v| num_u64(v, "max_freq_khz"))?,
        capacity: opt(&f[4], |v| num_u32(v, "capacity"))?,
    })
}

fn encode_memory(mem: &MemoryInventory) -> preserves::IOValue {
    molten_preserves_shell::record(MEMORY_RECORD, vec![
        molten_preserves_shell::u64_value(mem.total_bytes),
        molten_preserves_shell::u64_value(mem.available_bytes),
        molten_preserves_shell::u64_value(mem.free_bytes),
        molten_preserves_shell::u64_value(mem.unified_gpu_total_bytes),
        molten_preserves_shell::u64_value(mem.unified_gpu_used_bytes),
        molten_preserves_shell::u64_value(mem.unified_gpu_headroom_bytes),
    ])
}

fn decode_memory(value: &Field) -> Result<MemoryInventory> {
    let f = molten_preserves_shell::simple_record_fields(value.into(), MEMORY_RECORD, 6)?;
    Ok(MemoryInventory {
        total_bytes: num_u64(&f[0], "total_bytes")?,
        available_bytes: num_u64(&f[1], "available_bytes")?,
        free_bytes: num_u64(&f[2], "free_bytes")?,
        unified_gpu_total_bytes: num_u64(&f[3], "unified_gpu_total_bytes")?,
        unified_gpu_used_bytes: num_u64(&f[4], "unified_gpu_used_bytes")?,
        unified_gpu_headroom_bytes: num_u64(&f[5], "unified_gpu_headroom_bytes")?,
    })
}

fn encode_accel(dev: &AcceleratorDevice) -> preserves::IOValue {
    molten_preserves_shell::record(ACCEL_RECORD, vec![
        molten_preserves_shell::string(&dev.id),
        molten_preserves_shell::string(dev.kind.as_str()),
        molten_preserves_shell::string(&dev.vendor),
        molten_preserves_shell::string(&dev.model),
        opt_val(dev.arch_target.as_deref(), molten_preserves_shell::string),
        molten_preserves_shell::string(&dev.device_path),
        opt_val(dev.render_node.as_deref(), molten_preserves_shell::string),
        molten_preserves_shell::u64_value(dev.vram_total_bytes),
        molten_preserves_shell::u64_value(dev.vram_used_bytes),
        molten_preserves_shell::u64_value(dev.gtt_total_bytes),
        molten_preserves_shell::u64_value(dev.gtt_used_bytes),
        molten_preserves_shell::bool_value(dev.is_exclusive),
        molten_preserves_shell::bool_value(dev.is_hotplug),
        molten_preserves_shell::bool_value(dev.has_kfd),
    ])
}

fn decode_accel(value: &Field) -> Result<AcceleratorDevice> {
    let f = molten_preserves_shell::simple_record_fields(value.into(), ACCEL_RECORD, 14)?;
    Ok(AcceleratorDevice {
        id: text(&f[0], "accel id")?,
        kind: AcceleratorKind::parse(&text(&f[1], "accel kind")?).ok_or_else(|| invalid("unknown accelerator kind"))?,
        vendor: text(&f[2], "vendor")?,
        model: text(&f[3], "model")?,
        arch_target: opt(&f[4], |v| text(v, "arch_target"))?,
        device_path: text(&f[5], "device_path")?,
        render_node: opt(&f[6], |v| text(v, "render_node"))?,
        vram_total_bytes: num_u64(&f[7], "vram_total_bytes")?,
        vram_used_bytes: num_u64(&f[8], "vram_used_bytes")?,
        gtt_total_bytes: num_u64(&f[9], "gtt_total_bytes")?,
        gtt_used_bytes: num_u64(&f[10], "gtt_used_bytes")?,
        is_exclusive: boolean(&f[11], "is_exclusive")?,
        is_hotplug: boolean(&f[12], "is_hotplug")?,
        has_kfd: boolean(&f[13], "has_kfd")?,
    })
}

fn encode_link(link: &InterconnectLink) -> preserves::IOValue {
    molten_preserves_shell::record(LINK_RECORD, vec![
        molten_preserves_shell::string(&link.name),
        molten_preserves_shell::string(link.kind.as_str()),
        molten_preserves_shell::u64_value(u64::from(link.mtu)),
        molten_preserves_shell::string(&link.operstate),
        molten_preserves_shell::bool_value(link.is_up),
    ])
}

fn decode_link(value: &Field) -> Result<InterconnectLink> {
    let f = molten_preserves_shell::simple_record_fields(value.into(), LINK_RECORD, 5)?;
    Ok(InterconnectLink {
        name: text(&f[0], "link name")?,
        kind: InterconnectKind::parse(&text(&f[1], "link kind")?)
            .ok_or_else(|| invalid("unknown interconnect kind"))?,
        mtu: num_u32(&f[2], "mtu")?,
        operstate: text(&f[3], "operstate")?,
        is_up: boolean(&f[4], "is_up")?,
    })
}

fn encode_display(disp: &DisplayOutput) -> preserves::IOValue {
    molten_preserves_shell::record(DISPLAY_RECORD, vec![
        molten_preserves_shell::string(&disp.connector),
        molten_preserves_shell::string(&disp.status),
        molten_preserves_shell::bool_value(disp.is_connected),
    ])
}

fn decode_display(value: &Field) -> Result<DisplayOutput> {
    let f = molten_preserves_shell::simple_record_fields(value.into(), DISPLAY_RECORD, 3)?;
    Ok(DisplayOutput {
        connector: text(&f[0], "connector")?,
        status: text(&f[1], "status")?,
        is_connected: boolean(&f[2], "is_connected")?,
    })
}

fn encode_encoder(enc: &HardwareEncoder) -> preserves::IOValue {
    molten_preserves_shell::record(ENCODER_RECORD, vec![
        molten_preserves_shell::string(enc.kind.as_str()),
        molten_preserves_shell::string(&enc.device_path),
        molten_preserves_shell::string(&enc.label),
    ])
}

fn decode_encoder(value: &Field) -> Result<HardwareEncoder> {
    let f = molten_preserves_shell::simple_record_fields(value.into(), ENCODER_RECORD, 3)?;
    Ok(HardwareEncoder {
        kind: HardwareEncoderKind::parse(&text(&f[0], "encoder kind")?)
            .ok_or_else(|| invalid("unknown hardware encoder kind"))?,
        device_path: text(&f[1], "device_path")?,
        label: text(&f[2], "label")?,
    })
}

fn text(v: &Field, name: &str) -> Result<String> {
    molten_preserves_shell::required_string_field(v, name)
}

fn num_u64(v: &Field, name: &str) -> Result<u64> {
    v.as_u64()
        .ok_or_else(|| invalid(format!("{name} must be u64")))?
        .map_err(|_| invalid(format!("{name} exceeds u64")))
}

fn num_u32(v: &Field, name: &str) -> Result<u32> {
    u32::try_from(num_u64(v, name)?).map_err(|_| invalid(format!("{name} exceeds u32")))
}

fn boolean(v: &Field, name: &str) -> Result<bool> {
    v.as_boolean().ok_or_else(|| invalid(format!("{name} must be boolean")))
}

fn opt<T>(v: &Field, parse: impl FnOnce(&Field) -> Result<T>) -> Result<Option<T>> {
    if v.collect_simple_record("none", Some(0)).is_some() {
        Ok(None)
    } else {
        let f = molten_preserves_shell::simple_record_fields(v.into(), "some", 1)?;
        parse(&f[0]).map(Some)
    }
}

fn opt_val<T>(value: Option<T>, encode: impl FnOnce(T) -> preserves::IOValue) -> preserves::IOValue {
    value.map_or_else(
        || molten_preserves_shell::record("none", vec![]),
        |v| molten_preserves_shell::record("some", vec![encode(v)]),
    )
}

fn seq<T>(v: &Field, name: &str, parse: impl Fn(&Field) -> Result<T>) -> Result<Vec<T>> {
    seq_bounded(v, name, molten_core::compute_capacity::MAX_ITEMS, parse)
}

fn seq_bounded<T>(v: &Field, name: &str, max_len: usize, parse: impl Fn(&Field) -> Result<T>) -> Result<Vec<T>> {
    let items = molten_preserves_shell::required_sequence_field(v, name)?;
    if items.len() > max_len {
        return Err(invalid(format!("{name} exceeds capacity bound")));
    }
    items.iter().map(parse).collect()
}

/// Render a deterministic canonical JSON representation of [`HostAcceleratorInventory`].
#[must_use]
pub(super) fn render_inventory_json(inv: &HostAcceleratorInventory) -> String {
    let mut out = JsonBuffer::with_capacity(1_024);
    out.push('{');
    out.push_kv_str("schema", &inv.schema, true);
    out.push_kv_str("host_id", &inv.host_id, false);
    out.push_kv_u64("observed_at", inv.observed_at, false);

    out.push_str(",\"cpu\":{");
    out.push_kv_str("architecture", &inv.cpu.architecture, true);
    out.push_kv_u64("logical_cores", u64::from(inv.cpu.logical_cores), false);
    out.push_kv_u64("physical_cores", u64::from(inv.cpu.physical_cores), false);
    out.push_kv_str("model_name", &inv.cpu.model_name, false);
    out.push_kv_bool("has_amx", inv.cpu.has_amx, false);
    out.push_str(",\"banks\":[");
    for (idx, bank) in inv.cpu.banks.iter().enumerate() {
        if idx > 0 {
            out.push(',');
        }
        out.push('{');
        out.push_kv_str("kind", bank.kind.as_str(), true);
        out.push_kv_opt_u64("cluster_id", bank.cluster_id.map(u64::from), false);
        out.push_kv_opt_u64("max_freq_khz", bank.max_freq_khz, false);
        out.push_kv_opt_u64("capacity", bank.capacity.map(u64::from), false);
        out.push_str(",\"cpu_ids\":[");
        for (cidx, &cid) in bank.cpu_ids.iter().enumerate() {
            if cidx > 0 {
                out.push(',');
            }
            out.push_str(&cid.to_string());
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

    out.push_str(",\"accelerators\":[");
    for (idx, dev) in inv.accelerators.iter().enumerate() {
        if idx > 0 {
            out.push(',');
        }
        out.push('{');
        out.push_kv_str("id", &dev.id, true);
        out.push_kv_str("kind", dev.kind.as_str(), false);
        out.push_kv_str("vendor", &dev.vendor, false);
        out.push_kv_str("model", &dev.model, false);
        out.push_kv_opt_str("arch_target", dev.arch_target.as_deref(), false);
        out.push_kv_str("device_path", &dev.device_path, false);
        out.push_kv_opt_str("render_node", dev.render_node.as_deref(), false);
        out.push_kv_u64("vram_total_bytes", dev.vram_total_bytes, false);
        out.push_kv_u64("vram_used_bytes", dev.vram_used_bytes, false);
        out.push_kv_u64("gtt_total_bytes", dev.gtt_total_bytes, false);
        out.push_kv_u64("gtt_used_bytes", dev.gtt_used_bytes, false);
        out.push_kv_bool("is_exclusive", dev.is_exclusive, false);
        out.push_kv_bool("is_hotplug", dev.is_hotplug, false);
        out.push_kv_bool("has_kfd", dev.has_kfd, false);
        out.push('}');
    }
    out.push(']');

    out.push_str(",\"interconnects\":[");
    for (idx, link) in inv.interconnects.iter().enumerate() {
        if idx > 0 {
            out.push(',');
        }
        out.push('{');
        out.push_kv_str("name", &link.name, true);
        out.push_kv_str("kind", link.kind.as_str(), false);
        out.push_kv_u64("mtu", u64::from(link.mtu), false);
        out.push_kv_str("operstate", &link.operstate, false);
        out.push_kv_bool("is_up", link.is_up, false);
        out.push('}');
    }
    out.push(']');

    out.push_str(",\"display_outputs\":[");
    for (idx, disp) in inv.display_outputs.iter().enumerate() {
        if idx > 0 {
            out.push(',');
        }
        out.push('{');
        out.push_kv_str("connector", &disp.connector, true);
        out.push_kv_str("status", &disp.status, false);
        out.push_kv_bool("is_connected", disp.is_connected, false);
        out.push('}');
    }
    out.push(']');

    out.push_str(",\"hardware_encoders\":[");
    for (idx, enc) in inv.hardware_encoders.iter().enumerate() {
        if idx > 0 {
            out.push(',');
        }
        out.push('{');
        out.push_kv_str("kind", enc.kind.as_str(), true);
        out.push_kv_str("device_path", &enc.device_path, false);
        out.push_kv_str("label", &enc.label, false);
        out.push('}');
    }
    out.push_str("]}");
    out.into_string()
}

pub(crate) struct JsonBuffer {
    inner: String,
}

impl JsonBuffer {
    pub(crate) fn with_capacity(capacity: usize) -> Self {
        Self {
            inner: String::with_capacity(capacity),
        }
    }

    pub(crate) fn push(&mut self, ch: char) {
        self.inner.push(ch);
    }

    pub(crate) fn push_str(&mut self, s: &str) {
        self.inner.push_str(s);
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

    pub(crate) fn push_kv_str(&mut self, key: &str, value: &str, is_first: bool) {
        if !is_first {
            self.inner.push(',');
        }
        self.inner.push('"');
        self.push_escaped(key);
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

    pub(crate) fn push_kv_bool(&mut self, key: &str, value: bool, is_first: bool) {
        if !is_first {
            self.inner.push(',');
        }
        self.inner.push('"');
        self.push_escaped(key);
        self.inner.push_str("\":");
        self.inner.push_str(if value { "true" } else { "false" });
    }
}
