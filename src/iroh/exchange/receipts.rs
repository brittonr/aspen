use super::*;

pub(super) fn parse_chain_bundle_artifacts(value: &Value<IoValue>) -> Result<Vec<ChainBundleArtifact>> {
    let artifacts = value
        .collect_simple_record("artifacts", Some(1))
        .ok_or_else(|| Failure::invalid_harness("expected <artifacts ...> field"))?;
    let sequence = artifacts[0]
        .collect_sequence()
        .ok_or_else(|| Failure::invalid_harness("chain bundle artifacts must be a sequence"))?;
    let mut parsed = Vec::new();
    for item in sequence.iter() {
        let item = value_to_iovalue(item);
        let artifact = item
            .collect_simple_record("artifact", Some(3))
            .ok_or_else(|| Failure::invalid_harness("expected <artifact kind ref value> in chain bundle"))?;
        let kind = required_string(&artifact[0], "chain bundle artifact kind")?;
        let artifact_ref = required_ref(&artifact[1], "chain bundle artifact ref")?;
        let value = value_to_iovalue(&artifact[2]);
        let actual_ref = canonical_hash(&value)?;
        if actual_ref != artifact_ref {
            return Err(Failure::invalid_harness(format!(
                "chain bundle artifact ref mismatch: got {actual_ref}, expected {artifact_ref}"
            )));
        }
        let actual_kind = crate::journal::artifact_kind(&value);
        if actual_kind != kind {
            return Err(Failure::invalid_harness(format!(
                "chain bundle artifact {artifact_ref} kind mismatch: declared {kind}, parsed {actual_kind}"
            )));
        }
        push_bounded(
            &mut parsed,
            ChainBundleArtifact {
                kind,
                artifact_ref,
                value,
            },
            MAX_CHAIN_BUNDLE_ARTIFACTS,
            "chain bundle artifacts",
        )?;
    }
    if parsed.is_empty() {
        return Err(Failure::invalid_harness("chain bundle must contain artifacts"));
    }
    debug_assert!(!parsed.is_empty());
    debug_assert!(parsed.len() <= MAX_CHAIN_BUNDLE_ARTIFACTS);
    Ok(parsed)
}

pub(super) fn parse_chain_verify_receipt_value(value: &IoValue) -> Result<ParsedChainVerifyReceipt> {
    let receipt = value
        .collect_simple_record("chain-verify-receipt-v1", Some(11))
        .ok_or_else(|| Failure::invalid_harness("expected chain verify receipt in chain bundle"))?;
    crate::codec::require_expected_schema(
        &receipt[0],
        EVIDENCE_CHAIN_VERIFY_RECEIPT_SCHEMA,
        crate::codec::FieldLabel("chain verify receipt schema"),
    )?;
    let diagnostics = parse_diagnostic_kinds(&receipt[9])?;
    let decision = record_string(&receipt[1], "decision")?;
    debug_assert!(value.is_record());
    debug_assert!(!decision.is_empty());
    Ok(ParsedChainVerifyReceipt {
        decision,
        chain: parse_chain_scope(&receipt[2])?,
        anchor_ref: parse_optional_ref_field(&receipt[3], "anchor")?,
        expected_head: parse_optional_ref_field(&receipt[4], "expected-head")?,
        discovered_heads: parse_ref_sequence_field(&receipt[5], "discovered-heads")?,
        verified_links: parse_ref_sequence_field(&receipt[6], "verified-links")?,
        payload_refs: parse_ref_sequence_field(&receipt[7], "payloads")?,
        predicate_refs: parse_ref_sequence_field(&receipt[8], "predicates")?,
        diagnostics,
    })
}

fn parse_diagnostic_kinds(value: &Value<IoValue>) -> Result<Vec<String>> {
    let diagnostics = value
        .collect_simple_record("diagnostics", Some(1))
        .ok_or_else(|| Failure::invalid_harness("expected chain verify diagnostics field"))?;
    let values = diagnostics[0]
        .collect_sequence()
        .ok_or_else(|| Failure::invalid_harness("chain verify diagnostics must be a sequence"))?;
    values
        .iter()
        .map(|diagnostic| {
            let diagnostic = value_to_iovalue(diagnostic);
            let record = diagnostic
                .collect_simple_record("diagnostic", Some(3))
                .ok_or_else(|| Failure::invalid_harness("expected diagnostic record"))?;
            required_string(&record[0], "diagnostic kind")
        })
        .collect()
}

pub(super) fn chain_receipt_value(input: &ChainReceiptValueInput<'_>) -> IoValue {
    let mut refs = vec![record("artifact-ref", vec![
        string("chain-segment-bundle"),
        string(input.bundle_ref),
    ])];
    refs.extend(
        input
            .verify_receipt_refs
            .iter()
            .map(|verify_ref| record("artifact-ref", vec![string("chain-verify-receipt"), string(verify_ref)])),
    );
    refs.extend(
        input
            .checkpoint_refs
            .iter()
            .map(|checkpoint_ref| record("artifact-ref", vec![string("chain-checkpoint"), string(checkpoint_ref)])),
    );
    debug_assert!(!input.bundle_ref.is_empty());
    debug_assert_eq!(
        refs.len(),
        1usize.saturating_add(input.verify_receipt_refs.len()).saturating_add(input.checkpoint_refs.len())
    );
    record("iroh-chain-exchange-receipt-v1", vec![
        string(CHAIN_RECEIPT_SCHEMA),
        record("operation", vec![string(input.operation)]),
        record("decision", vec![string(input.decision)]),
        record("node", vec![string(input.node)]),
        record("peer", vec![string(input.peer)]),
        record("ticket", vec![string(input.ticket)]),
        record("artifact-refs", vec![sequence(refs)]),
        record("checks", vec![sequence(vec![
            record("check", vec![string("content-addressed-chain-bundle"), string("pass")]),
            record("check", vec![string("chain-segment-verified"), string("pass")]),
            record("check", vec![string("predicate-receipts-bound"), string("pass")]),
            record("check", vec![string("checkpoint-binding"), string("pass")]),
            record("check", vec![string("transport-does-not-grant-trust"), string("pass")]),
        ])]),
    ])
}
