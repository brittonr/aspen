use super::*;

/// Registers the complete sandbox primitive table, in a fixed order.
pub(super) fn register_sandbox(
    engine: &mut Engine,
    meter: &Meter,
    expected_operation: &str,
    allowed_hostcalls: &[String],
) {
    register_metering_primitives(engine, meter, expected_operation, allowed_hostcalls);
    register_string_primitives(engine, meter);
    register_value_primitives(engine, meter);
    register_kamacite_v2_primitives(engine, meter);
}

/// Fuel ticks, closure charges, and the admitted hostcall.
pub(super) fn register_metering_primitives(
    engine: &mut Engine,
    meter: &Meter,
    expected_operation: &str,
    allowed_hostcalls: &[String],
) {
    let tick = meter.clone();
    engine.register_fn(FUEL_TICK, move || -> SteelResult<bool> {
        tick.charge(ResourceCharge { fuel: 1, bytes: 0 }).map(|()| true)
    });

    let closure = meter.clone();
    engine.register_fn(CLOSURE, move |bytes: isize, value: SteelValue| -> SteelResult<SteelValue> {
        closure.charge_allocation(1, u64::try_from(bytes).ok())?;
        Ok(value)
    });

    let hostcall = meter.clone();
    debug_assert!(!expected_operation.is_empty());
    debug_assert!(!FUEL_TICK.is_empty());
    let expected_operation = expected_operation.to_string();
    let allowed_hostcalls = allowed_hostcalls.to_vec();
    engine.register_fn(PRIM_HOSTCALL, move |operation: String, envelope: String| -> SteelResult<String> {
        hostcall.admit_hostcall()?;
        let response = if operation == expected_operation && allowed_hostcalls.contains(&operation) {
            format!("<steel-hostcall-response \"pass\" \"{}\">", escape_steel_string(&envelope))
        } else {
            format!("<steel-hostcall-response \"deny\" \"{}\">", escape_steel_string(&operation))
        };
        hostcall.charge_string(response.len())?;
        Ok(response)
    });
}

pub(super) fn register_string_primitives(engine: &mut Engine, meter: &Meter) {
    debug_assert!(!PRIM_STRING_APPEND.is_empty());
    debug_assert!(!PRIM_SUBSTRING.is_empty());
    let append = meter.clone();
    engine.register_fn(PRIM_STRING_APPEND, move |left: String, right: String| -> SteelResult<String> {
        append.charge_string(left.len().saturating_add(right.len()))?;
        Ok(left + &right)
    });
    let length = meter.clone();
    engine.register_fn(PRIM_STRING_LENGTH, move |text: String| -> SteelResult<isize> {
        length.charge_scalar()?;
        isize::try_from(text.chars().count()).map_err(|_| integer_overflow())
    });
    let slice = meter.clone();
    engine.register_fn(PRIM_SUBSTRING, move |text: String, start: isize, end: isize| -> SteelResult<String> {
        let (Ok(start), Ok(end)) = (usize::try_from(start), usize::try_from(end)) else {
            return Err(sandbox_error("substring bounds must be non-negative"));
        };
        if start > end || end > text.chars().count() {
            return Err(sandbox_error("substring bounds are outside the string"));
        }
        let result = text.chars().skip(start).take(end.saturating_sub(start)).collect::<String>();
        slice.charge_string(result.len())?;
        Ok(result)
    });
    let same_text = meter.clone();
    engine.register_fn(PRIM_STRING_EQUAL, move |left: String, right: String| -> SteelResult<bool> {
        same_text.charge_scalar()?;
        Ok(left == right)
    });
}

pub(super) fn register_value_primitives(engine: &mut Engine, meter: &Meter) {
    debug_assert!(!PRIM_EQUAL.is_empty());
    debug_assert!(!PRIM_LESS.is_empty());
    let equal = meter.clone();
    engine.register_fn(PRIM_EQUAL, move |left: SteelValue, right: SteelValue| -> SteelResult<bool> {
        equal.charge_scalar()?;
        Ok(left == right)
    });
    let negate = meter.clone();
    engine.register_fn(PRIM_NOT, move |value: SteelValue| -> SteelResult<bool> {
        negate.charge_scalar()?;
        Ok(matches!(value, SteelValue::BoolV(false)))
    });
    register_integer(engine, meter, PRIM_ADD, isize::checked_add);
    register_integer(engine, meter, PRIM_SUBTRACT, isize::checked_sub);
    register_integer(engine, meter, PRIM_MULTIPLY, isize::checked_mul);
    let equal_integer = meter.clone();
    engine.register_fn(PRIM_INTEGER_EQUAL, move |left: isize, right: isize| -> SteelResult<bool> {
        equal_integer.charge_scalar()?;
        Ok(left == right)
    });
    let less = meter.clone();
    engine.register_fn(PRIM_LESS, move |left: isize, right: isize| -> SteelResult<bool> {
        less.charge_scalar()?;
        Ok(left < right)
    });
}

pub(super) fn register_integer(
    engine: &mut Engine,
    meter: &Meter,
    name: &'static str,
    operation: fn(isize, isize) -> Option<isize>,
) {
    let meter = meter.clone();
    engine.register_fn(name, move |left: isize, right: isize| -> SteelResult<isize> {
        meter.charge_scalar()?;
        operation(left, right).ok_or_else(integer_overflow)
    });
}

/// Metered `molten-preserves-core::kamacite_v2` primitives exposed to reviewed Steel actors.
// r[impl molten.preserves.steel_rust_nickel_blake3_parity]
pub(super) fn register_kamacite_v2_primitives(engine: &mut Engine, meter: &Meter) {
    debug_assert!(!PRIM_KAMACITE_SEAL_V2_HEX.is_empty());
    debug_assert!(!PRIM_KAMACITE_VERIFY_V2_SCHEMA.is_empty());
    let seal_meter = meter.clone();
    engine.register_fn(
        PRIM_KAMACITE_SEAL_V2_HEX,
        move |schema_id: String, domain_tag: String, preserves_text: String| -> SteelResult<String> {
            let io_val = crate::codec::parse_text(&preserves_text)
                .map_err(|error| sandbox_error(format!("invalid Preserves text: {error}")))?;
            let packed = crate::codec::packed_from_iovalue(&io_val)
                .map_err(|error| sandbox_error(format!("pack Preserves value failed: {error}")))?;
            let envelope = molten_preserves_core::kamacite_v2::VeinEnvelope::seal(
                molten_preserves_core::kamacite_v2::EnvelopeScope {
                    schema_id: &schema_id,
                    domain_tag: &domain_tag,
                },
                packed,
            )
            .map_err(|error| sandbox_error(format!("vein_envelope seal failed: {error}")))?;
            let hex_wire = encode_lowercase_hex(envelope.canonical_bytes());
            seal_meter.charge_string(hex_wire.len())?;
            Ok(hex_wire)
        },
    );

    let env_digest_meter = meter.clone();
    engine.register_fn(PRIM_KAMACITE_ENVELOPE_DIGEST_V2, move |envelope_hex: String| -> SteelResult<String> {
        let bytes = decode_strict_lowercase_hex(&envelope_hex)?;
        let envelope = molten_preserves_core::kamacite_v2::VeinEnvelope::decode_canonical(
            &bytes,
            &molten_preserves_core::kamacite_v2::VeinEnvelope::default_limits(),
        )
        .map_err(|error| sandbox_error(format!("vein_envelope decode failed: {error}")))?;
        let digest = envelope.envelope_digest().as_hex().to_owned();
        env_digest_meter.charge_string(digest.len())?;
        Ok(digest)
    });

    let payload_digest_meter = meter.clone();
    engine.register_fn(PRIM_KAMACITE_PAYLOAD_DIGEST_V2, move |envelope_hex: String| -> SteelResult<String> {
        let bytes = decode_strict_lowercase_hex(&envelope_hex)?;
        let envelope = molten_preserves_core::kamacite_v2::VeinEnvelope::decode_canonical(
            &bytes,
            &molten_preserves_core::kamacite_v2::VeinEnvelope::default_limits(),
        )
        .map_err(|error| sandbox_error(format!("vein_envelope decode failed: {error}")))?;
        let digest = envelope.payload_digest().as_hex().to_owned();
        payload_digest_meter.charge_string(digest.len())?;
        Ok(digest)
    });

    let verify_meter = meter.clone();
    engine.register_fn(
        PRIM_KAMACITE_VERIFY_V2_SCHEMA,
        move |envelope_hex: String, expected_schema: String, expected_domain: String| -> SteelResult<bool> {
            verify_meter.charge_scalar()?;
            let bytes = decode_strict_lowercase_hex(&envelope_hex)?;
            molten_preserves_core::kamacite_v2::VeinEnvelope::decode_canonical_for_schema(
                &bytes,
                molten_preserves_core::kamacite_v2::EnvelopeScope {
                    schema_id: &expected_schema,
                    domain_tag: &expected_domain,
                },
                &molten_preserves_core::kamacite_v2::VeinEnvelope::default_limits(),
            )
            .map_err(|error| sandbox_error(format!("vein_envelope verify failed: {error}")))?;
            Ok(true)
        },
    );
}

fn encode_lowercase_hex(bytes: &[u8]) -> String {
    const DIGITS: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len().saturating_mul(2));
    for &byte in bytes {
        out.push(DIGITS[usize::from(byte >> 4)] as char);
        out.push(DIGITS[usize::from(byte & 0x0f)] as char);
    }
    out
}

fn decode_strict_lowercase_hex(raw: &str) -> SteelResult<Vec<u8>> {
    let bytes = raw.as_bytes();
    if bytes.is_empty() || !bytes.len().is_multiple_of(2) {
        return Err(sandbox_error("expected non-empty even-length lowercase hex wire bytes"));
    }
    let mut out = Vec::with_capacity(bytes.len() / 2);
    for pair in bytes.chunks_exact(2) {
        let hi = decode_lowercase_nibble(pair[0])?;
        let lo = decode_lowercase_nibble(pair[1])?;
        out.push((hi << 4) | lo);
    }
    Ok(out)
}

fn decode_lowercase_nibble(byte: u8) -> SteelResult<u8> {
    match byte {
        b'0'..=b'9' => Ok(byte.saturating_sub(b'0')),
        b'a'..=b'f' => Ok(byte.saturating_sub(b'a').saturating_add(10)),
        _ => Err(sandbox_error("non-canonical hex character (lowercase 0-9a-f required)")),
    }
}

pub(super) fn finish_value(input: FinishInput<'_>) -> Result<PreservesValue> {
    let output_value = string(&input.execution.output_text);
    let input_ref = canonical_hash(input.actor_input)?;
    let output_ref = canonical_hash(&output_value)?;
    let hostcalls = vec![input.operation.to_string()];
    debug_assert!(input.execution.fuel_remaining <= STEEL_FUEL_LIMIT);
    debug_assert!(input.execution.hostcall_count <= STEEL_MAX_HOSTCALLS);

    Ok(receipt_value(RunReceipt {
        actor_id: input.actor_id,
        source_ref: input.source_ref,
        callable: input.callable,
        operation: input.operation,
        input_ref: &input_ref,
        output_ref: &output_ref,
        hostcalls: &hostcalls,
        resource_limits: ResourceReceipt {
            fuel_budget: STEEL_FUEL_LIMIT,
            fuel_remaining: input.execution.fuel_remaining,
            source_bytes: input.source_bytes,
            input_bytes: input.input_text.len() as u64,
            output_bytes: input.execution.output_text.len() as u64,
            hostcall_budget: STEEL_MAX_HOSTCALLS,
            hostcall_count: input.execution.hostcall_count,
        },
    }))
}

pub(super) fn escape_steel_string(input: &str) -> String {
    let mut escaped = String::with_capacity(input.len());
    for character in input.chars() {
        match character {
            '\\' => escaped.push_str("\\\\"),
            '"' => escaped.push_str("\\\""),
            '\n' => escaped.push_str("\\n"),
            '\r' => escaped.push_str("\\r"),
            '\t' => escaped.push_str("\\t"),
            other => escaped.push(other),
        }
    }
    escaped
}
