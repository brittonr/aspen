//! Runtime policy admission boundary for `kamacite-preserves-packed-canonical-v2`
//! `source-gate-trust` envelopes strictly verified against externally pinned [`PinnedTrustRoot`]
//! anchors.
//!
//! Legacy JSON files are NEVER admitted here; [`inspect_legacy_source_gate_trust_audit_only`] is
//! strictly diagnostic and cannot yield an [`AdmittedSourceGateTrust`] witness.
// r[impl molten.trust.noble_admit_core_and_pinned_trust_root]
// r[impl molten.preserves.kamacite_envelope_canonical_v2]

mod ops;
mod types;

pub use self::ops::*;
pub use self::types::*;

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
    fn source_gate_admits_pinned_v2_and_rejects_self_signed_mismatch_and_legacy_json() {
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

        let admitted = admit_source_gate_trust_for_host_and_binary(
            valid.canonical_bytes(),
            HostBinaryExpectation {
                expected_host: "aspen2",
                expected_molten_bin_blake3: bin_digest.as_hex(),
            },
            &roots,
        )
        .expect("admit valid");
        assert_eq!(admitted.signature_scheme, SignatureScheme::Ed25519Strict);
        assert!(admitted.non_claims.is_asymmetric_signature_verified);
        assert!(!admitted.non_claims.is_legacy_json_fallback_used);

        // Host mismatch fails closed.
        let host_err = admit_source_gate_trust_for_host_and_binary(
            valid.canonical_bytes(),
            HostBinaryExpectation {
                expected_host: "aspen3",
                expected_molten_bin_blake3: bin_digest.as_hex(),
            },
            &roots,
        )
        .expect_err("host mismatch denies");
        assert!(host_err.to_string().contains("host mismatch"));

        // Binary digest mismatch fails closed.
        let other_bin = molten_preserves_core::kamacite_v2::CanonicalBlake3Hex::of_bytes(b"other-bin");
        let bin_err = admit_source_gate_trust_for_host_and_binary(
            valid.canonical_bytes(),
            HostBinaryExpectation {
                expected_host: "aspen2",
                expected_molten_bin_blake3: other_bin.as_hex(),
            },
            &roots,
        )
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
