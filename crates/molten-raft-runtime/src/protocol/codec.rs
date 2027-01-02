//! Authenticated binary frame encoding and decoding with BLAKE3 payload verification.

const META_LEN_BYTES: usize = 4;

fn encode_frame_trailer(
    frame: &super::credential::WireFrame,
) -> Result<(Vec<u8>, Option<usize>, Option<super::types::WireGenesisSeedMeta>), crate::member::NodeError> {
    let mut trailer: Vec<u8> = Vec::new();
    let snapshot_byte_len = if let Some(bytes) = &frame.snapshot_bytes {
        if bytes.len() > super::credential::MAX_SNAPSHOT_BYTES {
            return Err(crate::member::NodeError::Codec(format!(
                "snapshot payload {} exceeds bound {}",
                bytes.len(),
                super::credential::MAX_SNAPSHOT_BYTES
            )));
        }
        trailer.extend_from_slice(bytes);
        Some(bytes.len())
    } else {
        None
    };
    let genesis_seed = if let Some(seed) = &frame.genesis_seed {
        if seed.bytes.len() > super::credential::MAX_SNAPSHOT_BYTES {
            return Err(crate::member::NodeError::Codec(format!(
                "genesis seed payload {} exceeds bound {}",
                seed.bytes.len(),
                super::credential::MAX_SNAPSHOT_BYTES
            )));
        }
        trailer.extend_from_slice(&seed.bytes);
        Some(super::types::WireGenesisSeedMeta {
            snapshot_index: seed.snapshot_index,
            snapshot_term: seed.snapshot_term,
            application_state_ref: seed.application_state_ref.clone(),
            byte_len: seed.bytes.len(),
        })
    } else {
        None
    };
    debug_assert_eq!(snapshot_byte_len.is_some(), frame.snapshot_bytes.is_some());
    debug_assert_eq!(genesis_seed.is_some(), frame.genesis_seed.is_some());
    Ok((trailer, snapshot_byte_len, genesis_seed))
}

/// Encode and authenticate a [`super::credential::WireFrame`] as
/// `[32-byte MAC][4-byte big-endian meta_len][JSON meta][raw binary snapshot trailer]`.
pub fn encode_frame(
    key: &super::credential::ClusterKey,
    frame: &super::credential::WireFrame,
) -> Result<Vec<u8>, crate::member::NodeError> {
    let (trailer, snapshot_byte_len, genesis_seed) = encode_frame_trailer(frame)?;

    let body = super::types::WireFrameBody {
        group_binding_ref: frame.envelope.group_binding_ref.clone(),
        service_generation: frame.envelope.service_generation,
        from: frame.envelope.from.clone(),
        to: frame.envelope.to.clone(),
        message: super::types::WireMessage::from(&frame.envelope.message),
        command_payloads: frame.command_payloads.clone(),
        snapshot_byte_len,
        sender_seeded: frame.sender_seeded,
        bootstrap_seed: frame.bootstrap_seed,
        genesis_seed,
    };
    let encoded_meta =
        serde_json::to_vec(&body).map_err(|error| crate::member::NodeError::Codec(format!("encode frame: {error}")))?;
    let meta_len = u32::try_from(encoded_meta.len())
        .map_err(|_| crate::member::NodeError::Codec("frame metadata length exceeds u32".to_owned()))?;

    let payload_len = META_LEN_BYTES.saturating_add(encoded_meta.len()).saturating_add(trailer.len());
    let total_len = blake3::OUT_LEN.saturating_add(payload_len);
    if total_len > super::credential::MAX_FRAME_BYTES {
        return Err(crate::member::NodeError::Codec(format!(
            "encoded frame size {total_len} exceeds bound {}",
            super::credential::MAX_FRAME_BYTES
        )));
    }

    let mut out = Vec::with_capacity(total_len);
    out.extend_from_slice(&[0_u8; blake3::OUT_LEN]);
    out.extend_from_slice(&meta_len.to_be_bytes());
    out.extend_from_slice(&encoded_meta);
    out.extend_from_slice(&trailer);

    let Some((mac_slot, auth_payload)) = out.split_at_mut_checked(blake3::OUT_LEN) else {
        return Err(crate::member::NodeError::Codec("frame buffer construction error".to_owned()));
    };
    let mac = key.mac(auth_payload);
    mac_slot.copy_from_slice(&mac);
    debug_assert_eq!(out.len(), total_len);
    debug_assert!(out.len() <= super::credential::MAX_FRAME_BYTES);
    Ok(out)
}

fn decode_frame_trailer(
    trailer: &[u8],
    snapshot_byte_len: Option<usize>,
    genesis_meta: Option<super::types::WireGenesisSeedMeta>,
) -> Result<(Option<Vec<u8>>, Option<super::credential::GenesisSeedPayload>), crate::member::NodeError> {
    let mut offset_bytes = 0_usize;
    let snapshot_bytes = if let Some(len) = snapshot_byte_len {
        if len > super::credential::MAX_SNAPSHOT_BYTES {
            return Err(crate::member::NodeError::Codec("InstallSnapshot bytes exceed MAX_SNAPSHOT_BYTES".to_owned()));
        }
        let end = offset_bytes
            .checked_add(len)
            .ok_or_else(|| crate::member::NodeError::Codec("snapshot length overflow".to_owned()))?;
        let slice = trailer
            .get(offset_bytes..end)
            .ok_or_else(|| crate::member::NodeError::Codec("truncated snapshot trailer".to_owned()))?;
        offset_bytes = end;
        Some(slice.to_vec())
    } else {
        None
    };

    let genesis_seed = if let Some(meta) = genesis_meta {
        if meta.byte_len > super::credential::MAX_SNAPSHOT_BYTES {
            return Err(crate::member::NodeError::Codec("genesis seed bytes exceed MAX_SNAPSHOT_BYTES".to_owned()));
        }
        let end = offset_bytes
            .checked_add(meta.byte_len)
            .ok_or_else(|| crate::member::NodeError::Codec("genesis seed length overflow".to_owned()))?;
        let slice = trailer
            .get(offset_bytes..end)
            .ok_or_else(|| crate::member::NodeError::Codec("truncated genesis seed trailer".to_owned()))?;
        offset_bytes = end;
        if crate::naming::content_ref_bytes(slice) != meta.application_state_ref {
            return Err(crate::member::NodeError::Codec(
                "genesis seed bytes do not match application_state_ref".to_owned(),
            ));
        }
        Some(super::credential::GenesisSeedPayload {
            snapshot_index: meta.snapshot_index,
            snapshot_term: meta.snapshot_term,
            application_state_ref: meta.application_state_ref,
            bytes: slice.to_vec(),
        })
    } else {
        None
    };

    if offset_bytes != trailer.len() {
        return Err(crate::member::NodeError::Codec("frame trailer has trailing bytes".to_owned()));
    }
    debug_assert_eq!(offset_bytes, trailer.len());
    debug_assert_eq!(snapshot_bytes.is_some(), snapshot_byte_len.is_some());
    Ok((snapshot_bytes, genesis_seed))
}

/// Authenticate and decode a [`super::credential::WireFrame`], verifying every attached
/// command/snapshot payload against its BLAKE3 content reference.
pub fn decode_frame(
    key: &super::credential::ClusterKey,
    raw: &[u8],
) -> Result<super::credential::WireFrame, crate::member::NodeError> {
    if raw.len() <= blake3::OUT_LEN.saturating_add(META_LEN_BYTES) || raw.len() > super::credential::MAX_FRAME_BYTES {
        return Err(crate::member::NodeError::Unauthenticated("frame size outside admitted bounds".to_owned()));
    }
    let Some((mac_slice, auth_payload)) = raw.split_at_checked(blake3::OUT_LEN) else {
        return Err(crate::member::NodeError::Unauthenticated("truncated frame MAC".to_owned()));
    };
    let mac: [u8; blake3::OUT_LEN] = mac_slice
        .try_into()
        .map_err(|_| crate::member::NodeError::Unauthenticated("invalid frame MAC length".to_owned()))?;
    if !key.verify_mac(auth_payload, &mac) {
        return Err(crate::member::NodeError::Unauthenticated("frame MAC verification failed".to_owned()));
    }
    let Some((len_bytes, rest)) = auth_payload.split_at_checked(META_LEN_BYTES) else {
        return Err(crate::member::NodeError::Codec("truncated frame meta length".to_owned()));
    };
    let len_arr: [u8; META_LEN_BYTES] = len_bytes
        .try_into()
        .map_err(|_| crate::member::NodeError::Codec("invalid meta length prefix".to_owned()))?;
    let meta_len = usize::try_from(u32::from_be_bytes(len_arr))
        .map_err(|_| crate::member::NodeError::Codec("meta length conversion failed".to_owned()))?;
    let Some((meta_slice, trailer)) = rest.split_at_checked(meta_len) else {
        return Err(crate::member::NodeError::Codec("truncated frame metadata".to_owned()));
    };
    let body: super::types::WireFrameBody = serde_json::from_slice(meta_slice)
        .map_err(|error| crate::member::NodeError::Codec(format!("decode frame body: {error}")))?;

    for (command_ref, bytes) in &body.command_payloads {
        if crate::naming::content_ref_bytes(bytes) != *command_ref {
            return Err(crate::member::NodeError::Codec(format!("command payload hash mismatch for {command_ref}")));
        }
    }

    let (snapshot_bytes, genesis_seed) = decode_frame_trailer(trailer, body.snapshot_byte_len, body.genesis_seed)?;
    let envelope = molten_raft_core::model::ReplicaMessageEnvelope {
        group_binding_ref: body.group_binding_ref,
        service_generation: body.service_generation,
        from: body.from,
        to: body.to,
        message: molten_raft_core::model::Message::from(body.message),
    };

    if let molten_raft_core::model::Message::InstallSnapshot { snapshot, .. } = &envelope.message {
        let Some(bytes) = &snapshot_bytes else {
            return Err(crate::member::NodeError::Codec("InstallSnapshot frame missing snapshot bytes".to_owned()));
        };
        if crate::naming::content_ref_bytes(bytes) != snapshot.application_state_ref {
            return Err(crate::member::NodeError::Codec(
                "InstallSnapshot bytes do not match application_state_ref".to_owned(),
            ));
        }
    }

    debug_assert!(raw.len() <= super::credential::MAX_FRAME_BYTES);
    debug_assert!(key.verify_mac(auth_payload, &mac));
    Ok(super::credential::WireFrame {
        envelope,
        command_payloads: body.command_payloads,
        snapshot_bytes,
        sender_seeded: body.sender_seeded,
        bootstrap_seed: body.bootstrap_seed,
        genesis_seed,
    })
}
