//! Canonical Preserves handshake and denial receipt projection for hybrid PQ mesh sessions.

/// Canonical schema tag for hybrid PQ mesh handshake denial receipts.
pub const HYBRID_PQ_DENIAL_RECEIPT_SCHEMA: &str = "molten.transport.hybrid-pq-denial-receipt.v1";

const HYBRID_PQ_DENIAL_DOMAIN: &str = "molten.transport.hybrid-pq-denial-receipt.v1";

/// Project a redacted [`HybridPqHandshakeReceipt`] into a canonical Preserves `IOValue` with
/// explicit [`HYBRID_PQ_NON_CLAIMS`] and zero secret key material.
#[must_use]
pub fn project_hybrid_pq_handshake_receipt(
    receipt: &molten_core::fabric_transport::HybridPqHandshakeReceipt,
) -> preserves::IOValue {
    let non_claims: Vec<preserves::IOValue> = molten_core::fabric_transport::HYBRID_PQ_NON_CLAIMS
        .iter()
        .map(|nc| molten_preserves_shell::string(non_claim_str(*nc)))
        .collect();
    molten_preserves_shell::record("hybrid-pq-handshake-receipt-v1", vec![
        molten_preserves_shell::string(&receipt.schema),
        kv("suite-id", molten_preserves_shell::string(&receipt.suite_id)),
        kv("alpn", molten_preserves_shell::string(&receipt.protocol_alpn)),
        kv("protocol-version", molten_preserves_shell::u64_value(u64::from(receipt.protocol_version))),
        kv("local-endpoint-id", molten_preserves_shell::string(&receipt.local_endpoint_id)),
        kv("remote-endpoint-id", molten_preserves_shell::string(&receipt.remote_endpoint_id)),
        kv("transcript-ref", molten_preserves_shell::string(&receipt.transcript_ref)),
        kv("bundle-digest-ref", molten_preserves_shell::string(&receipt.bundle_digest_ref)),
        kv("bundle-proof-ref", molten_preserves_shell::string(&receipt.bundle_proof_ref)),
        kv("receipt-ref", molten_preserves_shell::string(&receipt.receipt_ref)),
        kv("non-claims", molten_preserves_shell::sequence(non_claims)),
    ])
}

/// Build a canonical Preserves denial receipt for a rejected hybrid PQ bundle or handshake.
#[must_use]
pub fn build_hybrid_pq_denial(
    issue: molten_core::fabric_transport::HybridPqIssue,
    detail: &str,
) -> super::HybridPqDenialReceipt {
    let value = molten_preserves_shell::record("hybrid-pq-denial-receipt-v1", vec![
        molten_preserves_shell::string(HYBRID_PQ_DENIAL_RECEIPT_SCHEMA),
        kv("suite-id", molten_preserves_shell::string(molten_core::fabric_transport::HYBRID_PQ_SUITE_ID)),
        kv("issue-code", molten_preserves_shell::string(issue.code())),
        kv("detail", molten_preserves_shell::string(detail)),
    ]);
    let receipt_ref = molten_preserves_shell::canonical_hash(&value).unwrap_or_else(|_| {
        molten_preserves_core::identity::domain_ref(HYBRID_PQ_DENIAL_DOMAIN, issue.code().as_bytes()).into_string()
    });
    super::HybridPqDenialReceipt {
        issue,
        detail: detail.to_owned(),
        receipt_ref,
        value,
    }
}

const fn non_claim_str(nc: molten_core::fabric_transport::HybridPqNonClaim) -> &'static str {
    match nc {
        molten_core::fabric_transport::HybridPqNonClaim::NoInCrateMlKem1024Implementation => "no-in-crate-ml-kem-1024",
        molten_core::fabric_transport::HybridPqNonClaim::NoInCrateMlDsa87Implementation => "no-in-crate-ml-dsa-87",
        molten_core::fabric_transport::HybridPqNonClaim::NoInCrateStatefulLmsHssSigning => "no-in-crate-stateful-lms-hss",
        molten_core::fabric_transport::HybridPqNonClaim::RequiresAdmittedNpkgV3CryptoPortForLiveCrypto => {
            "requires-admitted-npkg-v3-crypto-port"
        }
        molten_core::fabric_transport::HybridPqNonClaim::StatefulLmsHssRequiresPersistentMonotonicNonRollbackCounter => {
            "lms-hss-requires-persistent-monotonic-counter"
        }
        molten_core::fabric_transport::HybridPqNonClaim::InMemoryLmsHighWaterResetsOnRestartWithoutPersistentStore => {
            "in-memory-lms-high-water-resets-on-restart"
        }
    }
}

fn kv(label: &'static str, value: preserves::IOValue) -> preserves::IOValue {
    molten_preserves_shell::record(label, vec![value])
}
