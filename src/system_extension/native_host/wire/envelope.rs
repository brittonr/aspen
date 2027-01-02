use super::*;

const CALLBACK_ENVELOPE_RECORD: &str = "native-callback-envelope-v3";
const CALLBACK_OUTCOME_RECORD: &str = "native-callback-outcome-v3";
pub(super) const EFFECT_RECORD: &str = "native-callback-effect-v3";
pub(super) const PORT_TARGET_RECORD: &str = "native-callback-port-target-v2";
pub(super) const VALUE_RECORD: &str = "native-callback-value-v2";
pub(super) const NONE_RECORD: &str = "none";
pub(super) const SOME_RECORD: &str = "some";
const ENVELOPE_FIELD_COUNT: u64 = 19;
const OUTCOME_FIELD_COUNT: u64 = 6;
pub(super) const EFFECT_FIELD_COUNT: u64 = 9;
pub(super) const PORT_TARGET_FIELD_COUNT: u64 = 2;
pub(super) const VALUE_FIELD_COUNT: u64 = 2;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CallbackContext {
    pub manifest_ref: String,
    pub executable_ref: String,
    pub instance_id: String,
    pub extension_id: String,
    pub service_id: String,
    pub state_ref: Option<String>,
    pub policy_refs: Vec<String>,
    pub resource_ref: String,
    pub port_binding_refs: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CallbackInputs {
    pub payload: Option<GuestCallbackValue>,
    pub state: Option<GuestCallbackValue>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MaterializedEffectRequest {
    pub effect: TypedEffectRequest,
    pub request: GuestCallbackValue,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MaterializedCallbackOutcome {
    pub outputs: Vec<GuestCallbackValue>,
    pub effects: Vec<MaterializedEffectRequest>,
    pub state: Option<GuestCallbackValue>,
    pub checkpoint: Option<GuestCallbackValue>,
    pub health: HealthState,
}

impl MaterializedCallbackOutcome {
    pub fn project(&self) -> CallbackOutcome {
        CallbackOutcome {
            output_refs: self.outputs.iter().map(|value| value.value_ref.clone()).collect(),
            effects: self.effects.iter().map(|effect| effect.effect.clone()).collect(),
            state_ref: self.state.as_ref().map(|value| value.value_ref.clone()),
            checkpoint_ref: self.checkpoint.as_ref().map(|value| value.value_ref.clone()),
            health: self.health,
        }
    }

    pub fn values(&self) -> impl Iterator<Item = &GuestCallbackValue> {
        self.outputs
            .iter()
            .chain(self.effects.iter().map(|effect| &effect.request))
            .chain(self.state.iter())
            .chain(self.checkpoint.iter())
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CanonicalCallbackEnvelope {
    pub envelope_ref: String,
    pub invocation: CallbackInvocation,
    pub context: CallbackContext,
    pub inputs: CallbackInputs,
    pub value: preserves::IOValue,
    pub bytes: Vec<u8>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DecodedCallbackEnvelope {
    pub invocation: CallbackInvocation,
    pub context: CallbackContext,
    pub inputs: CallbackInputs,
}

// r[impl molten.system_extension.native_host.value_protocol]
// r[impl molten.system_extension.native_host.value_materialization]
pub fn canonical_callback_envelope(
    context: &CallbackContext,
    invocation: &CallbackInvocation,
    inputs: &CallbackInputs,
) -> crate::failures::Result<CanonicalCallbackEnvelope> {
    require_input_links(context, invocation, inputs)?;
    let value = crate::codec::record(CALLBACK_ENVELOPE_RECORD, vec![
        crate::codec::string(NATIVE_CALLBACK_ENVELOPE_SCHEMA),
        crate::codec::string(&context.manifest_ref),
        crate::codec::string(&context.executable_ref),
        crate::codec::string(&context.instance_id),
        crate::codec::string(&context.extension_id),
        crate::codec::string(&context.service_id),
        crate::codec::u64_value(invocation.generation.get()),
        crate::codec::u64_value(invocation.incarnation.get()),
        crate::codec::string(invocation.callback.as_str()),
        crate::codec::u64_value(invocation.sequence),
        crate::codec::string(&invocation.event_ref),
        optional_value(inputs.payload.as_ref()),
        crate::codec::u64_value(invocation.logical_tick),
        crate::codec::u64_value(invocation.deadline_tick),
        optional_value(inputs.state.as_ref()),
        ref_sequence(&context.policy_refs),
        crate::codec::string(&context.resource_ref),
        ref_sequence(&context.port_binding_refs),
        crate::codec::string(NATIVE_FRAMING),
    ]);
    let envelope_ref = crate::codec::canonical_hash(&value)?;
    let bytes = crate::codec::canonical_bytes(&value)?;
    debug_assert!(!envelope_ref.is_empty());
    debug_assert!(!bytes.is_empty());
    Ok(CanonicalCallbackEnvelope {
        envelope_ref,
        invocation: invocation.clone(),
        context: context.clone(),
        inputs: inputs.clone(),
        value,
        bytes,
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CallbackFrameBounds {
    pub maximum_bytes: u64,
    pub maximum_value_bytes: u64,
    pub maximum_items: u64,
}

// r[impl molten.system_extension.native_host.value_protocol]
// r[impl molten.system_extension.native_host.value_materialization]
pub fn decode_callback_envelope(
    bytes: &[u8],
    bounds: CallbackFrameBounds,
) -> crate::failures::Result<DecodedCallbackEnvelope> {
    require_byte_bound(bytes, bounds.maximum_bytes, "native callback input")?;
    let decoded = crate::codec::strict_canonical_decode(bytes)?;
    let fields = crate::codec::simple_record_fields(&decoded.value, CALLBACK_ENVELOPE_RECORD, ENVELOPE_FIELD_COUNT)?;
    let schema = crate::codec::required_string_field(&fields[0], "callback envelope schema")?;
    if schema != NATIVE_CALLBACK_ENVELOPE_SCHEMA {
        return Err(crate::failures::Failure::invalid_harness("native callback envelope schema mismatch"));
    }
    let callback_name = crate::codec::required_string_field(&fields[8], "callback kind")?;
    let callback = CallbackKind::parse(&callback_name)
        .ok_or_else(|| crate::failures::Failure::invalid_harness("native callback kind is unsupported"))?;
    let framing = crate::codec::required_string_field(&fields[18], "callback framing")?;
    if framing != NATIVE_FRAMING {
        return Err(crate::failures::Failure::invalid_harness("native callback framing mismatch"));
    }
    let payload = parse_optional_value(&fields[11], "callback payload", bounds.maximum_value_bytes)?;
    let state = parse_optional_value(&fields[14], "callback state", bounds.maximum_value_bytes)?;
    require_item_bound(
        payload.iter().count().saturating_add(state.iter().count()),
        bounds.maximum_items,
        "callback input values",
    )?;
    let invocation = CallbackInvocation {
        callback,
        generation: crate::system_extension::Generation::new(required_u64(&fields[6], "callback generation")?),
        incarnation: crate::system_extension::Incarnation::new(required_u64(&fields[7], "callback incarnation")?),
        sequence: required_u64(&fields[9], "callback sequence")?,
        event_ref: crate::codec::required_content_ref_string(&fields[10], "callback event ref")?,
        payload_ref: payload.as_ref().map(|value| value.value_ref.clone()),
        logical_tick: required_u64(&fields[12], "callback logical tick")?,
        deadline_tick: required_u64(&fields[13], "callback deadline tick")?,
    };
    let context = CallbackContext {
        manifest_ref: crate::codec::required_content_ref_string(&fields[1], "callback manifest ref")?,
        executable_ref: crate::codec::required_content_ref_string(&fields[2], "callback executable ref")?,
        instance_id: crate::codec::required_string_field(&fields[3], "callback instance id")?,
        extension_id: crate::codec::required_string_field(&fields[4], "callback extension id")?,
        service_id: crate::codec::required_string_field(&fields[5], "callback service id")?,
        state_ref: state.as_ref().map(|value| value.value_ref.clone()),
        policy_refs: parse_ref_sequence(&fields[15], "callback policy refs", bounds.maximum_items)?,
        resource_ref: crate::codec::required_content_ref_string(&fields[16], "callback resource ref")?,
        port_binding_refs: parse_ref_sequence(&fields[17], "callback port refs", bounds.maximum_items)?,
    };
    let inputs = CallbackInputs { payload, state };
    require_input_links(&context, &invocation, &inputs)?;
    debug_assert_eq!(schema, NATIVE_CALLBACK_ENVELOPE_SCHEMA);
    debug_assert_eq!(framing, NATIVE_FRAMING);
    Ok(DecodedCallbackEnvelope {
        invocation,
        context,
        inputs,
    })
}

// r[impl molten.system_extension.native_host.value_protocol]
// r[impl molten.system_extension.native_host.value_publication]
pub fn encode_callback_outcome(outcome: &MaterializedCallbackOutcome) -> crate::failures::Result<Vec<u8>> {
    for value in outcome.values() {
        super::admit_callback_value(value, u64::MAX).map_err(value_error)?;
    }
    let value = crate::codec::record(CALLBACK_OUTCOME_RECORD, vec![
        crate::codec::string(NATIVE_CALLBACK_OUTCOME_SCHEMA),
        crate::codec::sequence(outcome.outputs.iter().map(value_value).collect()),
        crate::codec::sequence(outcome.effects.iter().map(effect_value).collect()),
        optional_value(outcome.state.as_ref()),
        optional_value(outcome.checkpoint.as_ref()),
        crate::codec::string(outcome.health.as_str()),
    ]);
    crate::codec::canonical_bytes(&value)
}

// r[impl molten.system_extension.native_host.value_protocol]
// r[impl molten.system_extension.native_host.value_publication]
pub fn decode_callback_outcome(
    bytes: &[u8],
    bounds: CallbackFrameBounds,
) -> crate::failures::Result<MaterializedCallbackOutcome> {
    require_byte_bound(bytes, bounds.maximum_bytes, "native callback output")?;
    let decoded = crate::codec::strict_canonical_decode(bytes)?;
    let fields = crate::codec::simple_record_fields(&decoded.value, CALLBACK_OUTCOME_RECORD, OUTCOME_FIELD_COUNT)?;
    let schema = crate::codec::required_string_field(&fields[0], "callback outcome schema")?;
    if schema != NATIVE_CALLBACK_OUTCOME_SCHEMA {
        return Err(crate::failures::Failure::invalid_harness("native callback outcome schema mismatch"));
    }
    let output_values = crate::codec::required_sequence_field(&fields[1], "callback outputs")?;
    let effect_values = crate::codec::required_sequence_field(&fields[2], "callback effects")?;
    let state = parse_optional_value(&fields[3], "callback state", bounds.maximum_value_bytes)?;
    let checkpoint = parse_optional_value(&fields[4], "callback checkpoint", bounds.maximum_value_bytes)?;
    let value_count = output_values
        .len()
        .checked_add(effect_values.len())
        .and_then(|count| count.checked_add(state.iter().count()))
        .and_then(|count| count.checked_add(checkpoint.iter().count()))
        .ok_or_else(|| crate::failures::Failure::invalid_harness("native callback value count overflow"))?;
    require_item_bound(value_count, bounds.maximum_items, "callback output values")?;
    let outputs = output_values
        .iter()
        .map(|value| parse_value(value, "callback output", bounds.maximum_value_bytes))
        .collect::<crate::failures::Result<Vec<_>>>()?;
    let effects = effect_values
        .iter()
        .map(|value| parse_effect(value, bounds.maximum_value_bytes))
        .collect::<crate::failures::Result<Vec<_>>>()?;
    debug_assert_eq!(schema, NATIVE_CALLBACK_OUTCOME_SCHEMA);
    debug_assert_eq!(outputs.len(), output_values.len());
    Ok(MaterializedCallbackOutcome {
        outputs,
        effects,
        state,
        checkpoint,
        health: parse_health(&crate::codec::required_string_field(&fields[5], "callback health")?)?,
    })
}

fn effect_value(effect: &MaterializedEffectRequest) -> preserves::IOValue {
    debug_assert!(!effect.effect.operation.is_empty());
    debug_assert!(!effect.request.value_ref.is_empty());
    let target = match &effect.effect.target {
        EffectTarget::FabricPort(key) => crate::codec::record(PORT_TARGET_RECORD, vec![
            crate::codec::string(&key.port_id),
            crate::codec::string(&key.version),
        ]),
        EffectTarget::Ambient(ambient) => {
            crate::codec::record("native-callback-ambient-target-v2", vec![crate::codec::string(ambient.as_str())])
        }
    };
    crate::codec::record(EFFECT_RECORD, vec![
        target,
        crate::codec::string(&effect.effect.operation),
        crate::codec::string(&effect.effect.input_schema_ref),
        crate::codec::string(&effect.effect.output_schema_ref),
        value_value(&effect.request),
        crate::codec::u64_value(effect.effect.generation.get()),
        crate::codec::u64_value(effect.effect.incarnation.get()),
        crate::codec::u64_value(effect.effect.accounted_bytes),
        crate::codec::string(NATIVE_CALLBACK_OUTCOME_SCHEMA),
    ])
}
