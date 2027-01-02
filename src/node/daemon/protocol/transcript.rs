//! Protocol evidence collection and the protocol manifest.

#[derive(Debug, Clone, PartialEq, Eq)]
pub(in super::super) struct LiveWorkflowProtocolEvidence {
    pub(in super::super) session_id: String,
    pub(in super::super) authority_ref: String,
    pub(in super::super) resource_ref: String,
    pub(in super::super) gate_receipt_ref: String,
    pub(in super::super) apply_receipt_ref: String,
    pub(in super::super) reconcile_receipt_ref: String,
    pub(in super::super) ack_ref: String,
}

pub(in super::super) fn validate_live_workflow_protocol_gate_input(
    input: &super::super::vocabulary::bundling::ControlLiveWorkflowProtocolGateInput<'_>,
) -> crate::failures::Result<()> {
    if let Some(reference) = input.expected_envelope_ref {
        super::super::records::guards::validate_ingress_ref(
            reference,
            crate::codec::FieldLabel("node control live workflow protocol expected envelope ref"),
        )?;
    }
    if let Some(reference) = input.expected_operation_ref {
        super::super::records::guards::validate_ingress_ref(
            reference,
            crate::codec::FieldLabel("node control live workflow protocol expected operation ref"),
        )?;
    }
    if let Some(reference) = input.expected_request_ref {
        super::super::records::guards::validate_ingress_ref(
            reference,
            crate::codec::FieldLabel("node control live workflow protocol expected request ref"),
        )?;
    }
    debug_assert!(input.expected_envelope_ref.is_none_or(|r| !r.is_empty()));
    debug_assert!(input.expected_request_ref.is_none_or(|r| !r.is_empty()));
    Ok(())
}

fn parsed_or_note<T>(
    diagnostics: &mut impl crate::bounded::VecSink<String>,
    label: &str,
    parse: impl FnOnce() -> crate::failures::Result<T>,
) -> Option<T> {
    match parse() {
        Ok(parsed) => Some(parsed),
        Err(error) => {
            diagnostics.push_item(format!("{label} parse failed: {error}"));
            None
        }
    }
}

pub(in super::super) struct ReceiptDecisionNote<'a> {
    pub(in super::super) label: &'a str,
    pub(in super::super) receipt_ref: &'a str,
    pub(in super::super) decision: &'a str,
    pub(in super::super) notes: &'a [String],
}

pub(in super::super) struct RefComparison<'a> {
    pub(in super::super) label: &'a str,
    pub(in super::super) observed: &'a str,
    pub(in super::super) expected: &'a str,
}

pub(in super::super) struct OptionalRefComparison<'a> {
    pub(in super::super) label: &'a str,
    pub(in super::super) observed: Option<&'a str>,
    pub(in super::super) expected: &'a str,
}

pub(in super::super) fn note_receipt_decision(
    diagnostics: &mut impl crate::bounded::VecSink<String>,
    note: ReceiptDecisionNote<'_>,
) {
    if note.decision != "pass" {
        diagnostics.push_item(format!("{} receipt {} decision {}", note.label, note.receipt_ref, note.decision));
        diagnostics.extend_cloned_items(note.notes);
    }
}

pub(in super::super) fn note_ref_mismatch(
    diagnostics: &mut impl crate::bounded::VecSink<String>,
    check: RefComparison<'_>,
) {
    if check.observed != check.expected {
        diagnostics.push_item(format!("{} {} does not match {}", check.label, check.observed, check.expected));
    }
}

pub(in super::super) fn note_optional_ref_mismatch(
    diagnostics: &mut impl crate::bounded::VecSink<String>,
    check: OptionalRefComparison<'_>,
) {
    if check.observed != Some(check.expected) {
        diagnostics.push_item(format!(
            "{} {} does not match {}",
            check.label,
            check.observed.unwrap_or("none"),
            check.expected
        ));
    }
}

pub(in super::super) fn note_expected_ref(
    diagnostics: &mut impl crate::bounded::VecSink<String>,
    label: &str,
    observed: Option<&str>,
    expected: Option<&str>,
) {
    if let Some(expected) = expected
        && observed != Some(expected)
    {
        diagnostics.push_item(format!("{label} {} does not match expected {expected}", observed.unwrap_or("none")));
    }
}

pub(in super::super) struct ReceiptRefs<'a> {
    pub(in super::super) bundle: &'a str,
    pub(in super::super) gate: &'a str,
    pub(in super::super) apply: &'a str,
    pub(in super::super) reconcile: &'a str,
}

pub(in super::super) struct ExpectedRefs<'a> {
    pub(in super::super) envelope: Option<&'a str>,
    pub(in super::super) operation: Option<&'a str>,
    pub(in super::super) request: Option<&'a str>,
}

pub(in super::super) fn live_workflow_protocol_evidence(
    input: &super::super::vocabulary::bundling::ControlLiveWorkflowProtocolGateInput<'_>,
) -> crate::failures::Result<(LiveWorkflowProtocolEvidence, Vec<String>)> {
    let mut diagnostics = Vec::with_capacity(16);
    let bundle_ref = crate::codec::canonical_hash(input.bundle_value)?;
    let gate_receipt_ref = crate::codec::canonical_hash(input.receipt_value)?;
    let apply_receipt_ref = crate::codec::canonical_hash(input.apply_receipt_value)?;
    let reconcile_receipt_ref = crate::codec::canonical_hash(input.reconcile_receipt_value)?;
    let ack_ref = crate::codec::canonical_hash(input.ack_value)?;
    let bundle = parsed_or_note(&mut diagnostics, "node control live workflow protocol bundle", || {
        super::super::records::manifests::parse_control_live_workflow_bundle(input.bundle_value)
    });
    let gate = parsed_or_note(&mut diagnostics, "node control live workflow protocol gate receipt", || {
        super::super::records::manifests::parse_control_live_workflow_bundle_gate_receipt(input.receipt_value)
    });
    let apply = parsed_or_note(&mut diagnostics, "node control live workflow protocol apply receipt", || {
        super::super::records::receipts::parse_control_live_workflow_bundle_apply_receipt(input.apply_receipt_value)
    });
    let parse_reconcile = super::super::records::receipts::parse_control_live_workflow_bundle_reconcile_receipt;
    let reconcile = parsed_or_note(&mut diagnostics, "node control live workflow protocol reconcile receipt", || {
        parse_reconcile(input.reconcile_receipt_value)
    });
    let ack = parsed_or_note(&mut diagnostics, "node control live workflow protocol ack", || {
        super::super::records::acknowledgements::parse_control_live_workflow_bundle_ack(input.ack_value)
    });
    note_parsed_parts(
        &mut diagnostics,
        ParsedProtocolParts {
            gate: gate.as_ref(),
            apply: apply.as_ref(),
            reconcile: reconcile.as_ref(),
            ack: ack.as_ref(),
        },
        &ReceiptRefs {
            bundle: &bundle_ref,
            gate: &gate_receipt_ref,
            apply: &apply_receipt_ref,
            reconcile: &reconcile_receipt_ref,
        },
        &ExpectedRefs {
            envelope: input.expected_envelope_ref,
            operation: input.expected_operation_ref,
            request: input.expected_request_ref,
        },
    );
    let authority_ref = match bundle.as_ref() {
        Some(bundle) => bundle.authority_grant_ref.clone(),
        None => super::super::store::storage::local_ref(
            "node-control-live-workflow-protocol-authority",
            crate::codec::FieldLabel(&bundle_ref),
        )?,
    };
    let resource_ref = bundle.as_ref().map(|bundle| bundle.bundle_ref.clone()).unwrap_or(bundle_ref.clone());
    let prefix = super::super::vocabulary::settings::LIVE_WORKFLOW_PROTOCOL_SESSION_PREFIX;
    let session_id = format!("{prefix}{}", super::super::store::paths::ref_file_stem(&bundle_ref));
    debug_assert!(!session_id.is_empty());
    debug_assert!(!ack_ref.is_empty());
    Ok((
        LiveWorkflowProtocolEvidence {
            session_id,
            authority_ref,
            resource_ref,
            gate_receipt_ref,
            apply_receipt_ref,
            reconcile_receipt_ref,
            ack_ref,
        },
        diagnostics,
    ))
}

struct ParsedProtocolParts<'a> {
    gate: Option<&'a super::super::vocabulary::artifacts::ControlLiveWorkflowBundleGateReceipt>,
    apply: Option<&'a super::super::vocabulary::artifacts::ControlLiveWorkflowBundleApplyReceipt>,
    reconcile: Option<&'a super::super::vocabulary::artifacts::ControlLiveWorkflowBundleReconcileReceipt>,
    ack: Option<&'a super::super::vocabulary::artifacts::ControlLiveWorkflowBundleAck>,
}

fn note_parsed_parts(
    diagnostics: &mut Vec<String>,
    parts: ParsedProtocolParts<'_>,
    refs: &ReceiptRefs<'_>,
    expected: &ExpectedRefs<'_>,
) {
    if let Some(gate) = parts.gate {
        super::super::wire::notes::note_gate_part(diagnostics, gate, refs);
    }
    if let Some(apply) = parts.apply {
        super::super::wire::notes::note_apply_part(diagnostics, apply, refs);
    }
    if let Some(reconcile) = parts.reconcile {
        super::super::wire::notes::note_reconcile_part(diagnostics, reconcile, refs);
    }
    if let Some(ack) = parts.ack {
        super::super::wire::notes::note_ack_part(diagnostics, ack, refs, expected);
    }
}

/// The live workflow protocol manifest: sender hands off the bundle and apply evidence, receiver
/// acknowledges.
pub(in super::super) fn live_workflow_protocol_manifest_value()
-> crate::failures::Result<molten_preserves_core::model::PackedValue> {
    crate::conversation::protocol_manifest_value(&crate::conversation::ExchangeManifestInput {
        protocol_id: super::super::vocabulary::settings::LIVE_WORKFLOW_PROTOCOL_ID.to_string(),
        roles: vec!["sender".to_string(), "receiver".to_string()],
        labels: vec![
            "bundle-handoff".to_string(),
            "apply-evidence".to_string(),
            "ack-evidence".to_string(),
        ],
        payloads: vec![
            crate::conversation::PayloadInput {
                tag: "workflow-bundle".to_string(),
                schema_ref: super::super::store::storage::local_ref(
                    "node-control-live-workflow-protocol-schema",
                    crate::codec::FieldLabel("workflow-bundle"),
                )?,
            },
            crate::conversation::PayloadInput {
                tag: "apply-receipt".to_string(),
                schema_ref: super::super::store::storage::local_ref(
                    "node-control-live-workflow-protocol-schema",
                    crate::codec::FieldLabel("apply-receipt"),
                )?,
            },
            crate::conversation::PayloadInput {
                tag: "workflow-ack".to_string(),
                schema_ref: super::super::store::storage::local_ref(
                    "node-control-live-workflow-protocol-schema",
                    crate::codec::FieldLabel("workflow-ack"),
                )?,
            },
        ],
        global: crate::conversation::protocol_global_script_value(&[
            crate::conversation::CommInput {
                from_role: "sender".to_string(),
                to_role: "receiver".to_string(),
                label: "bundle-handoff".to_string(),
                payload_tag: "workflow-bundle".to_string(),
            },
            crate::conversation::CommInput {
                from_role: "sender".to_string(),
                to_role: "receiver".to_string(),
                label: "apply-evidence".to_string(),
                payload_tag: "apply-receipt".to_string(),
            },
            crate::conversation::CommInput {
                from_role: "receiver".to_string(),
                to_role: "sender".to_string(),
                label: "ack-evidence".to_string(),
                payload_tag: "workflow-ack".to_string(),
            },
        ])?,
        policy_refs: vec![super::super::store::storage::local_ref(
            "node-control-live-workflow-protocol-policy",
            crate::codec::FieldLabel("v1"),
        )?],
        capability_refs: vec![super::super::store::storage::local_ref(
            "node-control-live-workflow-protocol-capability",
            crate::codec::FieldLabel("v1"),
        )?],
        resource_refs: vec![super::super::store::storage::local_ref(
            "node-control-live-workflow-protocol-resource",
            crate::codec::FieldLabel("v1"),
        )?],
    })
}
