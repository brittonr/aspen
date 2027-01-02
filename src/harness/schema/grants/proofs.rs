use preserves::ValueImpl;

pub struct UcanProofsetEvidence {
    pub(in super::super) proofset_ref: String,
    pub(in super::super) verification_receipt_refs: Vec<String>,
    pub(in super::super) derived_grant_refs: Vec<String>,
}

pub(in super::super) fn ucan_proofset_value() -> preserves::IOValue {
    crate::codec::record("ucan-proofset-v1", vec![
        crate::codec::string(crate::codec::HARNESS_UCAN_PROOFSET_SCHEMA),
        crate::codec::sequence(Vec::new()),
    ])
}

pub(in super::super) fn parse_ucan_proofset_evidence(
    value: &preserves::Value<preserves::IOValue>,
) -> crate::failures::Result<UcanProofsetEvidence> {
    let value = crate::codec::value_to_iovalue(value);
    let proofset = value
        .collect_simple_record("ucan-proofset-v1", None)
        .ok_or_else(|| crate::failures::Failure::invalid_harness("expected UCAN proofset evidence"))?;
    let arity = proofset.fields_iter().count();
    if arity != UCAN_PROOFSET_EMPTY_ARITY && arity != UCAN_PROOFSET_VERIFIED_ARITY {
        return Err(crate::failures::Failure::invalid_harness(format!(
            "expected UCAN proofset arity {UCAN_PROOFSET_EMPTY_ARITY} or {UCAN_PROOFSET_VERIFIED_ARITY}, got {arity}"
        )));
    }
    let schema = super::super::model::fields::required_string(&proofset[0], "UCAN proofset schema")?;
    if schema != crate::codec::HARNESS_UCAN_PROOFSET_SCHEMA {
        return Err(crate::failures::Failure::invalid_harness(format!(
            "unsupported UCAN proofset schema {schema}; expected {}",
            crate::codec::HARNESS_UCAN_PROOFSET_SCHEMA
        )));
    }
    let proof_values = super::super::model::fields::required_sequence(&proofset[1], "UCAN proofset refs")?;
    let material_value = crate::codec::record("ucan-proofset-v1", vec![
        crate::codec::string(crate::codec::HARNESS_UCAN_PROOFSET_SCHEMA),
        crate::codec::value_to_iovalue(&proofset[1]),
    ]);
    let proofset_ref = crate::codec::canonical_hash(&material_value)?;
    if proof_values.is_empty() {
        return Ok(UcanProofsetEvidence {
            proofset_ref,
            verification_receipt_refs: Vec::new(),
            derived_grant_refs: Vec::new(),
        });
    }
    if arity != UCAN_PROOFSET_VERIFIED_ARITY {
        return Err(crate::failures::Failure::invalid_harness(
            "UCAN proof refs require matching UCAN verification receipts bound to the proofset",
        ));
    }
    let proof_refs = parse_ucan_proof_refs(&proofset[1])?;
    let receipts = parse_ucan_verification_receipts(&proofset[2], &proofset_ref, &proof_refs)?;
    debug_assert_eq!(arity, UCAN_PROOFSET_VERIFIED_ARITY);
    debug_assert!(!proof_refs.is_empty());
    Ok(UcanProofsetEvidence {
        proofset_ref,
        verification_receipt_refs: receipts.verification_receipt_refs,
        derived_grant_refs: receipts.derived_grant_refs,
    })
}

const UCAN_PROOFSET_EMPTY_ARITY: usize = 2;

const UCAN_PROOFSET_VERIFIED_ARITY: usize = 3;

struct ParsedUcanVerificationReceipts {
    verification_receipt_refs: Vec<String>,
    derived_grant_refs: Vec<String>,
}

fn parse_ucan_proof_refs(value: &preserves::Value<preserves::IOValue>) -> crate::failures::Result<Vec<String>> {
    let proofs = super::super::model::fields::required_sequence(value, "UCAN proofset refs")?;
    let mut refs = Vec::with_capacity(proofs.len());
    for proof in proofs.as_ref() {
        let proof_value = crate::codec::value_to_iovalue(proof);
        let proof_ref = if let Some(record) = proof_value.collect_simple_record("proof-ref", Some(1)) {
            super::super::model::fields::required_hash(&record[0], "UCAN proof ref")?
        } else {
            super::super::model::fields::required_hash(proof, "UCAN proof ref")?
        };
        refs.push(proof_ref);
    }
    Ok(refs)
}

fn parse_ucan_verification_receipts(
    value: &preserves::Value<preserves::IOValue>,
    proofset_ref: &str,
    proof_refs: &[String],
) -> crate::failures::Result<ParsedUcanVerificationReceipts> {
    let receipts = super::super::model::fields::required_sequence(value, "UCAN verification receipts")?;
    if receipts.is_empty() {
        return Err(crate::failures::Failure::invalid_harness(
            "non-empty UCAN proofset requires at least one verification receipt",
        ));
    }
    let mut verification_receipt_refs = Vec::with_capacity(receipts.len());
    let mut derived_grant_ref_sets = Vec::with_capacity(receipts.len());
    for receipt in receipts.as_ref() {
        let receipt_value = crate::codec::value_to_iovalue(receipt);
        let parsed = crate::capabilities_core::parse_ucan_verification_receipt_value(&receipt_value)?;
        if parsed.decision != "pass" {
            return Err(crate::failures::Failure::invalid_harness(
                "UCAN verification receipt must pass for harness proofset",
            ));
        }
        if parsed.proofset_ref != proofset_ref {
            return Err(crate::failures::Failure::invalid_harness(
                "UCAN verification receipt proofset ref does not match harness proofset",
            ));
        }
        for proof_ref in proof_refs {
            if !parsed.proof_refs.as_slice().iter().any(|candidate| candidate == proof_ref) {
                return Err(crate::failures::Failure::invalid_harness(
                    "UCAN verification receipt does not bind every harness proof ref",
                ));
            }
        }
        if parsed.derived_grant_refs.is_empty() {
            return Err(crate::failures::Failure::invalid_harness(
                "UCAN verification receipt must derive at least one grant ref",
            ));
        }
        verification_receipt_refs.push(parsed.receipt_ref);
        derived_grant_ref_sets.push(parsed.derived_grant_refs);
    }
    debug_assert_eq!(verification_receipt_refs.len(), receipts.len());
    debug_assert!(!derived_grant_ref_sets.is_empty());
    Ok(ParsedUcanVerificationReceipts {
        verification_receipt_refs,
        derived_grant_refs: derived_grant_ref_sets.into_iter().flatten().collect(),
    })
}

pub fn admission_authority_evidence(
    capabilities: &crate::engine::CapabilityContext,
    request: &crate::testbed::nucleus::GateRequest,
) -> crate::failures::Result<super::super::model::observed::AdmissionAuthorityEvidence> {
    let authorization = capabilities.authorize(request);
    let grant_ref = authorization
        .grant
        .as_ref()
        .map(|grant| crate::codec::canonical_hash(&super::super::grants::capability_grant_value(grant)?))
        .transpose()?;
    let capability_ref = crate::codec::canonical_hash(&super::super::grants::capabilities_value(capabilities)?)?;
    let request_ref = crate::codec::canonical_hash(&super::super::trace::events::admission_request_value(request)?)?;
    let proofset_ref = crate::codec::canonical_hash(&ucan_proofset_value())?;
    let derived_grant_refs = grant_ref.iter().cloned().collect::<Vec<_>>();
    let enforcement_value = harness_basalt_authority_receipt_value(HarnessBasaltAuthorityReceiptInput {
        source: "local-fixture",
        capability_ref: &capability_ref,
        request_ref: &request_ref,
        proofset_ref: &proofset_ref,
        verification_receipt_refs: &[],
        derived_grant_refs: &derived_grant_refs,
        decision: if authorization.authorized { "pass" } else { "deny" },
        diagnostic: if authorization.authorized {
            "local fixture grant admitted as harness evidence candidate"
        } else {
            "missing local fixture grant; verified UCAN/Basalt authority absent"
        },
    });
    let basalt_enforcement_receipt_ref = crate::codec::canonical_hash(&enforcement_value)?;
    debug_assert!(!capability_ref.is_empty());
    debug_assert!(!basalt_enforcement_receipt_ref.is_empty());
    Ok(super::super::model::observed::AdmissionAuthorityEvidence {
        source: "local-fixture".to_string(),
        capability_ref,
        authorized: authorization.authorized,
        grant_ref,
        request_ref,
        proofset_ref,
        ucan_verification_receipt_refs: Vec::new(),
        derived_grant_refs,
        basalt_enforcement_receipt_ref,
        basalt_enforcement_receipt_value: enforcement_value,
    })
}

struct HarnessBasaltAuthorityReceiptInput<'a> {
    source: &'a str,
    capability_ref: &'a str,
    request_ref: &'a str,
    proofset_ref: &'a str,
    verification_receipt_refs: &'a [String],
    derived_grant_refs: &'a [String],
    decision: &'a str,
    diagnostic: &'a str,
}

fn harness_basalt_authority_receipt_value(input: HarnessBasaltAuthorityReceiptInput<'_>) -> preserves::IOValue {
    crate::codec::record("basalt-ucan-authority-receipt-v1", vec![
        crate::codec::string("molten.runtime.basalt-ucan-authority-receipt.v1"),
        crate::codec::record("decision", vec![crate::codec::string(input.decision)]),
        crate::codec::record("source", vec![crate::codec::string(input.source)]),
        crate::codec::record("capability-ref", vec![crate::codec::string(input.capability_ref)]),
        crate::codec::record("request-ref", vec![crate::codec::string(input.request_ref)]),
        crate::codec::record("ucan-proofset-ref", vec![crate::codec::string(input.proofset_ref)]),
        crate::codec::record("ucan-verification-receipt-refs", vec![crate::codec::sequence(
            input.verification_receipt_refs.iter().map(crate::codec::string).collect(),
        )]),
        crate::codec::record("derived-grant-refs", vec![crate::codec::sequence(
            input.derived_grant_refs.iter().map(crate::codec::string).collect(),
        )]),
        crate::codec::record("diagnostics", vec![crate::codec::sequence(vec![crate::codec::string(input.diagnostic)])]),
        crate::codec::record("evidence-only", vec![crate::codec::string(
            "harness-fixture-does-not-grant-production-authority",
        )]),
    ])
}
