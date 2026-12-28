//! Authenticated binary frame encoding and decoding with BLAKE3 payload verification.

use molten_raft_core::model::Message;
use molten_raft_core::model::ReplicaMessageEnvelope;

use super::key::ClusterKey;
use super::key::GenesisSeedPayload;
use super::key::MAX_FRAME_BYTES;
use super::key::MAX_SNAPSHOT_BYTES;
use super::key::RuntimeFrame;
use super::types::WireFrameBody;
use super::types::WireGenesisSeedMeta;
use super::types::WireMessage;
use crate::identity::content_ref_bytes;
use crate::node::RuntimeError;

const META_LEN_BYTES: usize = 4;

/// Encode and authenticate a [`RuntimeFrame`] as
/// `[32-byte MAC][4-byte big-endian meta_len][JSON meta][raw binary snapshot trailer]`.
pub fn encode_frame(key: &ClusterKey, frame: &RuntimeFrame) -> Result<Vec<u8>, RuntimeError> {
    let mut trailer: Vec<u8> = Vec::new();
    let snapshot_byte_len = if let Some(bytes) = &frame.snapshot_bytes {
        if bytes.len() > MAX_SNAPSHOT_BYTES {
            return Err(RuntimeError::Codec(format!(
                "snapshot payload {} exceeds bound {MAX_SNAPSHOT_BYTES}",
                bytes.len()
            )));
        }
        trailer.extend_from_slice(bytes);
        Some(bytes.len())
    } else {
        None
    };
    let genesis_seed = if let Some(seed) = &frame.genesis_seed {
        if seed.bytes.len() > MAX_SNAPSHOT_BYTES {
            return Err(RuntimeError::Codec(format!(
                "genesis seed payload {} exceeds bound {MAX_SNAPSHOT_BYTES}",
                seed.bytes.len()
            )));
        }
        trailer.extend_from_slice(&seed.bytes);
        Some(WireGenesisSeedMeta {
            snapshot_index: seed.snapshot_index,
            snapshot_term: seed.snapshot_term,
            application_state_ref: seed.application_state_ref.clone(),
            byte_len: seed.bytes.len(),
        })
    } else {
        None
    };

    let body = WireFrameBody {
        group_binding_ref: frame.envelope.group_binding_ref.clone(),
        service_generation: frame.envelope.service_generation,
        from: frame.envelope.from.clone(),
        to: frame.envelope.to.clone(),
        message: WireMessage::from(&frame.envelope.message),
        command_payloads: frame.command_payloads.clone(),
        snapshot_byte_len,
        sender_seeded: frame.sender_seeded,
        bootstrap_seed: frame.bootstrap_seed,
        genesis_seed,
    };
    let encoded_meta =
        serde_json::to_vec(&body).map_err(|error| RuntimeError::Codec(format!("encode frame: {error}")))?;
    let meta_len = u32::try_from(encoded_meta.len())
        .map_err(|_| RuntimeError::Codec("frame metadata length exceeds u32".to_owned()))?;

    let payload_len = META_LEN_BYTES.saturating_add(encoded_meta.len()).saturating_add(trailer.len());
    let total_len = blake3::OUT_LEN.saturating_add(payload_len);
    if total_len > MAX_FRAME_BYTES {
        return Err(RuntimeError::Codec(format!("encoded frame size {total_len} exceeds bound {MAX_FRAME_BYTES}")));
    }

    let mut out = Vec::with_capacity(total_len);
    out.extend_from_slice(&[0_u8; blake3::OUT_LEN]);
    out.extend_from_slice(&meta_len.to_be_bytes());
    out.extend_from_slice(&encoded_meta);
    out.extend_from_slice(&trailer);

    let Some((mac_slot, auth_payload)) = out.split_at_mut_checked(blake3::OUT_LEN) else {
        return Err(RuntimeError::Codec("frame buffer construction error".to_owned()));
    };
    let mac = key.mac(auth_payload);
    mac_slot.copy_from_slice(&mac);
    Ok(out)
}

/// Authenticate and decode a [`RuntimeFrame`], verifying every attached command/snapshot
/// payload against its BLAKE3 content reference.
pub fn decode_frame(key: &ClusterKey, raw: &[u8]) -> Result<RuntimeFrame, RuntimeError> {
    if raw.len() <= blake3::OUT_LEN.saturating_add(META_LEN_BYTES) || raw.len() > MAX_FRAME_BYTES {
        return Err(RuntimeError::Unauthenticated("frame size outside admitted bounds".to_owned()));
    }
    let Some((mac_slice, auth_payload)) = raw.split_at_checked(blake3::OUT_LEN) else {
        return Err(RuntimeError::Unauthenticated("truncated frame MAC".to_owned()));
    };
    let mac: [u8; blake3::OUT_LEN] = mac_slice
        .try_into()
        .map_err(|_| RuntimeError::Unauthenticated("invalid frame MAC length".to_owned()))?;
    if !key.verify_mac(auth_payload, &mac) {
        return Err(RuntimeError::Unauthenticated("frame MAC verification failed".to_owned()));
    }
    let Some((len_bytes, rest)) = auth_payload.split_at_checked(META_LEN_BYTES) else {
        return Err(RuntimeError::Codec("truncated frame meta length".to_owned()));
    };
    let len_arr: [u8; META_LEN_BYTES] =
        len_bytes.try_into().map_err(|_| RuntimeError::Codec("invalid meta length prefix".to_owned()))?;
    let meta_len = usize::try_from(u32::from_be_bytes(len_arr))
        .map_err(|_| RuntimeError::Codec("meta length conversion failed".to_owned()))?;
    let Some((meta_slice, trailer)) = rest.split_at_checked(meta_len) else {
        return Err(RuntimeError::Codec("truncated frame metadata".to_owned()));
    };
    let body: WireFrameBody = serde_json::from_slice(meta_slice)
        .map_err(|error| RuntimeError::Codec(format!("decode frame body: {error}")))?;

    for (command_ref, bytes) in &body.command_payloads {
        if content_ref_bytes(bytes) != *command_ref {
            return Err(RuntimeError::Codec(format!("command payload hash mismatch for {command_ref}")));
        }
    }

    let mut offset = 0_usize;
    let snapshot_bytes = if let Some(len) = body.snapshot_byte_len {
        if len > MAX_SNAPSHOT_BYTES {
            return Err(RuntimeError::Codec("InstallSnapshot bytes exceed MAX_SNAPSHOT_BYTES".to_owned()));
        }
        let end = offset.checked_add(len).ok_or_else(|| RuntimeError::Codec("snapshot length overflow".to_owned()))?;
        let slice = trailer
            .get(offset..end)
            .ok_or_else(|| RuntimeError::Codec("truncated snapshot trailer".to_owned()))?;
        offset = end;
        Some(slice.to_vec())
    } else {
        None
    };

    let genesis_seed = if let Some(meta) = body.genesis_seed {
        if meta.byte_len > MAX_SNAPSHOT_BYTES {
            return Err(RuntimeError::Codec("genesis seed bytes exceed MAX_SNAPSHOT_BYTES".to_owned()));
        }
        let end = offset
            .checked_add(meta.byte_len)
            .ok_or_else(|| RuntimeError::Codec("genesis seed length overflow".to_owned()))?;
        let slice = trailer
            .get(offset..end)
            .ok_or_else(|| RuntimeError::Codec("truncated genesis seed trailer".to_owned()))?;
        offset = end;
        if content_ref_bytes(slice) != meta.application_state_ref {
            return Err(RuntimeError::Codec("genesis seed bytes do not match application_state_ref".to_owned()));
        }
        Some(GenesisSeedPayload {
            snapshot_index: meta.snapshot_index,
            snapshot_term: meta.snapshot_term,
            application_state_ref: meta.application_state_ref,
            bytes: slice.to_vec(),
        })
    } else {
        None
    };

    if offset != trailer.len() {
        return Err(RuntimeError::Codec("frame trailer has trailing bytes".to_owned()));
    }

    let envelope = ReplicaMessageEnvelope {
        group_binding_ref: body.group_binding_ref,
        service_generation: body.service_generation,
        from: body.from,
        to: body.to,
        message: Message::from(body.message),
    };

    if let Message::InstallSnapshot { snapshot, .. } = &envelope.message {
        let Some(bytes) = &snapshot_bytes else {
            return Err(RuntimeError::Codec("InstallSnapshot frame missing snapshot bytes".to_owned()));
        };
        if content_ref_bytes(bytes) != snapshot.application_state_ref {
            return Err(RuntimeError::Codec("InstallSnapshot bytes do not match application_state_ref".to_owned()));
        }
    }

    Ok(RuntimeFrame {
        envelope,
        command_payloads: body.command_payloads,
        snapshot_bytes,
        sender_seeded: body.sender_seeded,
        bootstrap_seed: body.bootstrap_seed,
        genesis_seed,
    })
}
