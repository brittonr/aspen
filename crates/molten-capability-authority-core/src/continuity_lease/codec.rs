//! Canonical Preserves receipt and delegation builders for `onix.mesh.lease.v1` leases.

use super::*;

pub(super) struct LeaseGrantContext<'a> {
    pub parent: &'a ParentContinuityDelegation,
    pub request: &'a LeaseRequestAssertion,
    pub witness: &'a crate::zero_trust::attestation::VerifiedHardwareAttestationWitness,
    pub request_digest_ref: &'a str,
    pub now_secs: u64,
}

fn encode_delegation_value(
    ctx: &LeaseGrantContext<'_>,
    target_ports: &[alloc::string::String],
    operation_classes: &[alloc::string::String],
    caveats: &[alloc::string::String],
) -> molten_preserves_core::model::PackedValue {
    molten_preserves_core::build::record("onix-mesh-lease-delegation-v1", alloc::vec![
        molten_preserves_core::build::record("parent-delegation-ref", alloc::vec![
            molten_preserves_core::build::string(&ctx.parent.delegation_ref)
        ]),
        molten_preserves_core::build::record("issuer-ref", alloc::vec![molten_preserves_core::build::string(
            &ctx.parent.issuer_ref
        )]),
        molten_preserves_core::build::record("holder-ref", alloc::vec![molten_preserves_core::build::string(
            &ctx.request.holder_ref
        )]),
        molten_preserves_core::build::record("target-ports", alloc::vec![molten_preserves_core::build::sequence(
            target_ports.iter().map(molten_preserves_core::build::string).collect()
        )]),
        molten_preserves_core::build::record("namespace-scope", alloc::vec![molten_preserves_core::build::string(
            &ctx.request.namespace_scope
        )]),
        molten_preserves_core::build::record("operation-classes", alloc::vec![molten_preserves_core::build::sequence(
            operation_classes.iter().map(molten_preserves_core::build::string).collect(),
        )]),
        molten_preserves_core::build::record("max-bytes", alloc::vec![molten_preserves_core::build::u64_value(
            ctx.request.max_bytes
        )]),
        molten_preserves_core::build::record("max-items", alloc::vec![molten_preserves_core::build::u64_value(
            ctx.request.max_items
        )]),
        molten_preserves_core::build::record("issued-at-secs", alloc::vec![molten_preserves_core::build::u64_value(
            ctx.now_secs
        )]),
        molten_preserves_core::build::record("expires-at-secs", alloc::vec![molten_preserves_core::build::u64_value(
            ctx.request.expires_at_secs
        )]),
        molten_preserves_core::build::record("caveats", alloc::vec![molten_preserves_core::build::sequence(
            caveats.iter().map(molten_preserves_core::build::string).collect()
        )]),
        molten_preserves_core::build::record("revocation-ref", alloc::vec![molten_preserves_core::build::string(
            &ctx.request.revocation_ref
        )]),
        molten_preserves_core::build::record("attestation-root", alloc::vec![molten_preserves_core::build::string(
            ctx.witness.root_kind().as_str()
        )]),
        molten_preserves_core::build::record("attestation-digest-ref", alloc::vec![
            molten_preserves_core::build::string(ctx.witness.attestation_digest_ref())
        ]),
    ])
}

fn encode_grant_receipt_value(
    ctx: &LeaseGrantContext<'_>,
    lease_ref: &str,
) -> molten_preserves_core::model::PackedValue {
    molten_preserves_core::build::record("onix-mesh-lease-grant-receipt-v1", alloc::vec![
        molten_preserves_core::build::string(molten_core::fabric::MESH_LEASE_GRANT_RECEIPT_SCHEMA_REF),
        molten_preserves_core::build::record("decision", alloc::vec![molten_preserves_core::build::string("pass")]),
        molten_preserves_core::build::record("lease-ref", alloc::vec![molten_preserves_core::build::string(lease_ref)]),
        molten_preserves_core::build::record("request-digest-ref", alloc::vec![molten_preserves_core::build::string(
            ctx.request_digest_ref
        )]),
        molten_preserves_core::build::record("parent-delegation-ref", alloc::vec![
            molten_preserves_core::build::string(&ctx.parent.delegation_ref)
        ]),
        molten_preserves_core::build::record("holder-ref", alloc::vec![molten_preserves_core::build::string(
            &ctx.request.holder_ref
        )]),
        molten_preserves_core::build::record("revocation-ref", alloc::vec![molten_preserves_core::build::string(
            &ctx.request.revocation_ref
        )]),
        molten_preserves_core::build::record("expires-at-secs", alloc::vec![molten_preserves_core::build::u64_value(
            ctx.request.expires_at_secs
        )]),
        molten_preserves_core::build::record("attestation-root", alloc::vec![molten_preserves_core::build::string(
            ctx.witness.root_kind().as_str()
        )]),
        molten_preserves_core::build::record("attestation-digest-ref", alloc::vec![
            molten_preserves_core::build::string(ctx.witness.attestation_digest_ref())
        ]),
    ])
}

pub(super) fn build_admitted_lease(ctx: &LeaseGrantContext<'_>) -> AdmittedContinuityLease {
    let target_ports = super::checks::sorted_dedup_strings(&ctx.request.target_ports);
    let operation_classes = super::checks::sorted_dedup_strings(&ctx.request.operation_classes);
    let caveats = super::checks::sorted_dedup_strings(&ctx.request.caveats);
    let mut revocation_chain_refs = ctx.parent.revocation_chain_refs.clone();
    revocation_chain_refs.push(ctx.request.revocation_ref.clone());
    revocation_chain_refs.sort();
    revocation_chain_refs.dedup();

    let lease_val = encode_delegation_value(ctx, &target_ports, &operation_classes, &caveats);
    let lease_ref = molten_preserves_core::build::canonical_hash(&lease_val);
    let receipt_val = encode_grant_receipt_value(ctx, &lease_ref);
    let receipt_ref = molten_preserves_core::build::canonical_hash(&receipt_val);
    debug_assert!(!lease_ref.is_empty());
    debug_assert!(!receipt_ref.is_empty());

    let delegation = AttenuatedContinuityLeaseDelegation {
        lease_ref: lease_ref.clone(),
        parent_delegation_ref: ctx.parent.delegation_ref.clone(),
        issuer_ref: ctx.parent.issuer_ref.clone(),
        holder_ref: ctx.request.holder_ref.clone(),
        target_ports,
        namespace_scope: ctx.request.namespace_scope.clone(),
        operation_classes,
        max_bytes: ctx.request.max_bytes,
        max_items: ctx.request.max_items,
        issued_at_secs: ctx.now_secs,
        expires_at_secs: ctx.request.expires_at_secs,
        caveats,
        revocation_ref: ctx.request.revocation_ref.clone(),
        revocation_chain_refs,
        attestation_root: ctx.witness.root_kind(),
        attestation_digest_ref: alloc::string::String::from(ctx.witness.attestation_digest_ref()),
    };
    let receipt = ContinuityLeaseReceipt {
        schema: alloc::string::String::from(molten_core::fabric::MESH_LEASE_GRANT_RECEIPT_SCHEMA_REF),
        decision: alloc::string::String::from("pass"),
        lease_ref,
        request_digest_ref: alloc::string::String::from(ctx.request_digest_ref),
        parent_delegation_ref: ctx.parent.delegation_ref.clone(),
        holder_ref: ctx.request.holder_ref.clone(),
        revocation_ref: ctx.request.revocation_ref.clone(),
        expires_at_secs: ctx.request.expires_at_secs,
        attestation_root: ctx.witness.root_kind(),
        attestation_digest_ref: alloc::string::String::from(ctx.witness.attestation_digest_ref()),
        value: receipt_val,
        receipt_ref,
    };
    AdmittedContinuityLease { delegation, receipt }
}

pub(super) fn build_denial_receipt(kind: ContinuityLeaseDenialKind, request_digest_ref: &str) -> ContinuityLeaseDenial {
    let value = molten_preserves_core::build::record("onix-mesh-lease-denial-receipt-v1", alloc::vec![
        molten_preserves_core::build::string(MESH_LEASE_DENIAL_RECEIPT_SCHEMA_REF),
        molten_preserves_core::build::record("decision", alloc::vec![molten_preserves_core::build::string("deny")]),
        molten_preserves_core::build::record("reason-code", alloc::vec![molten_preserves_core::build::string(
            kind.code()
        )]),
        molten_preserves_core::build::record("request-digest-ref", alloc::vec![molten_preserves_core::build::string(
            request_digest_ref
        )]),
    ]);
    let receipt_ref = molten_preserves_core::build::canonical_hash(&value);
    debug_assert!(!kind.code().is_empty());
    debug_assert!(!receipt_ref.is_empty());
    ContinuityLeaseDenial {
        kind,
        schema: alloc::string::String::from(MESH_LEASE_DENIAL_RECEIPT_SCHEMA_REF),
        decision: alloc::string::String::from("deny"),
        request_digest_ref: alloc::string::String::from(request_digest_ref),
        value,
        receipt_ref,
    }
}
