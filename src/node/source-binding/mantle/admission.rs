//! Mantle trust sealing, canonical Preserves v2 `noble-admit-core` admission pinned to
//! `&PinnedTrustRootSet`, generation-keyed rollback fallback, and accepted evidence receipts.
// r[impl molten.trust.noble_admit_core_and_pinned_trust_root]
// r[impl molten.preserves.kamacite_envelope_canonical_v2]

use super::types::MantleFs;

/// Compile-time TCB trust anchor table for canonical `kamacite-preserves-packed-canonical-v2`
/// `source-gate-trust` admission.
///
/// Honest non-claim: production operator TCB root public keys are injected at release cutover; an
/// empty compiled table ALWAYS fails closed in [`load_compiled_pinned_trust_root_set`] rather than
/// embedding development keys or trusting keys deserialized from an untrusted payload.
pub const COMPILED_TCB_TRUST_ANCHORS: &[molten_authority_shell::noble_admit::CompiledTrustAnchor] = &[];

/// Loads the compiled TCB [`PinnedTrustRootSet`] from [`COMPILED_TCB_TRUST_ANCHORS`], failing
/// closed if no compiled operator anchors are configured.
pub fn load_compiled_pinned_trust_root_set()
-> crate::failures::Result<molten_authority_shell::noble_admit::PinnedTrustRootSet> {
    molten_authority_shell::noble_admit::build_compiled_pinned_trust_root_set(COMPILED_TCB_TRUST_ANCHORS).map_err(
        |error| {
            super::super::invalid(format!(
                "compiled TCB PinnedTrustRootSet unavailable (operator anchors not compiled into binary): {error}"
            ))
        },
    )
}

/// Companion generation-keyed `source-gate-trust.<molten_b3_prefix16>.v2.preserves` filename so
/// upgrading `molten` and rolling back to `$PREV_GEN` can coexist cleanly in the same state root.
pub fn generation_keyed_trust_v2_filename(molten_bin_hash: blake3::Hash) -> String {
    let hex = molten_bin_hash.to_hex();
    match molten_preserves_core::kamacite_v2::CanonicalBlake3Hex::parse_bare(hex.as_str()) {
        Ok(canonical) => {
            molten_authority_shell::noble_admit::generation_keyed_source_gate_trust_v2_filename(&canonical)
        }
        Err(_) => format!("source-gate-trust.{}.v2.preserves", &hex.as_str()[..16]),
    }
}

/// Companion generation-keyed `source-gate-trust.<molten_b3_prefix16>.json` filename so upgrading
/// `molten` and rolling back to `$PREV_GEN` can coexist cleanly in the same state root.
pub fn generation_keyed_trust_filename(molten_bin_hash: blake3::Hash) -> String {
    let hex = molten_bin_hash.to_hex();
    format!("source-gate-trust.{}.json", &hex.as_str()[..16])
}

/// Precomputed digest inputs for sealing a canonical `molten-node-source-trust-v2-mantle` document.
pub struct TrustDigestInputs<'a> {
    pub host: &'a str,
    pub molten_bin_path: &'a str,
    pub molten_bin_hash: blake3::Hash,
    pub fleet_tcb_ca_dir: &'a str,
    pub fleet_tcb_pins_hash: blake3::Hash,
}

/// Signs precomputed digests into a canonical `molten-node-source-trust-v2-mantle` trust document.
pub fn seal_mantle_trust_from_digests(
    inputs: &TrustDigestInputs<'_>,
    signing_key: &ed25519_dalek::SigningKey,
) -> crate::failures::Result<super::types::MantleTrust> {
    super::validate::validate_host(inputs.host)?;
    super::validate::validate_absolute_clean_path(inputs.molten_bin_path, "molten_bin_path")?;
    super::validate::validate_absolute_clean_path(inputs.fleet_tcb_ca_dir, "fleet_tcb_ca_dir")?;
    let molten_bin_blake3 = inputs.molten_bin_hash.to_hex().to_string();
    let fleet_tcb_pins_blake3 = inputs.fleet_tcb_pins_hash.to_hex().to_string();
    let ed25519_public_key = hex::encode(signing_key.verifying_key().to_bytes());
    let message = super::keys::canonical_signing_message(
        inputs.host,
        inputs.molten_bin_path,
        &molten_bin_blake3,
        inputs.fleet_tcb_ca_dir,
        &fleet_tcb_pins_blake3,
    );
    let signature = ed25519_dalek::Signer::sign(signing_key, message.as_bytes());
    let signature_hex = hex::encode(signature.to_bytes());
    Ok(super::types::MantleTrust {
        schema: super::types::MANTLE_TRUST_SCHEMA.to_owned(),
        host: inputs.host.to_owned(),
        molten_bin_path: inputs.molten_bin_path.to_owned(),
        molten_bin_blake3,
        fleet_tcb_ca_dir: inputs.fleet_tcb_ca_dir.to_owned(),
        fleet_tcb_pins_blake3,
        ed25519_public_key,
        signature_hex,
    })
}

/// Measures a binary, `<fleet_tcb_ca_dir>/fleet-tcb-pins.json`, and every pinned `.npkg v3` bundle
/// on disk and signs a `v2-mantle` trust document.
pub fn seal_mantle_trust_paths(
    host: &str,
    molten_bin_path: &std::path::Path,
    fleet_tcb_ca_dir: &std::path::Path,
    signing_key: &ed25519_dalek::SigningKey,
) -> crate::failures::Result<super::types::MantleTrust> {
    let molten_bin_str = molten_bin_path
        .to_str()
        .ok_or_else(|| super::super::invalid("molten_bin_path must be valid UTF-8"))?;
    let ca_dir_str = fleet_tcb_ca_dir
        .to_str()
        .ok_or_else(|| super::super::invalid("fleet_tcb_ca_dir must be valid UTF-8"))?;
    super::validate::validate_host(host)?;
    super::validate::validate_absolute_clean_path(molten_bin_str, "molten_bin_path")?;
    super::validate::validate_absolute_clean_path(ca_dir_str, "fleet_tcb_ca_dir")?;

    let molten_bin_hash = super::validate::measure_regular_binary_path(molten_bin_path)?;
    let ca_dir = super::validate::open_regular_directory(fleet_tcb_ca_dir, "fleet_tcb_ca_dir")?;
    let pins_bytes = super::super::measure::read_regular_nofollow(
        &ca_dir,
        super::types::FLEET_TCB_PINS_FILE,
        super::types::FLEET_TCB_PINS_MAX_BYTES,
    )?;
    let verified_ca = super::pins::verify_fleet_tcb_ca_dir(&ca_dir, &pins_bytes)?;
    seal_mantle_trust_from_digests(
        &TrustDigestInputs {
            host,
            molten_bin_path: molten_bin_str,
            molten_bin_hash,
            fleet_tcb_ca_dir: ca_dir_str,
            fleet_tcb_pins_hash: verified_ca.pins_hash,
        },
        signing_key,
    )
}

fn looks_like_json_object(bytes: &[u8]) -> bool {
    bytes.iter().find(|byte| !byte.is_ascii_whitespace()) == Some(&b'{')
}

/// Admits a canonical `kamacite-preserves-packed-canonical-v2` `source-gate-trust` envelope
/// strictly through `noble-admit-core` + `&PinnedTrustRootSet` (`Ed25519TrustSignatureVerifier`),
/// then measures the executing/selected binary and verifies every pinned `.npkg v3` bundle inside
/// `fleet_tcb_ca_dir`.
///
/// Security invariant: NEVER trusts a public key deserialized from the envelope; cryptographic
/// verification executes strictly against the externally pinned `&PinnedTrustRootSet`.
pub fn admit_v2_envelope(
    envelope_bytes: &[u8],
    measurement: super::super::Measurement,
    pinned_roots: &molten_authority_shell::noble_admit::PinnedTrustRootSet,
) -> crate::failures::Result<super::super::Accepted> {
    admit_v2_envelope_with_fs(envelope_bytes, measurement, pinned_roots, &super::types::LiveMantleFs)
}

pub(in super::super) fn admit_v2_envelope_with_fs(
    envelope_bytes: &[u8],
    measurement: super::super::Measurement,
    pinned_roots: &molten_authority_shell::noble_admit::PinnedTrustRootSet,
    fs: &dyn MantleFs,
) -> crate::failures::Result<super::super::Accepted> {
    let admitted =
        molten_authority_shell::noble_admit::verify_source_gate_trust_ed25519_with_set(envelope_bytes, pinned_roots)
            .map_err(|error| {
                super::super::invalid(format!("mantle source-gate-trust v2 noble-admit-core admission denied: {error}"))
            })?;
    super::validate::validate_host(&admitted.claims.host)?;
    super::validate::validate_store_path(&admitted.claims.molten_bin_path, "molten_bin_path")?;
    super::validate::validate_store_path(&admitted.claims.fleet_tcb_ca_dir, "fleet_tcb_ca_dir")?;

    let actual_bin_hash = match measurement {
        super::super::Measurement::CurrentProcess => super::super::measure::executing_hash()?,
        super::super::Measurement::SelectedOutput => {
            fs.measure_selected_binary(std::path::Path::new(&admitted.claims.molten_bin_path))?
        }
    };
    let actual_bin_canonical =
        molten_preserves_core::kamacite_v2::CanonicalBlake3Hex::parse_bare(actual_bin_hash.to_hex().as_str())
            .map_err(|error| super::super::invalid(format!("non-canonical binary digest: {error}")))?;
    if !admitted.claims.molten_bin_blake3.ct_eq(&actual_bin_canonical) {
        return Err(super::super::invalid("mantle source trust v2 binary BLAKE3 digest mismatch"));
    }
    let executing_ref = crate::codec::content_ref_from_blake3_hash(actual_bin_hash);

    let ca_dir = fs.open_ca_dir(std::path::Path::new(&admitted.claims.fleet_tcb_ca_dir))?;
    let pins_bytes = super::super::measure::read_regular_nofollow(
        &ca_dir,
        super::types::FLEET_TCB_PINS_FILE,
        super::types::FLEET_TCB_PINS_MAX_BYTES,
    )?;
    let actual_pins_hash = blake3::hash(&pins_bytes);
    let actual_pins_canonical =
        molten_preserves_core::kamacite_v2::CanonicalBlake3Hex::parse_bare(actual_pins_hash.to_hex().as_str())
            .map_err(|error| super::super::invalid(format!("non-canonical fleet-tcb-pins digest: {error}")))?;
    if !admitted.claims.fleet_tcb_pins_blake3.ct_eq(&actual_pins_canonical) {
        return Err(super::super::invalid("mantle source trust v2 fleet-tcb-pins.json BLAKE3 digest mismatch"));
    }
    let verified_ca = super::pins::verify_fleet_tcb_ca_dir(&ca_dir, &pins_bytes)?;
    build_accepted_evidence_v2(envelope_bytes, &admitted, &executing_ref, &verified_ca)
}

pub(in super::super) struct V2FallbackContext<'a> {
    pub(in super::super) current_bin_hash: Option<blake3::Hash>,
    pub(in super::super) measurement: super::super::Measurement,
    pub(in super::super) pinned_roots: &'a molten_authority_shell::noble_admit::PinnedTrustRootSet,
    pub(in super::super) legacy_rollback_keys: Option<&'a [String]>,
}

/// Attempts daemon startup admission against canonical `source-gate-trust.v2.preserves` verified
/// through `noble-admit-core` + `&PinnedTrustRootSet`, falling back to generation-keyed
/// `source-gate-trust.<molten_b3_prefix16>.v2.preserves` when `current_bin_hash` is known (e.g.
/// `$PREV_GEN` rollback).
///
/// Legacy `.json` rollback compatibility is executed ONLY when `legacy_rollback_keys` is
/// explicitly `Some(...)`; when `None`, legacy `.json` is NEVER consulted and admission fails
/// closed.
pub(in super::super) fn admit_root_v2_with_generation_fallback(
    root: &crate::node_state::DirectoryRoot,
    context: &V2FallbackContext<'_>,
    fs: &dyn MantleFs,
) -> crate::failures::Result<super::super::Accepted> {
    let default_v2_path =
        crate::node_state::RelativePath::parse(molten_authority_shell::noble_admit::SOURCE_GATE_TRUST_V2_FILE)?;
    let primary_v2_err = if root.try_exists(&default_v2_path)? {
        let primary_bytes = root.read(&default_v2_path, super::types::SOURCE_GATE_TRUST_MAX_BYTES)?;
        match admit_v2_envelope_with_fs(&primary_bytes, context.measurement, context.pinned_roots, fs) {
            Ok(accepted) => return Ok(accepted),
            Err(err) => Some(err),
        }
    } else {
        None
    };

    if let Some(bin_hash) = context.current_bin_hash {
        let gen_v2_file = generation_keyed_trust_v2_filename(bin_hash);
        let gen_v2_path = crate::node_state::RelativePath::parse(&gen_v2_file)?;
        if root.try_exists(&gen_v2_path)? {
            let gen_bytes = root.read(&gen_v2_path, super::types::SOURCE_GATE_TRUST_MAX_BYTES)?;
            return admit_v2_envelope_with_fs(&gen_bytes, context.measurement, context.pinned_roots, fs);
        }
    }

    if let Some(trusted_legacy_keys) = context.legacy_rollback_keys {
        return admit_root_legacy_json_with_generation_fallback(
            root,
            context.current_bin_hash,
            context.measurement,
            trusted_legacy_keys,
            fs,
        );
    }

    match primary_v2_err {
        Some(err) => Err(err),
        None => Err(super::super::invalid(format!(
            "missing {} and no matching generation-keyed source-gate-trust.<prefix16>.v2.preserves found",
            molten_authority_shell::noble_admit::SOURCE_GATE_TRUST_V2_FILE
        ))),
    }
}

pub(in super::super) fn admit_measured(
    trust_bytes: &[u8],
    measurement: super::super::Measurement,
) -> crate::failures::Result<super::super::Accepted> {
    if !looks_like_json_object(trust_bytes) {
        let compiled_roots = load_compiled_pinned_trust_root_set()?;
        return admit_v2_envelope(trust_bytes, measurement, &compiled_roots);
    }
    let _parsed = parse_and_validate_mantle_trust(trust_bytes)?;
    let trusted_pubkeys = super::keys::load_operator_trusted_ed25519_public_keys()?;
    admit_measured_with_fs(trust_bytes, measurement, &trusted_pubkeys, &super::types::LiveMantleFs)
}

/// Attempts admission against `source-gate-trust.v2.preserves` (when compiled TCB anchors are
/// present) or legacy `source-gate-trust.json` for `$PREV_GEN` rollback compatibility, falling
/// back to the companion generation-keyed seal when `current_bin_hash` is known.
pub(in super::super) fn admit_root_with_generation_fallback(
    root: &crate::node_state::DirectoryRoot,
    current_bin_hash: Option<blake3::Hash>,
    measurement: super::super::Measurement,
    trusted_ed25519_public_keys: &[String],
    fs: &dyn MantleFs,
) -> crate::failures::Result<super::super::Accepted> {
    if !COMPILED_TCB_TRUST_ANCHORS.is_empty() {
        let compiled_roots = load_compiled_pinned_trust_root_set()?;
        return admit_root_v2_with_generation_fallback(
            root,
            &V2FallbackContext {
                current_bin_hash,
                measurement,
                pinned_roots: &compiled_roots,
                legacy_rollback_keys: Some(trusted_ed25519_public_keys),
            },
            fs,
        );
    }
    admit_root_legacy_json_with_generation_fallback(
        root,
        current_bin_hash,
        measurement,
        trusted_ed25519_public_keys,
        fs,
    )
}

fn admit_root_legacy_json_with_generation_fallback(
    root: &crate::node_state::DirectoryRoot,
    current_bin_hash: Option<blake3::Hash>,
    measurement: super::super::Measurement,
    trusted_ed25519_public_keys: &[String],
    fs: &dyn MantleFs,
) -> crate::failures::Result<super::super::Accepted> {
    let default_path = crate::node_state::RelativePath::parse(super::types::SOURCE_GATE_TRUST_FILE)?;
    let primary_err = if root.try_exists(&default_path)? {
        let primary_bytes = root.read(&default_path, super::types::SOURCE_GATE_TRUST_MAX_BYTES)?;
        match admit_measured_with_fs(&primary_bytes, measurement, trusted_ed25519_public_keys, fs) {
            Ok(accepted) => return Ok(accepted),
            Err(err) => Some(err),
        }
    } else {
        None
    };

    if let Some(bin_hash) = current_bin_hash {
        let gen_file = generation_keyed_trust_filename(bin_hash);
        let gen_path = crate::node_state::RelativePath::parse(&gen_file)?;
        if root.try_exists(&gen_path)? {
            let gen_bytes = root.read(&gen_path, super::types::SOURCE_GATE_TRUST_MAX_BYTES)?;
            return admit_measured_with_fs(&gen_bytes, measurement, trusted_ed25519_public_keys, fs);
        }
    }

    match primary_err {
        Some(err) => Err(err),
        None => Err(super::super::invalid(format!(
            "missing {} and no matching generation-keyed source-gate-trust.<prefix16>.json found",
            super::types::SOURCE_GATE_TRUST_FILE
        ))),
    }
}

pub(in super::super) fn admit_measured_with_fs(
    trust_bytes: &[u8],
    measurement: super::super::Measurement,
    trusted_ed25519_public_keys: &[String],
    fs: &dyn MantleFs,
) -> crate::failures::Result<super::super::Accepted> {
    let parsed = parse_and_validate_mantle_trust(trust_bytes)?;
    let allowlist = super::keys::PinnedEd25519Allowlist::from_hex_keys(trusted_ed25519_public_keys)?;
    let pinned_verifying_key = allowlist.lookup(&parsed.trust.ed25519_public_key)?;
    let message = super::keys::canonical_signing_message(
        &parsed.trust.host,
        &parsed.trust.molten_bin_path,
        &parsed.trust.molten_bin_blake3,
        &parsed.trust.fleet_tcb_ca_dir,
        &parsed.trust.fleet_tcb_pins_blake3,
    );
    pinned_verifying_key
        .verify_strict(message.as_bytes(), &parsed.signature)
        .map_err(|_| super::super::invalid("mantle source trust Ed25519 signature verification failed"))?;

    let actual_bin_hash = match measurement {
        super::super::Measurement::CurrentProcess => super::super::measure::executing_hash()?,
        super::super::Measurement::SelectedOutput => {
            fs.measure_selected_binary(std::path::Path::new(&parsed.trust.molten_bin_path))?
        }
    };
    if actual_bin_hash != parsed.expected_bin_hash {
        return Err(super::super::invalid("mantle source trust binary BLAKE3 digest mismatch"));
    }
    let executing_ref = crate::codec::content_ref_from_blake3_hash(actual_bin_hash);

    let ca_dir = fs.open_ca_dir(std::path::Path::new(&parsed.trust.fleet_tcb_ca_dir))?;
    let pins_bytes = super::super::measure::read_regular_nofollow(
        &ca_dir,
        super::types::FLEET_TCB_PINS_FILE,
        super::types::FLEET_TCB_PINS_MAX_BYTES,
    )?;
    let actual_pins_hash = blake3::hash(&pins_bytes);
    if actual_pins_hash != parsed.expected_pins_hash {
        return Err(super::super::invalid("mantle source trust fleet-tcb-pins.json BLAKE3 digest mismatch"));
    }
    let verified_ca = super::pins::verify_fleet_tcb_ca_dir(&ca_dir, &pins_bytes)?;
    build_accepted_evidence(trust_bytes, &parsed.trust, &executing_ref, &verified_ca)
}

fn parse_and_validate_mantle_trust(trust_bytes: &[u8]) -> crate::failures::Result<super::types::ParsedMantleTrust> {
    let trust: super::types::MantleTrust = serde_json::from_slice(trust_bytes)
        .map_err(|error| super::super::invalid(format!("mantle source trust parse failed: {error}")))?;
    if trust.schema != super::types::MANTLE_TRUST_SCHEMA {
        return Err(super::super::invalid("unsupported mantle source trust schema"));
    }
    super::validate::validate_host(&trust.host)?;
    super::validate::validate_store_path(&trust.molten_bin_path, "molten_bin_path")?;
    super::validate::validate_store_path(&trust.fleet_tcb_ca_dir, "fleet_tcb_ca_dir")?;

    let expected_bin_bytes = super::validate::decode_lower_hex::<32>(&trust.molten_bin_blake3, "molten_bin_blake3")?;
    let expected_pins_bytes =
        super::validate::decode_lower_hex::<32>(&trust.fleet_tcb_pins_blake3, "fleet_tcb_pins_blake3")?;
    let _parsed_key = super::validate::decode_ed25519_verifying_key(&trust.ed25519_public_key, "ed25519_public_key")?;
    let signature_bytes = super::validate::decode_lower_hex::<64>(&trust.signature_hex, "signature_hex")?;

    Ok(super::types::ParsedMantleTrust {
        trust,
        expected_bin_hash: blake3::Hash::from_bytes(expected_bin_bytes),
        expected_pins_hash: blake3::Hash::from_bytes(expected_pins_bytes),
        signature: ed25519_dalek::Signature::from_bytes(&signature_bytes),
    })
}

fn build_accepted_evidence(
    trust_bytes: &[u8],
    trust: &super::types::MantleTrust,
    executing_ref: &str,
    verified_ca: &super::types::VerifiedFleetTcbCaDir,
) -> crate::failures::Result<super::super::Accepted> {
    let pins_ref = crate::codec::content_ref_from_blake3_hash(verified_ca.pins_hash);
    let binding_ref = crate::codec::content_ref_from_bytes(trust_bytes);
    let mut bundle_records = Vec::with_capacity(verified_ca.verified_bundles.len());
    for bundle in &verified_ca.verified_bundles {
        let nld1_count_u64 =
            u64::try_from(bundle.nld1_entry_count).map_err(|_| super::super::invalid("npkg nld1 count overflow"))?;
        bundle_records.push(crate::codec::record("fleet-tcb-npkg-v3-bundle", vec![
            crate::codec::string(&bundle.filename),
            crate::codec::string(&bundle.blake3_ref),
            crate::codec::u64_value(bundle.size_bytes),
            crate::codec::u64_value(nld1_count_u64),
        ]));
    }
    let non_claims_record = crate::codec::record("mantle-source-gate-non-claims-v1", vec![
        crate::codec::record("nld1_cic_replayed", vec![crate::codec::bool_value(
            verified_ca.non_claims.nld1_cic_replayed,
        )]),
        crate::codec::record("lms_signature_verified", vec![crate::codec::bool_value(
            verified_ca.non_claims.lms_signature_verified,
        )]),
    ]);
    let gate_value = crate::codec::record("node-mantle-source-gate-v2", vec![
        crate::codec::string(super::types::MANTLE_TRUST_SCHEMA),
        crate::codec::string(super::types::MANTLE_PRODUCER_PROFILE),
        crate::codec::string(&trust.host),
        crate::codec::string(&trust.molten_bin_path),
        crate::codec::string(executing_ref),
        crate::codec::string(&trust.fleet_tcb_ca_dir),
        crate::codec::string(&pins_ref),
        crate::codec::string(&trust.ed25519_public_key),
        crate::codec::sequence(bundle_records),
        non_claims_record,
    ]);
    let gate_ref = crate::codec::canonical_hash(&gate_value)?;
    let validation_value = crate::codec::record("node-source-binding-validation-v2", vec![
        crate::codec::string(super::types::MANTLE_TRUST_SCHEMA),
        crate::codec::string(super::types::MANTLE_PRODUCER_PROFILE),
        crate::codec::string(&binding_ref),
        crate::codec::string(executing_ref),
        crate::codec::string(&gate_ref),
        crate::codec::string(&pins_ref),
    ]);
    let validation_ref = crate::codec::canonical_hash(&validation_value)?;
    Ok(super::super::Accepted {
        binding_ref,
        gate_ref,
        gate_value,
        validation_ref,
        validation_value,
    })
}

fn build_accepted_evidence_v2(
    envelope_bytes: &[u8],
    admitted: &molten_authority_shell::noble_admit::AdmittedSourceGateTrust,
    executing_ref: &str,
    verified_ca: &super::types::VerifiedFleetTcbCaDir,
) -> crate::failures::Result<super::super::Accepted> {
    let pins_ref = crate::codec::content_ref_from_blake3_hash(verified_ca.pins_hash);
    let binding_ref = crate::codec::content_ref_from_bytes(envelope_bytes);
    let mut bundle_records = Vec::with_capacity(verified_ca.verified_bundles.len());
    for bundle in &verified_ca.verified_bundles {
        let nld1_count_u64 =
            u64::try_from(bundle.nld1_entry_count).map_err(|_| super::super::invalid("npkg nld1 count overflow"))?;
        bundle_records.push(crate::codec::record("fleet-tcb-npkg-v3-bundle", vec![
            crate::codec::string(&bundle.filename),
            crate::codec::string(&bundle.blake3_ref),
            crate::codec::u64_value(bundle.size_bytes),
            crate::codec::u64_value(nld1_count_u64),
        ]));
    }
    let non_claims_record = crate::codec::record("mantle-source-gate-non-claims-v2", vec![
        crate::codec::record("nld1_cic_replayed", vec![crate::codec::bool_value(
            verified_ca.non_claims.nld1_cic_replayed,
        )]),
        crate::codec::record("lms_signature_verified", vec![crate::codec::bool_value(
            verified_ca.non_claims.lms_signature_verified,
        )]),
        crate::codec::record("asymmetric_signature_verified", vec![crate::codec::bool_value(
            admitted.non_claims.is_asymmetric_signature_verified,
        )]),
        crate::codec::record("legacy_json_fallback_used", vec![crate::codec::bool_value(
            admitted.non_claims.is_legacy_json_fallback_used,
        )]),
    ]);
    let gate_value = crate::codec::record("node-mantle-source-gate-v2-preserves", vec![
        crate::codec::string(molten_authority_shell::noble_admit::SOURCE_GATE_TRUST_ENVELOPE_SCHEMA),
        crate::codec::string(super::types::MANTLE_PRODUCER_PROFILE),
        crate::codec::string(&admitted.claims.host),
        crate::codec::string(&admitted.claims.molten_bin_path),
        crate::codec::string(executing_ref),
        crate::codec::string(&admitted.claims.fleet_tcb_ca_dir),
        crate::codec::string(&pins_ref),
        crate::codec::string(admitted.root_fingerprint.as_hex()),
        crate::codec::string(admitted.envelope_digest.as_hex()),
        crate::codec::sequence(bundle_records),
        non_claims_record,
    ]);
    let gate_ref = crate::codec::canonical_hash(&gate_value)?;
    let validation_value = crate::codec::record("node-source-binding-validation-v2", vec![
        crate::codec::string(molten_authority_shell::noble_admit::SOURCE_GATE_TRUST_ENVELOPE_SCHEMA),
        crate::codec::string(super::types::MANTLE_PRODUCER_PROFILE),
        crate::codec::string(&binding_ref),
        crate::codec::string(executing_ref),
        crate::codec::string(&gate_ref),
        crate::codec::string(&pins_ref),
    ]);
    let validation_ref = crate::codec::canonical_hash(&validation_value)?;
    Ok(super::super::Accepted {
        binding_ref,
        gate_ref,
        gate_value,
        validation_ref,
        validation_value,
    })
}

#[cfg(test)]
#[path = "v2tests.rs"]
mod v2tests;
