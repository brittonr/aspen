//! Accepted Mantle source-gate evidence receipts for legacy JSON and canonical Preserves v2.

fn encode_bundle_records(
    verified_ca: &super::super::types::VerifiedFleetTcbCaDir,
) -> crate::failures::Result<Vec<preserves::IOValue>> {
    let mut bundle_records = Vec::with_capacity(verified_ca.verified_bundles.len());
    for bundle in &verified_ca.verified_bundles {
        let nld1_count_u64 = u64::try_from(bundle.nld1_entry_count)
            .map_err(|_| super::super::super::invalid("npkg nld1 count overflow"))?;
        bundle_records.push(crate::codec::record("fleet-tcb-npkg-v3-bundle", vec![
            crate::codec::string(&bundle.filename),
            crate::codec::string(&bundle.blake3_ref),
            crate::codec::u64_value(bundle.size_bytes),
            crate::codec::u64_value(nld1_count_u64),
        ]));
    }
    Ok(bundle_records)
}

pub(super) fn build_accepted_evidence(
    trust_bytes: &[u8],
    trust: &super::super::types::MantleTrust,
    executing_ref: &str,
    verified_ca: &super::super::types::VerifiedFleetTcbCaDir,
) -> crate::failures::Result<super::super::super::Accepted> {
    let pins_ref = crate::codec::content_ref_from_blake3_hash(verified_ca.pins_hash);
    let binding_ref = crate::codec::content_ref_from_bytes(trust_bytes);
    let bundle_records = encode_bundle_records(verified_ca)?;
    let non_claims_record = crate::codec::record("mantle-source-gate-non-claims-v1", vec![
        crate::codec::record("nld1_cic_replayed", vec![crate::codec::bool_value(crate::codec::BooleanAtom::from(
            verified_ca.non_claims.nld1_cic_replayed,
        ))]),
        crate::codec::record("lms_signature_verified", vec![crate::codec::bool_value(
            crate::codec::BooleanAtom::from(verified_ca.non_claims.lms_signature_verified),
        )]),
    ]);
    let gate_value = crate::codec::record("node-mantle-source-gate-v2", vec![
        crate::codec::string(super::super::types::MANTLE_TRUST_SCHEMA),
        crate::codec::string(super::super::types::MANTLE_PRODUCER_PROFILE),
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
        crate::codec::string(super::super::types::MANTLE_TRUST_SCHEMA),
        crate::codec::string(super::super::types::MANTLE_PRODUCER_PROFILE),
        crate::codec::string(&binding_ref),
        crate::codec::string(executing_ref),
        crate::codec::string(&gate_ref),
        crate::codec::string(&pins_ref),
    ]);
    let validation_ref = crate::codec::canonical_hash(&validation_value)?;
    debug_assert!(!gate_ref.is_empty());
    debug_assert!(!validation_ref.is_empty());
    Ok(super::super::super::Accepted {
        binding_ref,
        gate_ref,
        gate_value,
        validation_ref,
        validation_value,
    })
}

pub(super) fn build_accepted_evidence_v2(
    envelope_bytes: &[u8],
    admitted: &molten_authority_shell::noble_admit::AdmittedSourceGateTrust,
    executing_ref: &str,
    verified_ca: &super::super::types::VerifiedFleetTcbCaDir,
) -> crate::failures::Result<super::super::super::Accepted> {
    let pins_ref = crate::codec::content_ref_from_blake3_hash(verified_ca.pins_hash);
    let binding_ref = crate::codec::content_ref_from_bytes(envelope_bytes);
    let bundle_records = encode_bundle_records(verified_ca)?;
    let non_claims_record = crate::codec::record("mantle-source-gate-non-claims-v2", vec![
        crate::codec::record("nld1_cic_replayed", vec![crate::codec::bool_value(crate::codec::BooleanAtom::from(
            verified_ca.non_claims.nld1_cic_replayed,
        ))]),
        crate::codec::record("lms_signature_verified", vec![crate::codec::bool_value(
            crate::codec::BooleanAtom::from(verified_ca.non_claims.lms_signature_verified),
        )]),
        crate::codec::record("asymmetric_signature_verified", vec![crate::codec::bool_value(
            crate::codec::BooleanAtom::from(admitted.non_claims.is_asymmetric_signature_verified),
        )]),
        crate::codec::record("legacy_json_fallback_used", vec![crate::codec::bool_value(
            crate::codec::BooleanAtom::from(admitted.non_claims.is_legacy_json_fallback_used),
        )]),
    ]);
    let gate_value = crate::codec::record("node-mantle-source-gate-v2-preserves", vec![
        crate::codec::string(molten_authority_shell::noble_admit::SOURCE_GATE_TRUST_ENVELOPE_SCHEMA),
        crate::codec::string(super::super::types::MANTLE_PRODUCER_PROFILE),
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
        crate::codec::string(super::super::types::MANTLE_PRODUCER_PROFILE),
        crate::codec::string(&binding_ref),
        crate::codec::string(executing_ref),
        crate::codec::string(&gate_ref),
        crate::codec::string(&pins_ref),
    ]);
    let validation_ref = crate::codec::canonical_hash(&validation_value)?;
    debug_assert!(!gate_ref.is_empty());
    debug_assert!(!validation_ref.is_empty());
    Ok(super::super::super::Accepted {
        binding_ref,
        gate_ref,
        gate_value,
        validation_ref,
        validation_value,
    })
}
