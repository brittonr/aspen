//! Receipt values for live ticket and authority grant imports.

#[derive(Debug, Clone, Copy)]
pub(in super::super) struct LiveTicketImportReceiptValueInput<'a> {
    pub(in super::super) decision: &'a str,
    pub(in super::super) ticket: &'a super::super::access::entitlements::ControlLiveTicket,
    pub(in super::super) peer_admission_ref: Option<&'a str>,
    pub(in super::super) peer_id: Option<&'a str>,
    pub(in super::super) as_of_sequence: u64,
    pub(in super::super) imported_refs: &'a [String],
    pub(in super::super) diagnostics: &'a [String],
}

#[derive(Debug, Clone, Copy)]
pub(in super::super) struct AuthorityGrantImportReceiptValueInput<'a> {
    pub(in super::super) decision: &'a str,
    pub(in super::super) grant: &'a super::super::access::entitlements::ControlAuthorityGrant,
    pub(in super::super) as_of_epoch: u64,
    pub(in super::super) imported_refs: &'a [String],
    pub(in super::super) diagnostics: &'a [String],
}

pub(in super::super) fn live_ticket_import_receipt_value(
    input: &LiveTicketImportReceiptValueInput<'_>,
) -> crate::failures::Result<preserves::IOValue> {
    super::super::records::guards::validate_decision(input.decision)?;
    let binding_status = if input.decision == "pass" { "pass" } else { "fail" };
    debug_assert!(!input.ticket.ticket_ref.is_empty());
    debug_assert!(binding_status == "pass" || binding_status == "fail");
    Ok(crate::codec::record("node-control-live-ticket-import-receipt-v1", vec![
        crate::codec::string(crate::codec::NODE_CONTROL_LIVE_TICKET_IMPORT_RECEIPT_SCHEMA),
        crate::codec::record("decision", vec![crate::codec::string(input.decision)]),
        crate::codec::record("state-root", vec![crate::codec::string(
            &super::super::store::storage::state_root_profile_ref(&())?,
        )]),
        crate::codec::record("ticket", vec![crate::codec::string(&input.ticket.ticket_ref)]),
        crate::codec::record("node", vec![crate::codec::string(&input.ticket.node_id)]),
        crate::codec::record("topic", vec![crate::codec::string(&input.ticket.topic)]),
        crate::codec::record("endpoint", vec![crate::codec::string(&input.ticket.live_endpoint_id)]),
        crate::codec::record("peer-admission", vec![super::super::records::fields::optional_string(
            input.peer_admission_ref,
        )]),
        crate::codec::record("peer", vec![super::super::records::fields::optional_string(input.peer_id)]),
        crate::codec::record("as-of-sequence", vec![crate::codec::string(input.as_of_sequence.to_string())]),
        crate::codec::record("imported", vec![crate::codec::sequence(
            input.imported_refs.iter().map(crate::codec::string).collect(),
        )]),
        crate::codec::record("diagnostics", vec![crate::codec::sequence(
            input.diagnostics.iter().map(crate::codec::string).collect(),
        )]),
        crate::codec::record("checks", vec![crate::codec::sequence(vec![
            crate::codec::record("check", vec![
                crate::codec::string("ticket-kind-version"),
                crate::codec::string("pass"),
            ]),
            crate::codec::record("check", vec![
                crate::codec::string("ticket-topic-endpoint-bound"),
                crate::codec::string(binding_status),
            ]),
            crate::codec::record("check", vec![
                crate::codec::string("peer-admission-kind-version"),
                crate::codec::string(binding_status),
            ]),
            crate::codec::record("check", vec![
                crate::codec::string("import-receipt-is-not-authority"),
                crate::codec::string("pass"),
            ]),
            crate::codec::record("check", vec![
                crate::codec::string("provenance-still-required"),
                crate::codec::string("pass"),
            ]),
        ])]),
        super::super::checks::tuning::live_profile_ref_records(None, None),
        super::super::checks::tuning::live_effective_transport_optional_record(None, None),
    ]))
}

pub(in super::super) fn authority_grant_import_receipt_value(
    input: &AuthorityGrantImportReceiptValueInput<'_>,
) -> crate::failures::Result<preserves::IOValue> {
    super::super::records::guards::validate_decision(input.decision)?;
    let binding_status = if input.decision == "pass" { "pass" } else { "fail" };
    debug_assert!(!input.grant.grant_ref.is_empty());
    debug_assert!(binding_status == "pass" || binding_status == "fail");
    Ok(crate::codec::record("node-control-authority-grant-import-receipt-v1", vec![
        crate::codec::string(crate::codec::NODE_CONTROL_AUTHORITY_GRANT_IMPORT_RECEIPT_SCHEMA),
        crate::codec::record("decision", vec![crate::codec::string(input.decision)]),
        crate::codec::record("state-root", vec![crate::codec::string(
            &super::super::store::storage::state_root_profile_ref(&())?,
        )]),
        crate::codec::record("grant", vec![crate::codec::string(&input.grant.grant_ref)]),
        crate::codec::record("peer", vec![crate::codec::string(&input.grant.peer_id)]),
        crate::codec::record("node", vec![crate::codec::string(&input.grant.node_id)]),
        crate::codec::record("operations", vec![crate::codec::sequence(
            input.grant.operations.iter().map(crate::codec::string).collect(),
        )]),
        crate::codec::record("target-scope", vec![crate::codec::string(&input.grant.target_scope)]),
        crate::codec::record("resource-scope", vec![crate::codec::string(&input.grant.resource_scope)]),
        crate::codec::record("as-of-epoch", vec![crate::codec::string(input.as_of_epoch.to_string())]),
        crate::codec::record("imported", vec![crate::codec::sequence(
            input.imported_refs.iter().map(crate::codec::string).collect(),
        )]),
        crate::codec::record("diagnostics", vec![crate::codec::sequence(
            input.diagnostics.iter().map(crate::codec::string).collect(),
        )]),
        crate::codec::record("checks", vec![crate::codec::sequence(vec![
            crate::codec::record("check", vec![
                crate::codec::string("grant-kind-version"),
                crate::codec::string("pass"),
            ]),
            crate::codec::record("check", vec![
                crate::codec::string("peer-node-operation-scope-bound"),
                crate::codec::string(binding_status),
            ]),
            crate::codec::record("check", vec![
                crate::codec::string("grant-fresh-and-unrevoked"),
                crate::codec::string(binding_status),
            ]),
            crate::codec::record("check", vec![
                crate::codec::string("import-receipt-is-not-authority"),
                crate::codec::string("pass"),
            ]),
            crate::codec::record("check", vec![
                crate::codec::string("provenance-still-required"),
                crate::codec::string("pass"),
            ]),
        ])]),
    ]))
}
