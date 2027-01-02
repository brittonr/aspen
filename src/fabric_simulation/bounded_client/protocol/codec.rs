use preserves::ValueImpl as _;

use super::*;

const INPUT_FIELDS: u64 = 11;
const STEP_FIELDS: u64 = 2;
pub const MAX_CLIENT_INPUT_BYTES: usize = 16_384;

pub fn input_value(input: &Input) -> preserves::IOValue {
    crate::codec::record("molten-chaoscontrol-client-v1", vec![
        crate::codec::string(&input.schema),
        crate::codec::string(&input.profile),
        crate::codec::sequence(input.participants.as_slice().iter().map(crate::codec::string).collect()),
        crate::codec::u64_value(input.max_payload_bytes),
        crate::codec::u64_value(input.recovery_ticks),
        crate::codec::string(input.control.as_str()),
        crate::codec::sequence(
            input
                .steps
                .iter()
                .map(|step| {
                    crate::codec::record("client-step-v1", vec![
                        crate::codec::string(&step.request_ref),
                        crate::codec::string(step.command.as_str()),
                    ])
                })
                .collect(),
        ),
        crate::codec::string(&input.submit_request_ref),
        crate::codec::string(&input.command_ref),
        crate::codec::u64_value(input.max_event_loop_iterations),
        crate::codec::u64_value(input.child_timeout_seconds),
    ])
}

pub fn input_ref(input: &Input) -> crate::failures::Result<String> {
    input.validate()?;
    crate::codec::canonical_hash(&input_value(input))
}

// r[impl molten.chaoscontrol_client.bounded_input]
pub fn decode_input(bytes: &[u8]) -> crate::failures::Result<Input> {
    if bytes.len() > MAX_CLIENT_INPUT_BYTES {
        return Err(crate::failures::Failure::invalid_harness("client input exceeds its byte limit"));
    }
    let decoded = crate::codec::strict_canonical_decode(bytes)?;
    let fields = crate::codec::simple_record_fields(&decoded.value, "molten-chaoscontrol-client-v1", INPUT_FIELDS)?;
    let members = fields[2]
        .collect_sequence()
        .ok_or_else(|| crate::failures::Failure::invalid_harness("client participants must be a sequence"))?;
    if members.len() != CLIENT_PARTICIPANTS.len() {
        return Err(crate::failures::Failure::invalid_harness("client participant count is unsupported"));
    }
    let commands = fields[6]
        .collect_sequence()
        .ok_or_else(|| crate::failures::Failure::invalid_harness("client steps must be a sequence"))?;
    if commands.len() > CLIENT_PHASES.len() {
        return Err(crate::failures::Failure::invalid_harness("client steps exceed the finite profile"));
    }
    let control = match crate::codec::required_string_field(&fields[5], "control")?.as_str() {
        "healthy" => SemanticControl::Healthy,
        "duplicate-application" => SemanticControl::DuplicateApplication,
        _ => return Err(crate::failures::Failure::invalid_harness("unsupported client semantic control")),
    };
    let steps = commands.as_slice().iter().map(decode_step).collect::<crate::failures::Result<Vec<_>>>()?;
    let input = Input {
        schema: crate::codec::required_string_field(&fields[0], "schema")?,
        profile: crate::codec::required_string_field(&fields[1], "profile")?,
        submit_request_ref: crate::codec::required_content_ref_string(&fields[7], "submit request")?,
        command_ref: crate::codec::required_content_ref_string(&fields[8], "command identity")?,
        max_event_loop_iterations: unsigned_integer(&fields[9])?,
        child_timeout_seconds: unsigned_integer(&fields[10])?,
        participants: members
            .as_slice()
            .iter()
            .map(|member| crate::codec::required_string_field(member, "participant"))
            .collect::<crate::failures::Result<_>>()?,
        max_payload_bytes: unsigned_integer(&fields[3])?,
        recovery_ticks: unsigned_integer(&fields[4])?,
        control,
        steps,
    };
    input.validate()?;
    debug_assert!(bytes.len() <= MAX_CLIENT_INPUT_BYTES);
    debug_assert_eq!(input.participants.len(), CLIENT_PARTICIPANTS.len());
    Ok(input)
}

fn decode_step(command: &preserves::Value<preserves::IOValue>) -> crate::failures::Result<Step> {
    let command = crate::codec::value_to_iovalue(command);
    let parts = crate::codec::simple_record_fields(&command, "client-step-v1", STEP_FIELDS)?;
    let name = crate::codec::required_string_field(&parts[1], "command")?;
    let command = CLIENT_PHASES
        .into_iter()
        .find(|command| command.as_str() == name)
        .ok_or_else(|| crate::failures::Failure::invalid_harness("unsupported client command"))?;
    Ok(Step {
        request_ref: crate::codec::required_content_ref_string(&parts[0], "request")?,
        command,
    })
}

pub fn reduced_value(reduction: &ReducedInput) -> crate::failures::Result<preserves::IOValue> {
    let step_count = u32::try_from(reduction.prefix.steps.len())
        .map_err(|_| crate::failures::Failure::invalid_harness("invalid client prefix length"))?;
    if reduction.prefix != reduction.original.valid_prefix(step_count)? {
        return Err(crate::failures::Failure::invalid_harness("reduction changed more than a valid suffix"));
    }
    Ok(crate::codec::record("molten-client-valid-prefix-v1", vec![
        crate::codec::string(input_ref(&reduction.original)?),
        crate::codec::string(input_ref(&reduction.prefix)?),
        crate::codec::string(&reduction.property),
        input_value(&reduction.original),
        input_value(&reduction.prefix),
    ]))
}

pub fn unsigned_integer(value: &preserves::Value<preserves::IOValue>) -> crate::failures::Result<u64> {
    value
        .as_u64()
        .ok_or_else(|| crate::failures::Failure::invalid_harness("expected client unsigned integer"))?
        .map_err(|error| crate::failures::Failure::invalid_harness(format!("client integer out of range: {error}")))
}
