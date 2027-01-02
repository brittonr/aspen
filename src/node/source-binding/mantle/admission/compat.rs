//! Legacy JSON `$PREV_GEN` rollback admission and trust document parsing.

// pqc-interop-quarantine: molten-node-source-trust-v2-mantle legacy JSON $PREV_GEN rollback Ed25519
// interop

use super::super::types::MantleFs;

fn looks_like_json_object(bytes: &[u8]) -> bool {
    bytes.iter().find(|byte| !byte.is_ascii_whitespace()) == Some(&b'{')
}

pub(in super::super::super) fn admit_measured(
    trust_bytes: &[u8],
    measurement: super::super::super::Measurement,
) -> crate::failures::Result<super::super::super::Accepted> {
    if !looks_like_json_object(trust_bytes) {
        let compiled_roots = super::load_compiled_pinned_trust_root_set()?;
        return super::admit_v2_envelope(trust_bytes, measurement, &compiled_roots);
    }
    let _parsed = parse_and_validate_mantle_trust(trust_bytes)?;
    let trusted_pubkeys = super::super::signers::load_operator_trusted_ed25519_public_keys()?;
    admit_measured_with_fs(trust_bytes, measurement, &trusted_pubkeys, &super::super::types::LiveMantleFs)
}

/// Attempts admission against `source-gate-trust.v2.preserves` (when compiled TCB anchors are
/// present) or legacy `source-gate-trust.json` for `$PREV_GEN` rollback compatibility.
pub(in super::super::super) fn admit_root_with_generation_fallback(
    root: &crate::node_state::DirectoryRoot,
    current_bin_hash: Option<blake3::Hash>,
    measurement: super::super::super::Measurement,
    trusted_ed25519_public_keys: &[String],
    fs: &dyn MantleFs,
) -> crate::failures::Result<super::super::super::Accepted> {
    if !super::COMPILED_TCB_TRUST_ANCHORS.is_empty() {
        debug_assert!(!super::COMPILED_TCB_TRUST_ANCHORS.is_empty());
        let compiled_roots = super::load_compiled_pinned_trust_root_set()?;
        return super::admit_root_v2_with_generation_fallback(
            root,
            &super::V2FallbackContext {
                current_bin_hash,
                measurement,
                pinned_roots: &compiled_roots,
                legacy_rollback_keys: Some(trusted_ed25519_public_keys),
            },
            fs,
        );
    }
    debug_assert!(super::COMPILED_TCB_TRUST_ANCHORS.is_empty());
    admit_root_legacy_json_with_generation_fallback(
        root,
        current_bin_hash,
        measurement,
        trusted_ed25519_public_keys,
        fs,
    )
}

pub(super) fn admit_root_legacy_json_with_generation_fallback(
    root: &crate::node_state::DirectoryRoot,
    current_bin_hash: Option<blake3::Hash>,
    measurement: super::super::super::Measurement,
    trusted_ed25519_public_keys: &[String],
    fs: &dyn MantleFs,
) -> crate::failures::Result<super::super::super::Accepted> {
    let default_path = crate::node_state::RelativePath::parse(super::super::types::SOURCE_GATE_TRUST_FILE)?;
    let primary_err = if root.try_exists(&default_path)? {
        let primary_bytes = root.read(&default_path, super::super::types::SOURCE_GATE_TRUST_MAX_BYTES)?;
        match admit_measured_with_fs(&primary_bytes, measurement, trusted_ed25519_public_keys, fs) {
            Ok(accepted) => {
                debug_assert!(!accepted.validation_ref.is_empty());
                return Ok(accepted);
            }
            Err(err) => Some(err),
        }
    } else {
        None
    };

    if let Some(bin_hash) = current_bin_hash {
        let gen_file = super::generation_keyed_trust_filename(bin_hash);
        let gen_path = crate::node_state::RelativePath::parse(&gen_file)?;
        if root.try_exists(&gen_path)? {
            let gen_bytes = root.read(&gen_path, super::super::types::SOURCE_GATE_TRUST_MAX_BYTES)?;
            debug_assert!(gen_bytes.len() as u64 <= super::super::types::SOURCE_GATE_TRUST_MAX_BYTES);
            return admit_measured_with_fs(&gen_bytes, measurement, trusted_ed25519_public_keys, fs);
        }
    }

    match primary_err {
        Some(err) => Err(err),
        None => Err(super::super::super::invalid(format!(
            "missing {} and no matching generation-keyed source-gate-trust.<prefix16>.json found",
            super::super::types::SOURCE_GATE_TRUST_FILE
        ))),
    }
}

pub(in super::super::super) fn admit_measured_with_fs(
    trust_bytes: &[u8],
    measurement: super::super::super::Measurement,
    trusted_ed25519_public_keys: &[String],
    fs: &dyn MantleFs,
) -> crate::failures::Result<super::super::super::Accepted> {
    let parsed = parse_and_validate_mantle_trust(trust_bytes)?;
    let allowlist = super::super::signers::PinnedEd25519Allowlist::from_hex_keys(trusted_ed25519_public_keys)?;
    let pinned_verifying_key = allowlist.lookup(&parsed.trust.ed25519_public_key)?;
    let message = super::super::signers::canonical_signing_message(super::SigningMessageInput {
        host: &parsed.trust.host,
        molten_bin_path: &parsed.trust.molten_bin_path,
        molten_bin_blake3: &parsed.trust.molten_bin_blake3,
        fleet_tcb_ca_dir: &parsed.trust.fleet_tcb_ca_dir,
        fleet_tcb_pins_blake3: &parsed.trust.fleet_tcb_pins_blake3,
    });
    pinned_verifying_key
        .verify_strict(message.as_bytes(), &parsed.signature)
        .map_err(|_| super::super::super::invalid("mantle source trust Ed25519 signature verification failed"))?;

    let actual_bin_hash = match measurement {
        super::super::super::Measurement::CurrentProcess => super::super::super::measure::executing_hash()?,
        super::super::super::Measurement::SelectedOutput => {
            fs.measure_selected_binary(std::path::Path::new(&parsed.trust.molten_bin_path))?
        }
    };
    if actual_bin_hash != parsed.expected_bin_hash {
        return Err(super::super::super::invalid("mantle source trust binary BLAKE3 digest mismatch"));
    }
    let executing_ref = crate::codec::content_ref_from_blake3_hash(actual_bin_hash);

    let ca_dir = fs.open_ca_dir(std::path::Path::new(&parsed.trust.fleet_tcb_ca_dir))?;
    let pins_bytes = super::super::super::measure::read_regular_nofollow(
        &ca_dir,
        super::super::types::FLEET_TCB_PINS_FILE,
        super::super::types::FLEET_TCB_PINS_MAX_BYTES,
    )?;
    let actual_pins_hash = blake3::hash(&pins_bytes);
    if actual_pins_hash != parsed.expected_pins_hash {
        return Err(super::super::super::invalid("mantle source trust fleet-tcb-pins.json BLAKE3 digest mismatch"));
    }
    debug_assert_eq!(actual_bin_hash, parsed.expected_bin_hash);
    debug_assert_eq!(actual_pins_hash, parsed.expected_pins_hash);
    let verified_ca = super::super::anchors::verify_fleet_tcb_ca_dir(&ca_dir, &pins_bytes)?;
    super::receipts::build_accepted_evidence(trust_bytes, &parsed.trust, &executing_ref, &verified_ca)
}

pub(super) fn parse_and_validate_mantle_trust(
    trust_bytes: &[u8],
) -> crate::failures::Result<super::super::types::ParsedMantleTrust> {
    let trust: super::super::types::MantleTrust = serde_json::from_slice(trust_bytes)
        .map_err(|error| super::super::super::invalid(format!("mantle source trust parse failed: {error}")))?;
    if trust.schema != super::super::types::MANTLE_TRUST_SCHEMA {
        return Err(super::super::super::invalid("unsupported mantle source trust schema"));
    }
    super::super::verify::validate_host(&trust.host)?;
    super::super::verify::validate_store_path(&trust.molten_bin_path, crate::codec::FieldLabel("molten_bin_path"))?;
    super::super::verify::validate_store_path(&trust.fleet_tcb_ca_dir, crate::codec::FieldLabel("fleet_tcb_ca_dir"))?;

    let expected_bin_bytes = super::super::verify::decode_lower_hex::<32>(
        &trust.molten_bin_blake3,
        crate::codec::FieldLabel("molten_bin_blake3"),
    )?;
    let expected_pins_bytes = super::super::verify::decode_lower_hex::<32>(
        &trust.fleet_tcb_pins_blake3,
        crate::codec::FieldLabel("fleet_tcb_pins_blake3"),
    )?;
    let _parsed_key = super::super::verify::decode_ed25519_verifying_key(
        &trust.ed25519_public_key,
        crate::codec::FieldLabel("ed25519_public_key"),
    )?;
    let signature_bytes =
        super::super::verify::decode_lower_hex::<64>(&trust.signature_hex, crate::codec::FieldLabel("signature_hex"))?;

    debug_assert_eq!(trust.schema, super::super::types::MANTLE_TRUST_SCHEMA);
    debug_assert_eq!(expected_bin_bytes.len(), 32);
    Ok(super::super::types::ParsedMantleTrust {
        trust,
        expected_bin_hash: blake3::Hash::from_bytes(expected_bin_bytes),
        expected_pins_hash: blake3::Hash::from_bytes(expected_pins_bytes),
        signature: ed25519_dalek::Signature::from_bytes(&signature_bytes),
    })
}
