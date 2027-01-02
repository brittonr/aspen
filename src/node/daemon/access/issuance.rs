//! Authority grant and live ticket encoding, parsing, import, and export.

pub fn control_authority_grant_value(
    input: &super::super::vocabulary::offers::ControlAuthorityGrantInput<'_>,
) -> crate::failures::Result<preserves::IOValue> {
    super::super::store::storage::validate_node_id(input.peer_id)?;
    super::super::store::storage::validate_node_id(input.node_id)?;
    super::super::store::storage::validate_node_id(input.target_scope)?;
    super::super::store::storage::validate_node_id(input.resource_scope)?;
    if input.operations.is_empty() {
        return Err(crate::failures::Failure::invalid_harness("node control authority grant operations missing"));
    }
    for operation in input.operations {
        super::super::store::storage::validate_node_id(operation)?;
    }
    super::super::records::guards::validate_ingress_refs(input.policy_refs, "node control authority grant policy ref")?;
    super::super::records::guards::validate_ingress_refs(
        input.revocation_refs,
        "node control authority grant revocation ref",
    )?;
    super::super::records::guards::validate_ingress_refs(
        input.evidence_refs,
        "node control authority grant evidence ref",
    )?;
    debug_assert!(!input.operations.is_empty());
    debug_assert!(!input.peer_id.is_empty());
    Ok(crate::codec::record("node-control-authority-grant-v1", vec![
        crate::codec::string(crate::codec::NODE_CONTROL_AUTHORITY_GRANT_SCHEMA),
        crate::codec::record("peer", vec![crate::codec::string(input.peer_id)]),
        crate::codec::record("node", vec![crate::codec::string(input.node_id)]),
        crate::codec::record("operations", vec![crate::codec::sequence(
            input.operations.iter().map(crate::codec::string).collect(),
        )]),
        crate::codec::record("target-scope", vec![crate::codec::string(input.target_scope)]),
        crate::codec::record("resource-scope", vec![crate::codec::string(input.resource_scope)]),
        crate::codec::record("epoch", vec![crate::codec::string(input.epoch.to_string())]),
        crate::codec::record("expires-at", vec![super::super::records::fields::optional_string(
            input.expires_at.map(|value| value.to_string()).as_deref(),
        )]),
        crate::codec::record("policy", vec![crate::codec::sequence(
            input.policy_refs.iter().map(crate::codec::string).collect(),
        )]),
        crate::codec::record("revocations", vec![crate::codec::sequence(
            input.revocation_refs.iter().map(crate::codec::string).collect(),
        )]),
        crate::codec::record("evidence", vec![crate::codec::sequence(
            input.evidence_refs.iter().map(crate::codec::string).collect(),
        )]),
        crate::codec::record("checks", vec![crate::codec::sequence(vec![
            crate::codec::record("check", vec![crate::codec::string("peer-node-bound"), crate::codec::string("pass")]),
            crate::codec::record("check", vec![
                crate::codec::string("operation-scope-bound"),
                crate::codec::string("pass"),
            ]),
            crate::codec::record("check", vec![
                crate::codec::string("revocation-checked-at-ingress"),
                crate::codec::string("pass"),
            ]),
            crate::codec::record("check", vec![
                crate::codec::string("transport-is-not-authority"),
                crate::codec::string("pass"),
            ]),
        ])]),
    ]))
}

pub fn parse_control_authority_grant(
    value: &preserves::IOValue,
) -> crate::failures::Result<super::super::access::entitlements::ControlAuthorityGrant> {
    let fields = value
        .collect_simple_record("node-control-authority-grant-v1", Some(12))
        .ok_or_else(|| crate::failures::Failure::invalid_harness("expected <node-control-authority-grant-v1 ...>"))?;
    super::super::records::guards::require_schema(
        &fields[0],
        crate::codec::NODE_CONTROL_AUTHORITY_GRANT_SCHEMA,
        crate::codec::FieldLabel("node control authority grant"),
    )?;
    let operations = super::super::records::fields::record_strings(&fields[3], "operations")?;
    if operations.is_empty() {
        return Err(crate::failures::Failure::invalid_harness("node control authority grant operations missing"));
    }
    debug_assert_eq!(fields.fields_iter().count(), 12);
    debug_assert!(!operations.is_empty());
    Ok(super::super::access::entitlements::ControlAuthorityGrant {
        grant_ref: crate::codec::canonical_hash(value)?,
        peer_id: super::super::records::fields::record_string(&fields[1], "peer")?,
        node_id: super::super::records::fields::record_string(&fields[2], "node")?,
        operations,
        target_scope: super::super::records::fields::record_string(&fields[4], "target-scope")?,
        resource_scope: super::super::records::fields::record_string(&fields[5], "resource-scope")?,
        epoch: super::super::records::fields::record_u64_string(&fields[6], "epoch")?,
        expires_at: super::super::records::fields::record_optional_u64_string(&fields[7], "expires-at")?,
        policy_refs: super::super::records::fields::record_ref_strings(&fields[8], "policy")?,
        revocation_refs: super::super::records::fields::record_ref_strings(&fields[9], "revocations")?,
        evidence_refs: super::super::records::fields::record_ref_strings(&fields[10], "evidence")?,
        value: value.clone(),
    })
}

pub fn import_control_authority_grant(
    state_root: &std::path::Path,
    grant_value: &preserves::IOValue,
) -> crate::failures::Result<super::super::access::entitlements::ControlAuthorityGrant> {
    super::super::store::storage::validate_state_root(state_root)?;
    let root = crate::node_state::DirectoryRoot::open(state_root)?;
    super::super::store::storage::ensure_state_layout(&root)?;
    let grant = parse_control_authority_grant(grant_value)?;
    super::super::store::storage::import_artifact(&root, grant_value)?;
    Ok(grant)
}

pub fn control_live_ticket_value(
    input: &super::super::vocabulary::offers::ControlLiveTicketInput<'_>,
) -> crate::failures::Result<preserves::IOValue> {
    super::super::store::storage::validate_node_id(input.node_id)?;
    super::super::records::guards::validate_ingress_ref(
        input.identity_ref,
        crate::codec::FieldLabel("node control live ticket identity ref"),
    )?;
    super::super::store::storage::validate_node_id(input.logical_endpoint_id)?;
    super::super::store::storage::validate_node_id(input.live_endpoint_id)?;
    super::super::store::storage::validate_node_id(input.topic)?;
    super::super::records::guards::validate_ingress_refs(input.policy_refs, "node control live ticket policy ref")?;
    super::super::records::guards::validate_ingress_refs(input.evidence_refs, "node control live ticket evidence ref")?;
    debug_assert!(!input.node_id.is_empty());
    debug_assert!(!input.topic.is_empty());
    Ok(crate::codec::record("node-control-live-ticket-v1", vec![
        crate::codec::string(crate::codec::NODE_CONTROL_LIVE_TICKET_SCHEMA),
        crate::codec::record("node", vec![
            crate::codec::record("id", vec![crate::codec::string(input.node_id)]),
            crate::codec::record("identity", vec![crate::codec::string(input.identity_ref)]),
            crate::codec::record("logical-endpoint", vec![crate::codec::string(input.logical_endpoint_id)]),
        ]),
        crate::codec::record("live", vec![
            crate::codec::record("endpoint-id", vec![crate::codec::string(input.live_endpoint_id)]),
            crate::codec::record("topic", vec![crate::codec::string(input.topic)]),
            crate::codec::record("addresses", vec![crate::codec::sequence(
                input.address_refs.iter().map(crate::codec::string).collect(),
            )]),
        ]),
        crate::codec::record("policy", vec![crate::codec::sequence(
            input.policy_refs.iter().map(crate::codec::string).collect(),
        )]),
        crate::codec::record("evidence", vec![crate::codec::sequence(
            input.evidence_refs.iter().map(crate::codec::string).collect(),
        )]),
        crate::codec::record("checks", vec![crate::codec::sequence(vec![
            crate::codec::record("check", vec![
                crate::codec::string("node-identity-bound"),
                crate::codec::string("pass"),
            ]),
            crate::codec::record("check", vec![
                crate::codec::string("live-endpoint-bound"),
                crate::codec::string("pass"),
            ]),
            crate::codec::record("check", vec![
                crate::codec::string("ticket-is-bootstrap-not-authority"),
                crate::codec::string("pass"),
            ]),
            crate::codec::record("check", vec![
                crate::codec::string("authority-grant-still-required"),
                crate::codec::string("pass"),
            ]),
        ])]),
    ]))
}

pub fn parse_control_live_ticket(
    value: &preserves::IOValue,
) -> crate::failures::Result<super::super::access::entitlements::ControlLiveTicket> {
    let fields = value
        .collect_simple_record("node-control-live-ticket-v1", Some(6))
        .ok_or_else(|| crate::failures::Failure::invalid_harness("expected <node-control-live-ticket-v1 ...>"))?;
    super::super::records::guards::require_schema(
        &fields[0],
        crate::codec::NODE_CONTROL_LIVE_TICKET_SCHEMA,
        crate::codec::FieldLabel("node control live ticket"),
    )?;
    let node = crate::codec::value_to_iovalue(&fields[1]);
    let node_fields = node
        .collect_simple_record("node", Some(3))
        .ok_or_else(|| crate::failures::Failure::invalid_harness("node control live ticket missing node"))?;
    let live = crate::codec::value_to_iovalue(&fields[2]);
    let live_fields = live
        .collect_simple_record("live", Some(3))
        .ok_or_else(|| crate::failures::Failure::invalid_harness("node control live ticket missing live endpoint"))?;
    debug_assert_eq!(node_fields.fields_iter().count(), 3);
    debug_assert_eq!(live_fields.fields_iter().count(), 3);
    Ok(super::super::access::entitlements::ControlLiveTicket {
        ticket_ref: crate::codec::canonical_hash(value)?,
        node_id: super::super::records::fields::record_string(&node_fields[0], "id")?,
        identity_ref: super::super::records::fields::record_ref_string(&node_fields[1], "identity")?,
        logical_endpoint_id: super::super::records::fields::record_string(&node_fields[2], "logical-endpoint")?,
        live_endpoint_id: super::super::records::fields::record_string(&live_fields[0], "endpoint-id")?,
        topic: super::super::records::fields::record_string(&live_fields[1], "topic")?,
        address_refs: super::super::records::fields::record_strings(&live_fields[2], "addresses")?,
        policy_refs: super::super::records::fields::record_ref_strings(&fields[3], "policy")?,
        evidence_refs: super::super::records::fields::record_ref_strings(&fields[4], "evidence")?,
        value: value.clone(),
    })
}

pub fn export_control_live_ticket(
    input: &super::super::vocabulary::offers::ControlLiveTicketExportInput<'_>,
) -> crate::failures::Result<super::super::access::entitlements::ControlLiveTicket> {
    let state_root = crate::node_state::DirectoryRoot::open(input.state_root)?;
    super::super::store::storage::validate_state_root(input.state_root)?;
    super::super::store::storage::validate_node_id(input.topic)?;
    super::super::store::storage::ensure_state_layout(&state_root)?;
    let identity = crate::credential::parse_identity(&super::super::store::storage::read_preserves(
        &state_root,
        &crate::node_state::RelativePath::parse(super::super::vocabulary::settings::IDENTITY_FILE)?,
    )?)?;
    let address_refs = Vec::new();
    let value = control_live_ticket_value(&super::super::vocabulary::offers::ControlLiveTicketInput {
        node_id: &identity.node_id,
        identity_ref: &identity.identity_ref,
        logical_endpoint_id: &identity.endpoint_id,
        live_endpoint_id: &super::super::listen::endpoints::stable_live_endpoint_id(&identity),
        topic: input.topic,
        address_refs: &address_refs,
        policy_refs: input.policy_refs,
        evidence_refs: input.evidence_refs,
    })?;
    let ticket = parse_control_live_ticket(&value)?;
    super::super::store::storage::import_artifact(&state_root, &value)?;
    debug_assert_eq!(ticket.node_id, identity.node_id);
    debug_assert_eq!(ticket.topic, input.topic);
    Ok(ticket)
}
