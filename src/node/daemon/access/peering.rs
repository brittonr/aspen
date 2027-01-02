//! Live peer admission against an imported ticket.

#[derive(Debug, Clone, Copy)]
struct LivePeerAdmissionValueInput<'a> {
    decision: &'a str,
    peer_id: &'a str,
    peer_endpoint_id: Option<&'a str>,
    ticket: &'a super::super::access::entitlements::ControlLiveTicket,
    admission_sequence: u64,
    expires_at: Option<u64>,
    policy_refs: &'a [String],
    evidence_refs: &'a [String],
    diagnostics: &'a [String],
}

pub fn admit_control_live_peer(
    input: &super::super::vocabulary::offers::ControlLivePeerAdmitInput<'_>,
) -> crate::failures::Result<super::super::access::entitlements::ControlLivePeerAdmission> {
    let state_root = crate::node_state::DirectoryRoot::open(input.state_root)?;
    super::super::store::storage::validate_state_root(input.state_root)?;
    super::super::store::storage::validate_node_id(input.peer_id)?;
    if let Some(peer_endpoint_id) = input.peer_endpoint_id {
        super::super::listen::endpoints::validate_iroh_endpoint_id(peer_endpoint_id)?;
    }
    super::super::records::guards::validate_ingress_refs(
        input.policy_refs,
        "node control live peer admission policy ref",
    )?;
    super::super::records::guards::validate_ingress_refs(
        input.evidence_refs,
        "node control live peer admission evidence ref",
    )?;
    super::super::store::storage::ensure_state_layout(&state_root)?;
    let ticket = super::super::access::issuance::parse_control_live_ticket(input.ticket_value)?;
    super::super::store::storage::import_artifact(&state_root, input.ticket_value)?;
    let identity = crate::credential::parse_identity(&super::super::store::storage::read_preserves(
        &state_root,
        &crate::node_state::RelativePath::parse(super::super::vocabulary::settings::IDENTITY_FILE)?,
    )?)?;
    let mut diagnostics = Vec::new();
    if ticket.node_id != identity.node_id {
        diagnostics.push(format!(
            "node control live ticket node {} does not match local node {}",
            ticket.node_id, identity.node_id
        ));
    }
    if ticket.identity_ref != identity.identity_ref {
        diagnostics.push("node control live ticket identity ref does not match local identity".to_string());
    }
    let expected_live_endpoint = super::super::listen::endpoints::stable_live_endpoint_id(&identity);
    if ticket.live_endpoint_id != expected_live_endpoint {
        diagnostics.push(format!(
            "node control live ticket endpoint {} does not match local endpoint {}",
            ticket.live_endpoint_id, expected_live_endpoint
        ));
    }
    let decision = if diagnostics.is_empty() { "pass" } else { "deny" };
    let value = control_live_peer_admission_value(&LivePeerAdmissionValueInput {
        decision,
        peer_id: input.peer_id,
        peer_endpoint_id: input.peer_endpoint_id,
        ticket: &ticket,
        admission_sequence: input.sequence,
        expires_at: input.expires_at,
        policy_refs: input.policy_refs,
        evidence_refs: input.evidence_refs,
        diagnostics: &diagnostics,
    })?;
    let admission = parse_control_live_peer_admission(&value)?;
    super::super::store::storage::import_artifact(&state_root, &value)?;
    debug_assert_eq!(admission.decision, decision);
    debug_assert_eq!(admission.peer_id, input.peer_id);
    Ok(admission)
}

fn control_live_peer_admission_value(
    input: &LivePeerAdmissionValueInput<'_>,
) -> crate::failures::Result<preserves::IOValue> {
    super::super::records::guards::validate_decision(input.decision)?;
    let mut fields = vec![
        crate::codec::string(crate::codec::NODE_CONTROL_LIVE_PEER_ADMISSION_SCHEMA),
        crate::codec::record("decision", vec![crate::codec::string(input.decision)]),
        crate::codec::record("peer", vec![crate::codec::string(input.peer_id)]),
        crate::codec::record("ticket", vec![crate::codec::string(&input.ticket.ticket_ref)]),
        crate::codec::record("node", vec![crate::codec::string(&input.ticket.node_id)]),
        crate::codec::record("topic", vec![crate::codec::string(&input.ticket.topic)]),
        crate::codec::record("sequence", vec![crate::codec::string(input.admission_sequence.to_string())]),
        crate::codec::record("expires-at", vec![super::super::records::fields::optional_string(
            input.expires_at.map(|value| value.to_string()).as_deref(),
        )]),
        crate::codec::record("policy", vec![crate::codec::sequence(
            input.policy_refs.iter().map(crate::codec::string).collect(),
        )]),
        crate::codec::record("evidence", vec![crate::codec::sequence(
            input.evidence_refs.iter().map(crate::codec::string).collect(),
        )]),
        crate::codec::record("diagnostics", vec![crate::codec::sequence(
            input.diagnostics.iter().map(crate::codec::string).collect(),
        )]),
        crate::codec::record("checks", vec![crate::codec::sequence(vec![
            crate::codec::record("check", vec![
                crate::codec::string("ticket-bound"),
                crate::codec::string(if input.decision == "pass" { "pass" } else { "fail" }),
            ]),
            crate::codec::record("check", vec![
                crate::codec::string("peer-topic-bound"),
                crate::codec::string(if input.decision == "pass" { "pass" } else { "fail" }),
            ]),
            crate::codec::record("check", vec![
                crate::codec::string("bootstrap-not-authority"),
                crate::codec::string("pass"),
            ]),
            crate::codec::record("check", vec![
                crate::codec::string("authority-grant-still-required"),
                crate::codec::string("pass"),
            ]),
        ])]),
    ];
    if let Some(peer_endpoint_id) = input.peer_endpoint_id {
        fields.push(crate::codec::record("peer-endpoint", vec![crate::codec::string(peer_endpoint_id)]));
    }
    debug_assert!(fields.len() == 12 || fields.len() == 13);
    debug_assert!(!input.peer_id.is_empty());
    Ok(crate::codec::record("node-control-live-peer-admission-v1", fields))
}

pub fn parse_control_live_peer_admission(
    value: &preserves::IOValue,
) -> crate::failures::Result<super::super::access::entitlements::ControlLivePeerAdmission> {
    let (fields, has_peer_endpoint) = match value.collect_simple_record("node-control-live-peer-admission-v1", Some(13))
    {
        Some(items) => (items, true),
        None => (
            value.collect_simple_record("node-control-live-peer-admission-v1", Some(12)).ok_or_else(|| {
                crate::failures::Failure::invalid_harness("expected <node-control-live-peer-admission-v1 ...>")
            })?,
            false,
        ),
    };
    super::super::records::guards::require_schema(
        &fields[0],
        crate::codec::NODE_CONTROL_LIVE_PEER_ADMISSION_SCHEMA,
        crate::codec::FieldLabel("node control live peer admission"),
    )?;
    let peer_endpoint_id = if has_peer_endpoint {
        let ep = super::super::records::fields::record_string(&fields[12], "peer-endpoint")?;
        super::super::listen::endpoints::validate_iroh_endpoint_id(&ep)?;
        Some(ep)
    } else {
        None
    };
    debug_assert_eq!(has_peer_endpoint, peer_endpoint_id.is_some());
    debug_assert_eq!(fields.fields_iter().count(), if has_peer_endpoint { 13 } else { 12 });
    Ok(super::super::access::entitlements::ControlLivePeerAdmission {
        admission_ref: crate::codec::canonical_hash(value)?,
        decision: super::super::records::fields::record_string(&fields[1], "decision")?,
        peer_id: super::super::records::fields::record_string(&fields[2], "peer")?,
        peer_endpoint_id,
        ticket_ref: super::super::records::fields::record_ref_string(&fields[3], "ticket")?,
        node_id: super::super::records::fields::record_string(&fields[4], "node")?,
        topic: super::super::records::fields::record_string(&fields[5], "topic")?,
        sequence: super::super::records::fields::record_u64_string(&fields[6], "sequence")?,
        expires_at: super::super::records::fields::record_optional_u64_string(&fields[7], "expires-at")?,
        policy_refs: super::super::records::fields::record_ref_strings(&fields[8], "policy")?,
        evidence_refs: super::super::records::fields::record_ref_strings(&fields[9], "evidence")?,
        diagnostics: super::super::records::fields::record_strings(&fields[10], "diagnostics")?,
        value: value.clone(),
    })
}
