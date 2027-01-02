//! Deterministic, zero-external-dependency canonical text codec for [`FlightCapsule`].
//!
//! Used by live flight-recorder capture (`trace capture`) and offline empty-root time-travel
//! debugging (`trace debug`) to persist and reload capsules faithfully with hex-encoded binary
//! state and effect payloads.
// r[impl molten.runtime_spine.causal_index_and_live_capsule_capture]
// r[impl molten.operator_workflow.live_tui_and_time_travel_debugger]

const CAPSULE_CODEC_HEADER: &str = "aspen.flight-capsule-codec.v1";
const HEX_LOWER: &[u8; 16] = b"0123456789abcdef";

/// Encode a [`FlightCapsule`] into a deterministic line-oriented text format.
#[must_use]
pub fn encode_capsule_text(capsule: &molten_core::fabric_observability::FlightCapsule) -> String {
    let mut out = RecordBuffer(String::with_capacity(512));
    out.push_line(&[CAPSULE_CODEC_HEADER]);
    out.push_line(&[
        "META",
        &capsule.schema,
        &capsule.capsule_id,
        capsule.kind.as_str(),
        &capsule.capture_grant_generation.to_string(),
        &capsule.eviction_watermark.evicted_turn_count.to_string(),
        &capsule.eviction_watermark.earliest_retained_turn_index.to_string(),
        &capsule.closure.starting_state_root,
        bool_flag(capsule.closure.is_closure_complete),
    ]);
    for r in &capsule.closure.artifact_refs {
        out.push_line(&["CLOSURE_ARTIFACT", r]);
    }
    for r in &capsule.closure.schema_refs {
        out.push_line(&["CLOSURE_SCHEMA", r]);
    }
    for r in &capsule.closure.policy_refs {
        out.push_line(&["CLOSURE_POLICY", r]);
    }
    for (k, v) in &capsule.closure.starting_state_entries {
        out.push_line(&["START_STATE", &encode_hex(k.as_bytes()), &encode_hex(v)]);
    }
    let mut idx_buf = String::with_capacity(24);
    let mut gen_buf = String::with_capacity(24);
    for turn in &capsule.turns {
        let inc = turn.actor_incarnation_id.as_deref().unwrap_or("-");
        let actor_gen = turn.actor_generation.map_or("-", |g| write_u64(&mut gen_buf, g));
        let parent = turn.causal_parent_ref.as_deref().unwrap_or("-");
        out.push_line(&[
            "TURN",
            write_u64(&mut idx_buf, turn.turn_index),
            &turn.turn_ref,
            &encode_hex(turn.actor.as_bytes()),
            inc,
            actor_gen,
            &encode_hex(turn.cause_kind.as_bytes()),
            parent,
            &turn.before_state_root,
            &turn.after_state_root,
        ]);
        for (k, v) in &turn.state_entries_after {
            out.push_line(&["TURN_STATE", &encode_hex(k.as_bytes()), &encode_hex(v)]);
        }
        for eff in &turn.effects {
            out.push_line(&[
                "EFFECT",
                write_u64(&mut idx_buf, eff.sequence),
                &encode_hex(eff.effect_kind.as_bytes()),
                &encode_hex(&eff.input_bytes),
                &encode_hex(&eff.output_bytes),
                bool_flag(eff.is_redacted),
                bool_flag(eff.is_non_exportable),
            ]);
        }
    }
    debug_assert!(out.0.starts_with(CAPSULE_CODEC_HEADER));
    debug_assert!(out.0.ends_with('\n'));
    out.0
}

fn write_u64(buf: &mut String, val: u64) -> &str {
    buf.clear();
    if core::fmt::Write::write_fmt(buf, format_args!("{val}")).is_err() {
        buf.push('0');
    }
    buf.as_str()
}

fn codec_err(msg: &str) -> super::FlightRecorderError {
    super::FlightRecorderError::Codec(String::from(msg))
}

struct RecordBuffer(String);

impl RecordBuffer {
    fn push_line(&mut self, fields: &[&str]) {
        for (idx, field) in fields.iter().enumerate() {
            if idx > 0 {
                self.0.push('|');
            }
            self.0.push_str(field);
        }
        self.0.push('\n');
    }
}

const fn bool_flag(flag: bool) -> &'static str {
    if flag { "1" } else { "0" }
}

/// Decode a [`FlightCapsule`] from canonical text produced by [`encode_capsule_text`].
///
/// # Errors
/// Returns [`FlightRecorderError::Codec`] if the header, fields, or hex payloads are malformed.
pub fn decode_capsule_text(
    raw: &str,
) -> Result<molten_core::fabric_observability::FlightCapsule, super::FlightRecorderError> {
    let mut lines = raw.lines();
    let header = lines.next().ok_or_else(|| codec_err("missing codec header"))?;
    if header != CAPSULE_CODEC_HEADER {
        return Err(super::FlightRecorderError::Codec(format!("unexpected capsule header `{header}`")));
    }
    let meta = lines.next().ok_or_else(|| codec_err("missing META record"))?;
    let mut capsule = parse_meta_line(meta)?;

    for line in lines.filter(|line| !line.is_empty()) {
        decode_capsule_line(&mut capsule, line)?;
    }
    Ok(capsule)
}

fn decode_capsule_line(
    capsule: &mut molten_core::fabric_observability::FlightCapsule,
    line: &str,
) -> Result<(), super::FlightRecorderError> {
    let mut parts = line.split('|');
    let tag = parts.next().unwrap_or("");
    match tag {
        "CLOSURE_ARTIFACT" => capsule.closure.artifact_refs.push(req_field(&mut parts, "artifact")?.to_string()),
        "CLOSURE_SCHEMA" => capsule.closure.schema_refs.push(req_field(&mut parts, "schema")?.to_string()),
        "CLOSURE_POLICY" => capsule.closure.policy_refs.push(req_field(&mut parts, "policy")?.to_string()),
        "START_STATE" => {
            let (k, v) = parse_state_kv(&mut parts)?;
            capsule.closure.starting_state_entries.insert(k, v);
        }
        "TURN" => capsule.turns.push(parse_turn_line(&mut parts)?),
        "TURN_STATE" => {
            let (k, v) = parse_state_kv(&mut parts)?;
            let turn = capsule.turns.last_mut().ok_or_else(|| codec_err("TURN_STATE before TURN"))?;
            turn.state_entries_after.insert(k, v);
        }
        "EFFECT" => {
            let eff = parse_effect_line(&mut parts)?;
            let turn = capsule.turns.last_mut().ok_or_else(|| codec_err("EFFECT before TURN"))?;
            turn.effects.push(eff);
        }
        other => return Err(super::FlightRecorderError::Codec(format!("unknown capsule record tag `{other}`"))),
    }
    debug_assert!(!tag.is_empty());
    debug_assert!(!line.is_empty());
    Ok(())
}

fn parse_meta_line(line: &str) -> Result<molten_core::fabric_observability::FlightCapsule, super::FlightRecorderError> {
    let mut parts = line.split('|');
    if parts.next() != Some("META") {
        return Err(super::FlightRecorderError::Codec(String::from("expected META line")));
    }
    let schema = req_field(&mut parts, "schema")?.to_string();
    let capsule_id = req_field(&mut parts, "capsule_id")?.to_string();
    let kind = match req_field(&mut parts, "kind")? {
        "diagnostic-redacted" => molten_core::fabric_observability::CapsuleKind::DiagnosticRedacted,
        "replay-complete" => molten_core::fabric_observability::CapsuleKind::ReplayComplete,
        other => return Err(super::FlightRecorderError::Codec(format!("unknown capsule kind `{other}`"))),
    };
    let capture_grant_generation = parse_u64(req_field(&mut parts, "capture_grant_generation")?)?;
    let evicted_turn_count = parse_u64(req_field(&mut parts, "evicted_turn_count")?)?;
    let earliest_retained_turn_index = parse_u64(req_field(&mut parts, "earliest_retained_turn_index")?)?;
    let starting_state_root = req_field(&mut parts, "starting_state_root")?.to_string();
    let is_closure_complete = parse_flag(req_field(&mut parts, "is_closure_complete")?)?;
    debug_assert!(line.starts_with("META|"));
    debug_assert!(parts.next().is_none());
    Ok(molten_core::fabric_observability::FlightCapsule {
        schema,
        capsule_id,
        kind,
        capture_grant_generation,
        eviction_watermark: molten_core::fabric_observability::EvictionWatermark {
            evicted_turn_count,
            earliest_retained_turn_index,
        },
        closure: molten_core::fabric_observability::CapsuleClosure {
            starting_state_root,
            starting_state_entries: std::collections::BTreeMap::new(),
            artifact_refs: Vec::new(),
            schema_refs: Vec::new(),
            policy_refs: Vec::new(),
            is_closure_complete,
        },
        turns: Vec::new(),
    })
}

fn parse_turn_line(
    parts: &mut core::str::Split<'_, char>,
) -> Result<molten_core::fabric_observability::CapsuleTurnRecord, super::FlightRecorderError> {
    let turn_index = parse_u64(req_field(parts, "turn_index")?)?;
    let turn_ref = req_field(parts, "turn_ref")?.to_string();
    let actor = decode_hex_utf8(req_field(parts, "actor")?)?;
    let inc_raw = req_field(parts, "actor_incarnation_id")?;
    let actor_incarnation_id = (inc_raw != "-").then(|| inc_raw.to_string());
    let gen_raw = req_field(parts, "actor_generation")?;
    let actor_generation = (gen_raw != "-").then(|| parse_u64(gen_raw)).transpose()?;
    let cause_kind = decode_hex_utf8(req_field(parts, "cause_kind")?)?;
    let parent_raw = req_field(parts, "causal_parent_ref")?;
    let causal_parent_ref = (parent_raw != "-").then(|| parent_raw.to_string());
    let before_state_root = req_field(parts, "before_state_root")?.to_string();
    let after_state_root = req_field(parts, "after_state_root")?.to_string();
    debug_assert_eq!(actor_incarnation_id.is_some(), inc_raw != "-");
    debug_assert_eq!(causal_parent_ref.is_some(), parent_raw != "-");
    Ok(molten_core::fabric_observability::CapsuleTurnRecord {
        turn_index,
        turn_ref,
        actor,
        actor_incarnation_id,
        actor_generation,
        cause_kind,
        causal_parent_ref,
        before_state_root,
        after_state_root,
        state_entries_after: std::collections::BTreeMap::new(),
        effects: Vec::new(),
    })
}

fn parse_effect_line(
    parts: &mut core::str::Split<'_, char>,
) -> Result<molten_core::fabric_observability::CapsuleEffectRecord, super::FlightRecorderError> {
    Ok(molten_core::fabric_observability::CapsuleEffectRecord {
        sequence: parse_u64(req_field(parts, "sequence")?)?,
        effect_kind: decode_hex_utf8(req_field(parts, "effect_kind")?)?,
        input_bytes: decode_hex(req_field(parts, "input_bytes")?)?,
        output_bytes: decode_hex(req_field(parts, "output_bytes")?)?,
        is_redacted: parse_flag(req_field(parts, "is_redacted")?)?,
        is_non_exportable: parse_flag(req_field(parts, "is_non_exportable")?)?,
    })
}

fn parse_state_kv(parts: &mut core::str::Split<'_, char>) -> Result<(String, Vec<u8>), super::FlightRecorderError> {
    let key = decode_hex_utf8(req_field(parts, "state_key")?)?;
    let val = decode_hex(req_field(parts, "state_value")?)?;
    Ok((key, val))
}

fn req_field<'a>(
    parts: &mut core::str::Split<'a, char>,
    name: &'static str,
) -> Result<&'a str, super::FlightRecorderError> {
    parts.next().ok_or_else(|| super::FlightRecorderError::Codec(format!("missing field `{name}`")))
}

fn parse_u64(raw: &str) -> Result<u64, super::FlightRecorderError> {
    raw.parse::<u64>().map_err(|_| super::FlightRecorderError::Codec(format!("invalid u64 `{raw}`")))
}

fn parse_flag(raw: &str) -> Result<bool, super::FlightRecorderError> {
    match raw {
        "0" => Ok(false),
        "1" => Ok(true),
        other => Err(super::FlightRecorderError::Codec(format!("invalid bool flag `{other}`"))),
    }
}

fn encode_hex(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len().saturating_mul(2));
    bytes.iter().for_each(|&b| {
        out.push(char::from(HEX_LOWER[usize::from(b >> 4)]));
        out.push(char::from(HEX_LOWER[usize::from(b & 0x0f)]));
    });
    out
}

fn decode_hex(hex: &str) -> Result<Vec<u8>, super::FlightRecorderError> {
    let raw = hex.as_bytes();
    if !raw.len().is_multiple_of(2) {
        return Err(super::FlightRecorderError::Codec(String::from("odd hex length")));
    }
    let out: Option<Vec<u8>> = raw
        .chunks_exact(2)
        .map(|p| core::str::from_utf8(p).ok().and_then(|s| u8::from_str_radix(s, 16).ok()))
        .collect();
    out.ok_or_else(|| super::FlightRecorderError::Codec(String::from("non-hex nibble")))
}

fn decode_hex_utf8(hex: &str) -> Result<String, super::FlightRecorderError> {
    let bytes = decode_hex(hex)?;
    String::from_utf8(bytes).map_err(|e| super::FlightRecorderError::Codec(format!("invalid UTF-8 hex payload: {e}")))
}
