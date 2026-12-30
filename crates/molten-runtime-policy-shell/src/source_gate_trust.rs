//! Runtime policy admission boundary for `kamacite-preserves-packed-canonical-v2`
//! `source-gate-trust` envelopes strictly verified against externally pinned [`PinnedTrustRoot`]
//! anchors.
//!
//! Legacy JSON files are NEVER admitted here; [`inspect_legacy_source_gate_trust_audit_only`] is
//! strictly diagnostic and cannot yield an [`AdmittedSourceGateTrust`] witness.
// r[impl molten.trust.noble_admit_core_and_pinned_trust_root]
// r[impl molten.preserves.kamacite_envelope_canonical_v2]

pub use molten_authority_shell::noble_admit::AdmittedSourceGateTrust;
pub use molten_authority_shell::noble_admit::CompiledTrustAnchor;
pub use molten_authority_shell::noble_admit::Ed25519TrustSignatureVerifier;
pub use molten_authority_shell::noble_admit::LegacyAuditDiagnostic;
pub use molten_authority_shell::noble_admit::NobleAdmitError;
pub use molten_authority_shell::noble_admit::PinnedTrustRoot;
pub use molten_authority_shell::noble_admit::PinnedTrustRootSet;
pub use molten_authority_shell::noble_admit::SOURCE_GATE_TRUST_ENVELOPE_DOMAIN;
pub use molten_authority_shell::noble_admit::SOURCE_GATE_TRUST_ENVELOPE_SCHEMA;
pub use molten_authority_shell::noble_admit::SOURCE_GATE_TRUST_V2_FILE;
pub use molten_authority_shell::noble_admit::SignatureScheme;
pub use molten_authority_shell::noble_admit::SourceGateTrustClaims;
pub use molten_authority_shell::noble_admit::TrustAnchorOrigin;
pub use molten_authority_shell::noble_admit::build_compiled_pinned_trust_root_set;
pub use molten_authority_shell::noble_admit::build_pinned_trust_root_set_with_attested_stores;
pub use molten_authority_shell::noble_admit::generation_keyed_source_gate_trust_v2_filename;

type Failure = molten_node_host::error::Failure;
type Result<T> = molten_node_host::error::Result<T>;

/// Strictly verifies a canonical `kamacite-preserves-packed-canonical-v2` `source-gate-trust`
/// envelope against a single externally pinned [`PinnedTrustRoot`].
pub fn admit_source_gate_trust_v2(
    envelope_bytes: &[u8],
    pinned_root: &PinnedTrustRoot,
) -> Result<AdmittedSourceGateTrust> {
    molten_authority_shell::noble_admit::verify_source_gate_trust_ed25519(envelope_bytes, pinned_root)
        .map_err(|error| Failure::invalid_harness(format!("source-gate-trust v2 admission denied: {error}")))
}

/// Strictly verifies a canonical `kamacite-preserves-packed-canonical-v2` `source-gate-trust`
/// envelope against a bounded [`PinnedTrustRootSet`].
pub fn admit_source_gate_trust_v2_with_set(
    envelope_bytes: &[u8],
    pinned_roots: &PinnedTrustRootSet,
) -> Result<AdmittedSourceGateTrust> {
    molten_authority_shell::noble_admit::verify_source_gate_trust_ed25519_with_set(envelope_bytes, pinned_roots)
        .map_err(|error| Failure::invalid_harness(format!("source-gate-trust v2 admission denied: {error}")))
}

/// Strictly verifies a canonical `kamacite-preserves-packed-canonical-v2` `source-gate-trust`
/// envelope against `pinned_roots` AND binds the admitted claims to `expected_host` and canonical
/// lowercase 64-hex `expected_molten_bin_blake3` in constant time.
pub fn admit_source_gate_trust_for_host_and_binary(
    envelope_bytes: &[u8],
    expected_host: &str,
    expected_molten_bin_blake3: &str,
    pinned_roots: &PinnedTrustRootSet,
) -> Result<AdmittedSourceGateTrust> {
    let expected_bin =
        molten_preserves_core::kamacite_v2::CanonicalBlake3Hex::parse_bare(expected_molten_bin_blake3)
            .map_err(|error| Failure::invalid_harness(format!("invalid expected molten_bin_blake3: {error}")))?;
    let admitted = admit_source_gate_trust_v2_with_set(envelope_bytes, pinned_roots)?;
    if admitted.claims.host != expected_host {
        return Err(Failure::invalid_harness(format!(
            "source-gate-trust v2 host mismatch: expected `{expected_host}`, got `{}`",
            admitted.claims.host
        )));
    }
    if !admitted.claims.molten_bin_blake3.ct_eq(&expected_bin) {
        return Err(Failure::invalid_harness(format!(
            "source-gate-trust v2 binary digest mismatch: expected `{}`, got `{}`",
            expected_bin.as_hex(),
            admitted.claims.molten_bin_blake3.as_hex()
        )));
    }
    Ok(admitted)
}

/// Strictly non-admitting `--legacy-audit` diagnostic for legacy JSON `source-gate-trust.json`.
pub fn inspect_legacy_source_gate_trust_audit_only(raw_bytes: &[u8]) -> LegacyAuditDiagnostic {
    molten_authority_shell::noble_admit::audit_legacy_source_gate_trust_json_only(raw_bytes)
}

#[cfg(test)]
mod tests {

    use super::*;

    fn test_signing_key(seed_byte: u8) -> molten_authority_shell::noble_admit::Ed25519SigningKey {
        molten_authority_shell::noble_admit::Ed25519SigningKey::from_bytes(&[seed_byte; 32])
    }

    fn pinned_root_set() -> PinnedTrustRootSet {
        static POLICY_ROOT_PK: std::sync::OnceLock<[u8; 32]> = std::sync::OnceLock::new();
        let pk = POLICY_ROOT_PK.get_or_init(|| test_signing_key(0x41).verifying_key().to_bytes());
        let root = PinnedTrustRoot::from_compiled_anchor("policy-shell-compiled-root", pk).expect("compiled root");
        PinnedTrustRootSet::from_pinned_roots(vec![root]).expect("pinned root set")
    }

    // r[verify molten.trust.noble_admit_core_and_pinned_trust_root]
    #[test]
    fn runtime_policy_shell_admits_pinned_v2_and_rejects_self_signed_mismatch_and_legacy_json() {
        let operator_key = test_signing_key(0x41);
        let attacker_key = test_signing_key(0x99);
        let roots = pinned_root_set();
        let bin_digest = molten_preserves_core::kamacite_v2::CanonicalBlake3Hex::of_bytes(b"runtime-policy-molten-bin");

        let valid = molten_authority_shell::noble_admit::sign_and_seal_source_gate_trust_envelope(
            molten_authority_shell::noble_admit::SourceGateTrustSignInput {
                host: "aspen2",
                molten_bin_path: "/run/current-system/sw/bin/molten",
                molten_bin_blake3: bin_digest.clone(),
                fleet_tcb_ca_dir: "/etc/onixos/fleet-tcb-ca-path",
                fleet_tcb_pins_blake3: molten_preserves_core::kamacite_v2::CanonicalBlake3Hex::of_bytes(b"pins"),
            },
            &operator_key,
        )
        .expect("seal valid");

        let admitted =
            admit_source_gate_trust_for_host_and_binary(valid.canonical_bytes(), "aspen2", bin_digest.as_hex(), &roots)
                .expect("admit valid");
        assert_eq!(admitted.signature_scheme, SignatureScheme::Ed25519Strict);
        assert!(admitted.non_claims.is_asymmetric_signature_verified);
        assert!(!admitted.non_claims.is_legacy_json_fallback_used);

        // Host mismatch fails closed.
        let host_err =
            admit_source_gate_trust_for_host_and_binary(valid.canonical_bytes(), "aspen3", bin_digest.as_hex(), &roots)
                .expect_err("host mismatch denies");
        assert!(host_err.to_string().contains("host mismatch"));

        // Binary digest mismatch fails closed.
        let other_bin = molten_preserves_core::kamacite_v2::CanonicalBlake3Hex::of_bytes(b"other-bin");
        let bin_err =
            admit_source_gate_trust_for_host_and_binary(valid.canonical_bytes(), "aspen2", other_bin.as_hex(), &roots)
                .expect_err("binary digest mismatch denies");
        assert!(bin_err.to_string().contains("binary digest mismatch"));

        // Self-signed attacker envelope fails closed.
        let attacker = molten_authority_shell::noble_admit::sign_and_seal_source_gate_trust_envelope(
            molten_authority_shell::noble_admit::SourceGateTrustSignInput {
                host: "aspen2",
                molten_bin_path: "/run/current-system/sw/bin/molten",
                molten_bin_blake3: bin_digest.clone(),
                fleet_tcb_ca_dir: "/etc/onixos/fleet-tcb-ca-path",
                fleet_tcb_pins_blake3: molten_preserves_core::kamacite_v2::CanonicalBlake3Hex::of_bytes(b"pins"),
            },
            &attacker_key,
        )
        .expect("seal attacker");
        assert!(admit_source_gate_trust_v2_with_set(attacker.canonical_bytes(), &roots).is_err());

        // Legacy JSON never admits; read-only audit reports is_admitted=false.
        let legacy = br#"{"schema":"molten-node-source-trust-v2-mantle","host":"aspen2"}"#;
        assert!(admit_source_gate_trust_v2_with_set(legacy, &roots).is_err());
        let diag = inspect_legacy_source_gate_trust_audit_only(legacy);
        assert!(!diag.is_admitted);
        assert!(diag.is_utf8_json_object);
    }
}
