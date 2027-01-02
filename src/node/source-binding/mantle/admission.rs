//! Mantle trust sealing, canonical Preserves v2 `noble-admit-core` admission pinned to
//! `&PinnedTrustRootSet`, generation-keyed rollback fallback, and accepted evidence receipts.

// pqc-interop-quarantine: molten-node-source-trust-v2-mantle Ed25519 operator signing and admission
// interop

// r[impl molten.trust.noble_admit_core_and_pinned_trust_root]
// r[impl molten.preserves.kamacite_envelope_canonical_v2]

#[path = "admission/compat.rs"]
mod compat;
#[path = "admission/receipts.rs"]
mod receipts;

pub(in super::super) use compat::*;

use super::types::MantleFs;

/// Borrowed fields forming the canonical signing message for `molten-node-source-trust-v2-mantle`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SigningMessageInput<'a> {
    pub host: &'a str,
    pub molten_bin_path: &'a str,
    pub molten_bin_blake3: &'a str,
    pub fleet_tcb_ca_dir: &'a str,
    pub fleet_tcb_pins_blake3: &'a str,
}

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
    super::verify::validate_host(inputs.host)?;
    super::verify::validate_absolute_clean_path(inputs.molten_bin_path, crate::codec::FieldLabel("molten_bin_path"))?;
    super::verify::validate_absolute_clean_path(inputs.fleet_tcb_ca_dir, crate::codec::FieldLabel("fleet_tcb_ca_dir"))?;
    let molten_bin_blake3 = inputs.molten_bin_hash.to_hex().to_string();
    let fleet_tcb_pins_blake3 = inputs.fleet_tcb_pins_hash.to_hex().to_string();
    let ed25519_public_key = hex::encode(signing_key.verifying_key().to_bytes());
    let message = super::signers::canonical_signing_message(SigningMessageInput {
        host: inputs.host,
        molten_bin_path: inputs.molten_bin_path,
        molten_bin_blake3: &molten_bin_blake3,
        fleet_tcb_ca_dir: inputs.fleet_tcb_ca_dir,
        fleet_tcb_pins_blake3: &fleet_tcb_pins_blake3,
    });
    let signature = ed25519_dalek::Signer::sign(signing_key, message.as_bytes());
    let signature_hex = hex::encode(signature.to_bytes());
    debug_assert_eq!(molten_bin_blake3.len(), 64);
    debug_assert_eq!(signature_hex.len(), 128);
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
    super::verify::validate_host(host)?;
    super::verify::validate_absolute_clean_path(molten_bin_str, crate::codec::FieldLabel("molten_bin_path"))?;
    super::verify::validate_absolute_clean_path(ca_dir_str, crate::codec::FieldLabel("fleet_tcb_ca_dir"))?;

    let molten_bin_hash = super::verify::measure_regular_binary_path(molten_bin_path)?;
    let ca_dir = super::verify::open_regular_directory(fleet_tcb_ca_dir, "fleet_tcb_ca_dir")?;
    let pins_bytes = super::super::measure::read_regular_nofollow(
        &ca_dir,
        super::types::FLEET_TCB_PINS_FILE,
        super::types::FLEET_TCB_PINS_MAX_BYTES,
    )?;
    let verified_ca = super::anchors::verify_fleet_tcb_ca_dir(&ca_dir, &pins_bytes)?;
    debug_assert!(!molten_bin_str.is_empty());
    debug_assert!(!verified_ca.verified_bundles.is_empty());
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

/// Admits a canonical `kamacite-preserves-packed-canonical-v2` `source-gate-trust` envelope
/// strictly through `noble-admit-core` + `&PinnedTrustRootSet` (`Ed25519TrustSignatureVerifier`),
/// then measures the executing/selected binary and verifies every pinned `.npkg v3` bundle inside
/// `fleet_tcb_ca_dir`.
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
    super::verify::validate_host(&admitted.claims.host)?;
    super::verify::validate_store_path(&admitted.claims.molten_bin_path, crate::codec::FieldLabel("molten_bin_path"))?;
    super::verify::validate_store_path(
        &admitted.claims.fleet_tcb_ca_dir,
        crate::codec::FieldLabel("fleet_tcb_ca_dir"),
    )?;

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
    debug_assert!(admitted.claims.molten_bin_blake3.ct_eq(&actual_bin_canonical));
    debug_assert!(admitted.claims.fleet_tcb_pins_blake3.ct_eq(&actual_pins_canonical));
    let verified_ca = super::anchors::verify_fleet_tcb_ca_dir(&ca_dir, &pins_bytes)?;
    receipts::build_accepted_evidence_v2(envelope_bytes, &admitted, &executing_ref, &verified_ca)
}

pub(in super::super) struct V2FallbackContext<'a> {
    pub(in super::super) current_bin_hash: Option<blake3::Hash>,
    pub(in super::super) measurement: super::super::Measurement,
    pub(in super::super) pinned_roots: &'a molten_authority_shell::noble_admit::PinnedTrustRootSet,
    pub(in super::super) legacy_rollback_keys: Option<&'a [String]>,
}

/// Attempts daemon startup admission against canonical `source-gate-trust.v2.preserves` verified
/// through `noble-admit-core` + `&PinnedTrustRootSet`, falling back to generation-keyed
/// `source-gate-trust.<molten_b3_prefix16>.v2.preserves` when `current_bin_hash` is known.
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
            Ok(accepted) => {
                debug_assert!(!accepted.validation_ref.is_empty());
                return Ok(accepted);
            }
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
        return compat::admit_root_legacy_json_with_generation_fallback(
            root,
            context.current_bin_hash,
            context.measurement,
            trusted_legacy_keys,
            fs,
        );
    }

    debug_assert!(context.legacy_rollback_keys.is_none());
    match primary_v2_err {
        Some(err) => Err(err),
        None => Err(super::super::invalid(format!(
            "missing {} and no matching generation-keyed source-gate-trust.<prefix16>.v2.preserves found",
            molten_authority_shell::noble_admit::SOURCE_GATE_TRUST_V2_FILE
        ))),
    }
}

#[cfg(test)]
#[path = "v2tests/mod.rs"]
mod v2tests;
