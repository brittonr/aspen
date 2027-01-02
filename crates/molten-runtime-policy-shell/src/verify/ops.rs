pub use molten_authority_shell::noble_admit::SOURCE_GATE_TRUST_ENVELOPE_DOMAIN;
pub use molten_authority_shell::noble_admit::SOURCE_GATE_TRUST_ENVELOPE_SCHEMA;
pub use molten_authority_shell::noble_admit::build_compiled_pinned_trust_root_set;
pub use molten_authority_shell::noble_admit::build_pinned_trust_root_set_with_attested_stores;
pub use molten_authority_shell::noble_admit::generation_keyed_source_gate_trust_v2_filename;

use super::types::*;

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

/// Expected host and canonical binary digest for [`admit_source_gate_trust_for_host_and_binary`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HostBinaryExpectation<'a> {
    pub expected_host: &'a str,
    pub expected_molten_bin_blake3: &'a str,
}

/// Strictly verifies a canonical `kamacite-preserves-packed-canonical-v2` `source-gate-trust`
/// envelope against `pinned_roots` AND binds the admitted claims to `expectation.expected_host`
/// and canonical lowercase 64-hex `expectation.expected_molten_bin_blake3` in constant time.
pub fn admit_source_gate_trust_for_host_and_binary(
    envelope_bytes: &[u8],
    expectation: HostBinaryExpectation<'_>,
    pinned_roots: &PinnedTrustRootSet,
) -> Result<AdmittedSourceGateTrust> {
    let HostBinaryExpectation {
        expected_host,
        expected_molten_bin_blake3,
    } = expectation;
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
    debug_assert_eq!(admitted.claims.host, expected_host);
    debug_assert!(admitted.claims.molten_bin_blake3.ct_eq(&expected_bin));
    Ok(admitted)
}

/// Strictly non-admitting `--legacy-audit` diagnostic for legacy JSON `source-gate-trust.json`.
pub fn inspect_legacy_source_gate_trust_audit_only(raw_bytes: &[u8]) -> LegacyAuditDiagnostic {
    molten_authority_shell::noble_admit::audit_legacy_source_gate_trust_json_only(raw_bytes)
}
