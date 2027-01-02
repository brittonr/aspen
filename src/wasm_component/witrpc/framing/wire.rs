//! Byte-level `b"MWR1"` framing and canonical Preserves envelope wire codec (zero `postcard`).
// r[impl molten.component_rpc.wasmtime49_pooled_wit_rpc]

use tokio::io::AsyncRead;
use tokio::io::AsyncReadExt;
use tokio::io::AsyncWrite;
use tokio::io::AsyncWriteExt;

const MAX_FRAME_BYTES: u64 = 1_048_576;
const DISCRIMINATOR_LEN: usize = 4;

/// Encodes one request frame with an explicit `b"MWR1"` discriminator and canonical packed
/// Preserves envelope (zero `postcard`).
pub fn encode_request_frame(
    frame: &super::WireRequestFrame,
    discriminator: [u8; 4],
) -> Result<Vec<u8>, molten_wasm_policy_core::witrpc::model::DenialReceipt> {
    let json_bytes = serde_json::to_vec(frame).map_err(|error| {
        molten_wasm_policy_core::witrpc::planning::build_denial_receipt(
            molten_wasm_policy_core::witrpc::model::DenialClass::UnsupportedCodec,
            format!("request frame canonical encoding failed: {error}"),
        )
    })?;
    let packed = molten_preserves_core::build::record("mwr1-request-v1", vec![
        molten_preserves_core::model::PackedValue::ByteString(json_bytes),
    ]);
    let body_bytes = molten_preserves_core::writer::encode_canonical(&packed);
    assemble_frame(discriminator, &body_bytes)
}

/// Decodes and validates a `b"MWR1"` prefixed request frame, rejecting bad discriminators or
/// non-canonical envelopes fail-closed.
pub fn decode_request_frame(
    raw_bytes: &[u8],
) -> Result<(super::WireRequestFrame, [u8; 4]), molten_wasm_policy_core::witrpc::model::DenialReceipt> {
    let (discriminator, body_bytes) = strip_frame(raw_bytes)?;
    let decoded_json = decode_preserves_envelope(body_bytes, "mwr1-request-v1")?;
    let frame: super::WireRequestFrame = serde_json::from_slice(&decoded_json).map_err(|error| {
        molten_wasm_policy_core::witrpc::planning::build_denial_receipt(
            molten_wasm_policy_core::witrpc::model::DenialClass::UnsupportedCodec,
            format!("request frame decode failed: {error}"),
        )
    })?;
    Ok((frame, discriminator))
}

/// Encodes one response frame prefixed with `b"MWR1"` and canonical packed Preserves envelope.
pub fn encode_response_frame(
    frame: &super::WireResponseFrame,
) -> Result<Vec<u8>, molten_wasm_policy_core::witrpc::model::DenialReceipt> {
    let json_bytes = serde_json::to_vec(frame).map_err(|error| {
        molten_wasm_policy_core::witrpc::planning::build_denial_receipt(
            molten_wasm_policy_core::witrpc::model::DenialClass::UnsupportedCodec,
            format!("response frame encoding failed: {error}"),
        )
    })?;
    let packed = molten_preserves_core::build::record("mwr1-response-v1", vec![
        molten_preserves_core::model::PackedValue::ByteString(json_bytes),
    ]);
    let body_bytes = molten_preserves_core::writer::encode_canonical(&packed);
    assemble_frame(molten_wasm_policy_core::witrpc::STREAM_DISCRIMINATOR, &body_bytes)
}

/// Decodes a `b"MWR1"` prefixed response frame.
pub fn decode_response_frame(
    raw_bytes: &[u8],
) -> Result<super::WireResponseFrame, molten_wasm_policy_core::witrpc::model::DenialReceipt> {
    let (discriminator, body_bytes) = strip_frame(raw_bytes)?;
    if discriminator != molten_wasm_policy_core::witrpc::STREAM_DISCRIMINATOR {
        return Err(molten_wasm_policy_core::witrpc::planning::build_denial_receipt(
            molten_wasm_policy_core::witrpc::model::DenialClass::InvalidStreamDiscriminator,
            "response stream discriminator must equal MWR1",
        ));
    }
    let decoded_json = decode_preserves_envelope(body_bytes, "mwr1-response-v1")?;
    serde_json::from_slice(&decoded_json).map_err(|error| {
        molten_wasm_policy_core::witrpc::planning::build_denial_receipt(
            molten_wasm_policy_core::witrpc::model::DenialClass::UnsupportedCodec,
            format!("response frame decode failed: {error}"),
        )
    })
}

/// Writes one length-delimited frame to an async stream.
pub async fn write_framed_bytes<W: AsyncWrite + Unpin>(
    writer: &mut W,
    frame_bytes: &[u8],
) -> Result<(), molten_wasm_policy_core::witrpc::model::DenialReceipt> {
    let len_u64 = u64::try_from(frame_bytes.len()).map_err(|_| frame_bound_denial("frame length overflow"))?;
    if len_u64 > MAX_FRAME_BYTES {
        return Err(frame_bound_denial("frame exceeds maximum wire frame byte bound"));
    }
    let len_u32 = u32::try_from(len_u64).map_err(|_| frame_bound_denial("frame length exceeds u32"))?;
    writer
        .write_all(&len_u32.to_be_bytes())
        .await
        .map_err(|error| transport_denial(format!("wire write length failed: {error}")))?;
    writer
        .write_all(frame_bytes)
        .await
        .map_err(|error| transport_denial(format!("wire write body failed: {error}")))?;
    writer.flush().await.map_err(|error| transport_denial(format!("wire flush failed: {error}")))
}

/// Reads one bounded length-delimited frame from an async stream.
pub async fn read_framed_bytes<R: AsyncRead + Unpin>(
    reader: &mut R,
) -> Result<Vec<u8>, molten_wasm_policy_core::witrpc::model::DenialReceipt> {
    let mut header = [0_u8; 4];
    reader
        .read_exact(&mut header)
        .await
        .map_err(|error| transport_denial(format!("wire read length failed: {error}")))?;
    let len_u64 = u64::from(u32::from_be_bytes(header));
    if len_u64 > MAX_FRAME_BYTES {
        return Err(frame_bound_denial("incoming wire frame exceeds maximum byte bound"));
    }
    let len_usize = usize::try_from(len_u64).map_err(|_| frame_bound_denial("incoming frame size overflow"))?;
    let mut buffer = vec![0_u8; len_usize];
    reader
        .read_exact(&mut buffer)
        .await
        .map_err(|error| transport_denial(format!("wire read body failed: {error}")))?;
    Ok(buffer)
}

fn assemble_frame(
    discriminator: [u8; 4],
    body_bytes: &[u8],
) -> Result<Vec<u8>, molten_wasm_policy_core::witrpc::model::DenialReceipt> {
    let total_bytes = u64::try_from(body_bytes.len())
        .ok()
        .and_then(|len| len.checked_add(4))
        .ok_or_else(|| frame_bound_denial("assembled MWR1 wire frame length overflow"))?;
    if total_bytes > MAX_FRAME_BYTES {
        return Err(frame_bound_denial("assembled MWR1 wire frame exceeds maximum byte bound"));
    }
    let mut out = Vec::with_capacity(body_bytes.len().saturating_add(DISCRIMINATOR_LEN));
    out.extend_from_slice(&discriminator);
    out.extend_from_slice(body_bytes);
    Ok(out)
}

fn strip_frame(raw_bytes: &[u8]) -> Result<([u8; 4], &[u8]), molten_wasm_policy_core::witrpc::model::DenialReceipt> {
    if raw_bytes.len() < DISCRIMINATOR_LEN {
        return Err(molten_wasm_policy_core::witrpc::planning::build_denial_receipt(
            molten_wasm_policy_core::witrpc::model::DenialClass::InvalidStreamDiscriminator,
            "wire frame shorter than 4-byte MWR1 stream discriminator",
        ));
    }
    let discriminator = [raw_bytes[0], raw_bytes[1], raw_bytes[2], raw_bytes[3]];
    Ok((discriminator, &raw_bytes[DISCRIMINATOR_LEN..]))
}

fn decode_preserves_envelope(
    body_bytes: &[u8],
    expected_label: &str,
) -> Result<Vec<u8>, molten_wasm_policy_core::witrpc::model::DenialReceipt> {
    let limits = molten_preserves_core::reader::DecodeLimits {
        max_bytes: MAX_FRAME_BYTES,
        max_depth: 8,
        max_nodes: 32,
        max_container_items: 8,
    };
    let value = molten_preserves_core::reader::decode_canonical(body_bytes, &limits).map_err(|error| {
        molten_wasm_policy_core::witrpc::planning::build_denial_receipt(
            molten_wasm_policy_core::witrpc::model::DenialClass::UnsupportedCodec,
            format!("wire envelope is not canonical packed Preserves: {error}"),
        )
    })?;
    let record = match value {
        molten_preserves_core::model::PackedValue::Record(record) => record,
        molten_preserves_core::model::PackedValue::Boolean(_)
        | molten_preserves_core::model::PackedValue::Double(_)
        | molten_preserves_core::model::PackedValue::SignedInteger(_)
        | molten_preserves_core::model::PackedValue::String(_)
        | molten_preserves_core::model::PackedValue::ByteString(_)
        | molten_preserves_core::model::PackedValue::Symbol(_)
        | molten_preserves_core::model::PackedValue::Sequence(_)
        | molten_preserves_core::model::PackedValue::Set(_)
        | molten_preserves_core::model::PackedValue::Dictionary(_)
        | molten_preserves_core::model::PackedValue::Embedded(_) => {
            return Err(molten_wasm_policy_core::witrpc::planning::build_denial_receipt(
                molten_wasm_policy_core::witrpc::model::DenialClass::UnsupportedCodec,
                "wire envelope root value must be a canonical Preserves Record",
            ));
        }
    };
    let is_matching_label = matches!(
        record.label.as_ref(),
        molten_preserves_core::model::PackedValue::Symbol(sym) if sym == expected_label
    );
    if !is_matching_label || record.fields.len() != 1 {
        return Err(molten_wasm_policy_core::witrpc::planning::build_denial_receipt(
            molten_wasm_policy_core::witrpc::model::DenialClass::UnsupportedCodec,
            "wire envelope record label or arity mismatch",
        ));
    }
    debug_assert!(is_matching_label);
    debug_assert_eq!(record.fields.len(), 1);
    extract_envelope_payload(record.fields.into_iter().next())
}

fn extract_envelope_payload(
    field: Option<molten_preserves_core::model::PackedValue>,
) -> Result<Vec<u8>, molten_wasm_policy_core::witrpc::model::DenialReceipt> {
    match field {
        Some(molten_preserves_core::model::PackedValue::ByteString(payload)) => Ok(payload),
        Some(
            molten_preserves_core::model::PackedValue::Boolean(_)
            | molten_preserves_core::model::PackedValue::Double(_)
            | molten_preserves_core::model::PackedValue::SignedInteger(_)
            | molten_preserves_core::model::PackedValue::String(_)
            | molten_preserves_core::model::PackedValue::Symbol(_)
            | molten_preserves_core::model::PackedValue::Record(_)
            | molten_preserves_core::model::PackedValue::Sequence(_)
            | molten_preserves_core::model::PackedValue::Set(_)
            | molten_preserves_core::model::PackedValue::Dictionary(_)
            | molten_preserves_core::model::PackedValue::Embedded(_),
        )
        | None => Err(molten_wasm_policy_core::witrpc::planning::build_denial_receipt(
            molten_wasm_policy_core::witrpc::model::DenialClass::UnsupportedCodec,
            "wire envelope payload field must be a canonical ByteString",
        )),
    }
}

fn frame_bound_denial(detail: &str) -> molten_wasm_policy_core::witrpc::model::DenialReceipt {
    molten_wasm_policy_core::witrpc::planning::build_denial_receipt(
        molten_wasm_policy_core::witrpc::model::DenialClass::ResourceLimitDenied,
        detail,
    )
}

fn transport_denial(detail: String) -> molten_wasm_policy_core::witrpc::model::DenialReceipt {
    molten_wasm_policy_core::witrpc::planning::build_denial_receipt(
        molten_wasm_policy_core::witrpc::model::DenialClass::DeliveryContractDenied,
        detail,
    )
}
