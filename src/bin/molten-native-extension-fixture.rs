use std::io::Read;
use std::io::Write;

const MAX_CALLBACK_BYTES: u64 = 1_048_576;
const MAX_VALUE_BYTES: u64 = 262_144;
const MAX_CALLBACK_ITEMS: u64 = 64;
const READ_LIMIT_BYTES: u64 = MAX_CALLBACK_BYTES + 1;
const EFFECT_PORT_ID: &str = "molten.fixture.native.effect";
const EFFECT_PORT_VERSION: &str = "v1";
const EFFECT_OPERATION: &str = "fixture-effect";
/// Fixture schema labels; manifests and effect requests carry their BLAKE3 content identities.
const EFFECT_INPUT_SCHEMA_LABEL: &[u8] = b"molten.fixture.native.effect-input.v1";
const EFFECT_OUTPUT_SCHEMA_LABEL: &[u8] = b"molten.fixture.native.effect-output.v1";

fn main() {
    // Capture the child's actual environment through the argument/environment admission
    // boundary. Fixed argv preserves this stdin-protocol fixture's ignored-args behavior.
    let inputs = clap::Command::new("molten-native-extension-fixture")
        .arg(clap::Arg::new("inherited-home").env("HOME").value_parser(clap::builder::OsStringValueParser::new()))
        .get_matches_from(["molten-native-extension-fixture"]);
    let has_inherited_home = inputs.get_one::<std::ffi::OsString>("inherited-home").is_some();
    if let Err(error) = run(has_inherited_home) {
        eprintln!("native extension fixture failed: {error}");
        std::process::exit(1);
    }
}

fn run(has_inherited_home: bool) -> Result<(), String> {
    if has_inherited_home {
        return Err("inherited HOME is not admitted".to_string());
    }
    let mut bytes = Vec::new();
    std::io::stdin()
        .take(READ_LIMIT_BYTES)
        .read_to_end(&mut bytes)
        .map_err(|error| format!("read callback input: {error}"))?;
    let byte_count = u64::try_from(bytes.len()).map_err(|_| "callback input length does not fit u64".to_string())?;
    if byte_count > MAX_CALLBACK_BYTES {
        return Err("callback input exceeds fixture bound".to_string());
    }
    debug_assert!(!has_inherited_home);
    debug_assert!(byte_count <= MAX_CALLBACK_BYTES);
    let envelope =
        molten::system_extension::decode_callback_envelope(&bytes, molten::system_extension::CallbackFrameBounds {
            maximum_bytes: MAX_CALLBACK_BYTES,
            maximum_value_bytes: MAX_VALUE_BYTES,
            maximum_items: MAX_CALLBACK_ITEMS,
        })
        .map_err(|error| error.to_string())?;
    let output_bytes = envelope
        .inputs
        .payload
        .as_ref()
        .map_or_else(|| envelope.invocation.event_ref.as_bytes().to_vec(), |value| value.bytes.clone());
    let output = value(output_bytes);
    let prior_state = envelope.inputs.state.as_ref().map_or(&[][..], |value| value.bytes.as_slice());
    let state_bytes = [
        envelope.context.instance_id.as_bytes(),
        &envelope.invocation.generation.get().to_le_bytes(),
        &envelope.invocation.sequence.to_le_bytes(),
        prior_state,
    ]
    .concat();
    let state = value(state_bytes);
    let checkpoint =
        (envelope.invocation.callback == molten::system_extension::CallbackKind::Checkpoint).then(|| state.clone());
    let effects = if envelope.invocation.callback == molten::system_extension::CallbackKind::Request {
        vec![effect_request(&envelope)?]
    } else {
        Vec::new()
    };
    let output =
        molten::system_extension::encode_callback_outcome(&molten::system_extension::MaterializedCallbackOutcome {
            outputs: vec![output],
            effects,
            state: Some(state),
            checkpoint,
            health: molten::system_extension::HealthState::Healthy,
        })
        .map_err(|error| error.to_string())?;
    std::io::stdout().write_all(&output).map_err(|error| format!("write callback output: {error}"))?;
    std::io::stdout().flush().map_err(|error| format!("flush callback output: {error}"))
}

/// The one fabric-port effect a request callback emits, keyed by the invocation's event ref and
/// generation.
fn effect_request(
    envelope: &molten::system_extension::DecodedCallbackEnvelope,
) -> Result<molten::system_extension::MaterializedEffectRequest, String> {
    let request = value(format!("effect\0{}", envelope.invocation.event_ref).into_bytes());
    let accounted_bytes =
        u64::try_from(request.bytes.len()).map_err(|_| "effect request byte count does not fit u64".to_string())?;
    debug_assert!(!request.value_ref.is_empty());
    debug_assert!(accounted_bytes > 0);
    Ok(molten::system_extension::MaterializedEffectRequest {
        effect: molten::system_extension::TypedEffectRequest {
            target: molten::system_extension::EffectTarget::FabricPort(molten::fabric::FabricPortKey {
                port_id: EFFECT_PORT_ID.to_string(),
                version: EFFECT_PORT_VERSION.to_string(),
            }),
            operation: EFFECT_OPERATION.to_string(),
            input_schema_ref: molten::codec::content_ref_from_bytes(EFFECT_INPUT_SCHEMA_LABEL),
            output_schema_ref: molten::codec::content_ref_from_bytes(EFFECT_OUTPUT_SCHEMA_LABEL),
            request_ref: request.value_ref.clone(),
            generation: envelope.invocation.generation,
            incarnation: envelope.invocation.incarnation,
            accounted_bytes,
        },
        request,
    })
}

fn value(bytes: Vec<u8>) -> molten::system_extension::GuestCallbackValue {
    molten::system_extension::GuestCallbackValue {
        value_ref: molten::codec::content_ref_from_bytes(&bytes),
        bytes,
    }
}
