//! The lineage record codec and the check, context, predicate, and verify-receipt bindings it
//! requires.

pub(super) struct LineageValueInput<'a> {
    pub(super) manifest_ref: &'a str,
    pub(super) root_ref: &'a str,
    pub(super) link_values: &'a [preserves::IOValue],
    pub(super) receipt_values: &'a [preserves::IOValue],
    pub(super) verify_receipt_value: &'a preserves::IOValue,
    pub(super) predicate_values: &'a [preserves::IOValue],
}

pub(super) fn lineage_value(input: &LineageValueInput<'_>) -> preserves::IOValue {
    crate::codec::record("chunk-lineage-v1", vec![
        crate::codec::string(crate::codec::CHUNK_LINEAGE_SCHEMA),
        crate::codec::record("manifest", vec![crate::codec::string(input.manifest_ref)]),
        crate::codec::record("root", vec![crate::codec::string(input.root_ref)]),
        crate::codec::record("links", vec![crate::codec::sequence(input.link_values.to_vec())]),
        crate::codec::record("receipts", vec![crate::codec::sequence(input.receipt_values.to_vec())]),
        crate::codec::record("verify-receipt", vec![input.verify_receipt_value.clone()]),
        crate::codec::record("predicates", vec![crate::codec::sequence(input.predicate_values.to_vec())]),
        crate::codec::record("checks", vec![crate::codec::sequence(
            [
                "manifest-root-binding",
                "receipt-payload-binding",
                "lineage-no-global-head",
                "lineage-continuity",
                "lineage-predicate-receipts",
            ]
            .iter()
            .map(|name| crate::codec::record("check", vec![crate::codec::string(*name), crate::codec::string("pass")]))
            .collect(),
        )]),
    ])
}

pub(super) fn parse_lineage_checks(
    value: &preserves::Value<preserves::IOValue>,
) -> crate::failures::Result<Vec<String>> {
    let checks = value
        .collect_simple_record("checks", Some(1))
        .ok_or_else(|| crate::failures::Failure::invalid_harness("expected <checks ...> field"))?;
    let check_values = checks[0]
        .collect_sequence()
        .ok_or_else(|| crate::failures::Failure::invalid_harness("expected sequence for lineage checks"))?;
    let mut parsed = Vec::new();
    for check_value in check_values.iter() {
        let check_value = crate::codec::value_to_iovalue(check_value);
        let check = crate::blocks::tree::wire::fields::simple_record(&check_value, "check", 2)?;
        let name = crate::blocks::tree::wire::fields::required_string(&check[0], "lineage check name")?;
        let status = crate::blocks::tree::wire::fields::required_string(&check[1], "lineage check status")?;
        if status != "pass" {
            return Err(crate::failures::Failure::invalid_harness(format!("lineage check {name} status is {status}")));
        }
        crate::bounded::push(
            &mut parsed,
            name,
            crate::blocks::tree::limits::MAX_CHUNK_STORE_CHECKS,
            "chunk lineage checks",
        )?;
    }
    debug_assert_eq!(parsed.len(), check_values.len());
    debug_assert!(parsed.len() <= crate::blocks::tree::limits::MAX_CHUNK_STORE_CHECKS);
    Ok(parsed)
}

pub(super) fn require_lineage_check(checks: &[String], expected: &str) -> crate::failures::Result<()> {
    if checks.iter().any(|check| check == expected) {
        Ok(())
    } else {
        Err(crate::failures::Failure::invalid_harness(format!("chunk lineage missing {expected} check")))
    }
}

pub(super) fn lineage_record_value(
    value: &preserves::Value<preserves::IOValue>,
    label: &str,
) -> crate::failures::Result<preserves::IOValue> {
    let record = value
        .collect_simple_record(label, Some(1))
        .ok_or_else(|| crate::failures::Failure::invalid_harness(format!("expected <{label} ...> field")))?;
    Ok(crate::codec::value_to_iovalue(&record[0]))
}

pub(super) fn require_lineage_context(
    context_refs: &[crate::lineage::ChainContextRef],
    label: crate::codec::FieldLabel<'_>,
    expected: &str,
) -> crate::failures::Result<()> {
    if context_refs.iter().any(|context| context.label == label.0 && context.artifact_ref == expected) {
        Ok(())
    } else {
        Err(crate::failures::Failure::invalid_harness(format!(
            "chunk lineage link missing {} context ref {expected}",
            label.0
        )))
    }
}

pub(super) fn require_chunk_lineage_predicate<'a>(
    predicates: &'a [crate::lineage::ChainPredicateReceipt],
    expected_kind: &str,
) -> crate::failures::Result<&'a crate::lineage::ChainPredicateReceipt> {
    predicates
        .iter()
        .find(|predicate| predicate.predicate == expected_kind && predicate.decision == "pass")
        .ok_or_else(|| {
            crate::failures::Failure::invalid_harness(format!(
                "chunk lineage missing passing {expected_kind} predicate receipt"
            ))
        })
}

pub(super) fn validate_chunk_lineage_verify_receipt(
    value: &preserves::IOValue,
    chain: &crate::lineage::ChainScope,
    link_refs: &[String],
    receipt_refs: &[String],
    predicate_receipt_refs: &[String],
) -> crate::failures::Result<()> {
    let receipt = value
        .collect_simple_record("chain-verify-receipt-v1", Some(11))
        .ok_or_else(|| crate::failures::Failure::invalid_harness("chunk lineage missing chain verify receipt"))?;
    let schema = crate::blocks::tree::wire::fields::required_string(&receipt[0], "chunk lineage verify schema")?;
    if schema != crate::codec::EVIDENCE_CHAIN_VERIFY_RECEIPT_SCHEMA {
        return Err(crate::failures::Failure::invalid_harness(format!(
            "unsupported chunk lineage verify schema {schema}"
        )));
    }
    let decision = crate::blocks::tree::wire::fields::record_string(&receipt[1], "decision")?;
    if decision != "pass" {
        return Err(crate::failures::Failure::invalid_harness(format!(
            "chunk lineage verify receipt decision must be pass, got {decision}"
        )));
    }
    let receipt_chain = parse_lineage_chain_scope(&receipt[2])?;
    if &receipt_chain != chain {
        return Err(crate::failures::Failure::invalid_harness("chunk lineage verify receipt chain scope mismatch"));
    }
    let anchor_ref = crate::blocks::tree::wire::fields::record_optional_ref(&receipt[3], "anchor")?
        .ok_or_else(|| crate::failures::Failure::invalid_harness("chunk lineage verify receipt missing anchor"))?;
    let expected_head = crate::blocks::tree::wire::fields::record_optional_ref(&receipt[4], "expected-head")?
        .ok_or_else(|| {
            crate::failures::Failure::invalid_harness("chunk lineage verify receipt missing expected head")
        })?;
    if Some(&anchor_ref) != link_refs.first() || Some(&expected_head) != link_refs.last() {
        return Err(crate::failures::Failure::invalid_harness(
            "chunk lineage verify receipt does not bind lineage anchor/head",
        ));
    }
    if crate::blocks::tree::wire::fields::record_string_sequence(&receipt[5], "discovered-heads")?
        != vec![expected_head]
    {
        return Err(crate::failures::Failure::invalid_harness("chunk lineage verify receipt discovered head mismatch"));
    }
    if crate::blocks::tree::wire::fields::record_string_sequence(&receipt[6], "verified-links")? != link_refs {
        return Err(crate::failures::Failure::invalid_harness("chunk lineage verify receipt links mismatch"));
    }
    if crate::blocks::tree::wire::fields::record_string_sequence(&receipt[7], "payloads")? != receipt_refs {
        return Err(crate::failures::Failure::invalid_harness("chunk lineage verify receipt payload refs mismatch"));
    }
    if crate::blocks::tree::wire::fields::record_string_sequence(&receipt[8], "predicates")? != predicate_receipt_refs {
        return Err(crate::failures::Failure::invalid_harness("chunk lineage verify receipt predicate refs mismatch"));
    }
    debug_assert_eq!(decision, "pass");
    debug_assert_eq!(&receipt_chain, chain);
    Ok(())
}

fn parse_lineage_chain_scope(
    value: &preserves::Value<preserves::IOValue>,
) -> crate::failures::Result<crate::lineage::ChainScope> {
    let chain = value
        .collect_simple_record("chain", Some(3))
        .ok_or_else(|| crate::failures::Failure::invalid_harness("expected chain scope field"))?;
    Ok(crate::lineage::ChainScope::new(
        crate::blocks::tree::wire::fields::record_string(&chain[0], "scope")?,
        crate::blocks::tree::wire::fields::record_string(&chain[1], "id")?,
        crate::blocks::tree::wire::fields::record_string(&chain[2], "epoch")?,
    ))
}
