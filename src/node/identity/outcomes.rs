use super::*;

pub fn parse_bootstrap_handshake(value: &IoValue) -> Result<BootstrapHandshake> {
    let fields = value
        .collect_simple_record("node-identity-bootstrap-v1", Some(5))
        .ok_or_else(|| Failure::invalid_harness("expected <node-identity-bootstrap-v1 ...>"))?;
    crate::codec::require_expected_schema(
        &fields[0],
        crate::codec::NODE_IDENTITY_BOOTSTRAP_SCHEMA,
        crate::codec::FieldLabel("node identity bootstrap schema"),
    )?;
    let node = value_to_iovalue(&fields[1]);
    let node_fields = node
        .collect_simple_record("node", Some(3))
        .ok_or_else(|| Failure::invalid_harness("node bootstrap missing node field"))?;
    let checks =
        crate::codec::parse_check_pairs(&fields[4], "checks", None, crate::codec::FieldLabel("node identity"))?;
    crate::codec::require_passing_check(
        &checks,
        "join-admission-still-required",
        crate::codec::FieldLabel("node identity evidence"),
    )?;
    Ok(BootstrapHandshake {
        handshake_ref: crate::codec::canonical_hash(value)?,
        identity_ref: record_string(&node_fields[0], "identity")?,
        endpoint_id: record_string(&node_fields[2], "endpoint-id")?,
        peer: record_string(&fields[2], "peer")?,
        value: value.clone(),
    })
}

pub fn startup_evidence_value(identity_ref: &str, receipt_ref: &str) -> Result<IoValue> {
    crate::codec::require_content_ref_field(
        identity_ref,
        crate::codec::FieldLabel("node identity startup identity ref"),
    )?;
    crate::codec::require_content_ref_field(
        receipt_ref,
        crate::codec::FieldLabel("node identity startup receipt ref"),
    )?;
    Ok(record("node-identity-startup-v1", vec![
        string(crate::codec::NODE_IDENTITY_STARTUP_SCHEMA),
        record("identity", vec![string(identity_ref)]),
        record("receipt", vec![string(receipt_ref)]),
        record("checks", vec![crate::codec::sequence(vec![
            record("check", vec![string("replay-ref-only"), string("pass")]),
            record("check", vec![string("private-key-not-required"), string("pass")]),
        ])]),
    ]))
}

pub(super) fn source_denial(
    config: &Config,
    backend_ref: &str,
    source_metadata_ref: &str,
    source_decision: &IrohSecretSourceDecision,
) -> Result<Resolution> {
    let checks = source_denial_checks(source_decision.key_source_class);
    let receipt_value = receipt_value(&ReceiptValueInput {
        operation: source_denial_operation(source_decision.key_source_class),
        decision: "fail",
        node_id: &config.node_id,
        identity_ref: None,
        endpoint_id: None,
        previous_endpoint_id: None,
        rotation_receipt_ref: None,
        key_source_class: source_decision.key_source_class,
        backend_ref,
        source_metadata_ref: Some(source_metadata_ref),
        permission_status: source_decision.permission_status,
        policy_refs: &config.policy_refs,
        diagnostic: source_decision.diagnostic,
        checks: &checks,
    });
    Ok(Resolution {
        identity: None,
        receipt_ref: crate::codec::canonical_hash(&receipt_value)?,
        receipt_value,
    })
}

pub(super) fn source_denial_operation(key_source_class: &str) -> &'static str {
    match key_source_class {
        KEY_SOURCE_MANAGED_BACKEND => "managed-backend-required",
        KEY_SOURCE_PERSISTED_FILE => "unsafe-persisted-permissions",
        _ => "deny-if-unavailable",
    }
}

pub(super) fn source_denial_checks(key_source_class: &str) -> Vec<&'static str> {
    match key_source_class {
        KEY_SOURCE_MANAGED_BACKEND => vec!["resolution-order", "managed-backend-required", "no-secret-material"],
        KEY_SOURCE_PERSISTED_FILE => vec![
            "restricted-secret-file",
            "unsafe-permission-denied",
            "no-secret-material",
        ],
        _ => vec!["resolution-order", "deny-if-unavailable", "no-secret-material"],
    }
}

pub(super) fn finish_resolution(input: ResolutionInput<'_>) -> Result<Resolution> {
    if input.secret_record.is_empty() {
        return Err(Failure::invalid_harness("node endpoint key record must not be empty"));
    }
    let existing_endpoint = match input.root.observe_file(input.endpoint_path)? {
        crate::node_state::FileObservation::Missing => None,
        crate::node_state::FileObservation::NonRegular(kind) => {
            return Err(Failure::invalid_harness(format!(
                "node endpoint identity leaf must be a regular file, got {kind:?}"
            )));
        }
        crate::node_state::FileObservation::Regular(file) => {
            let bytes = file.read_bounded(crate::node_state::MAX_NODE_SECRET_BYTES)?;
            Some(
                String::from_utf8(bytes)
                    .map_err(|error| Failure::invalid_harness(format!("node endpoint id is not UTF-8: {error}")))?
                    .trim()
                    .to_string(),
            )
        }
    };
    let expected_rotation_receipt_ref = existing_endpoint
        .as_deref()
        .filter(|prior_endpoint_id| *prior_endpoint_id != input.material.endpoint_id.as_str())
        .map(|prior_endpoint_id| {
            admitted_rotation_receipt_ref(prior_endpoint_id, &input.material.endpoint_id, &input.config.policy_refs)
        })
        .transpose()?;
    let observation = admit_iroh_endpoint_observation(&IrohEndpointObservationFacts {
        prior_endpoint_id: existing_endpoint,
        observed_endpoint_id: input.material.endpoint_id.clone(),
        rotation_allowed: input.config.allow_rotation,
        supplied_rotation_receipt_ref: input.config.rotation_receipt_ref.clone(),
        expected_rotation_receipt_ref,
    });
    if observation.kind == IrohEndpointObservationDecisionKind::Deny {
        return endpoint_observation_denial(&input, &observation);
    }

    input.root.write(input.endpoint_path, input.material.endpoint_id.as_bytes())?;
    let receipt_operation = resolution_operation(&input, observation.kind);
    let pre_receipt_value = pass_receipt(&input, &observation, receipt_operation, None);
    let pre_receipt_ref = crate::codec::canonical_hash(&pre_receipt_value)?;
    let identity_value = identity_value(
        input.config,
        input.material,
        input.operation,
        input.backend_ref,
        std::slice::from_ref(&pre_receipt_ref),
    );
    let identity = parse_identity(&identity_value)?;
    let receipt_value = pass_receipt(&input, &observation, receipt_operation, Some(&identity.identity_ref));
    Ok(Resolution {
        identity: Some(identity),
        receipt_ref: crate::codec::canonical_hash(&receipt_value)?,
        receipt_value,
    })
}

pub(super) fn endpoint_observation_denial(
    input: &ResolutionInput<'_>,
    observation: &IrohEndpointObservationDecision,
) -> Result<Resolution> {
    let checks = endpoint_denial_checks(observation);
    let receipt_value = receipt_value(&ReceiptValueInput {
        operation: "drift-detected",
        decision: "fail",
        node_id: &input.config.node_id,
        identity_ref: None,
        endpoint_id: Some(&input.material.endpoint_id),
        previous_endpoint_id: observation.previous_endpoint_id.as_deref(),
        rotation_receipt_ref: observation.rotation_receipt_ref.as_deref(),
        key_source_class: input.operation,
        backend_ref: input.backend_ref,
        source_metadata_ref: Some(input.source_metadata_ref),
        permission_status: input.permission_status,
        policy_refs: &input.config.policy_refs,
        diagnostic: observation.diagnostic,
        checks: &checks,
    });
    Ok(Resolution {
        identity: None,
        receipt_ref: crate::codec::canonical_hash(&receipt_value)?,
        receipt_value,
    })
}

pub(super) fn endpoint_denial_checks(observation: &IrohEndpointObservationDecision) -> Vec<&'static str> {
    if observation.rotation_receipt_ref.is_some() {
        vec!["drift-detection", "stale-rotation-denied", "no-secret-material"]
    } else {
        vec!["drift-detection", "rotation-denied", "no-secret-material"]
    }
}

pub(super) fn resolution_operation<'a>(
    input: &'a ResolutionInput<'a>,
    observation_kind: IrohEndpointObservationDecisionKind,
) -> &'a str {
    if observation_kind == IrohEndpointObservationDecisionKind::Rotate {
        "rotation"
    } else if input.is_first_boot {
        "first-boot-generate"
    } else {
        input.operation
    }
}

pub(super) fn pass_receipt(
    input: &ResolutionInput<'_>,
    observation: &IrohEndpointObservationDecision,
    operation: &str,
    identity_ref: Option<&str>,
) -> IoValue {
    let checks = pass_checks(observation.kind);
    receipt_value(&ReceiptValueInput {
        operation,
        decision: "pass",
        node_id: &input.config.node_id,
        identity_ref,
        endpoint_id: Some(&input.material.endpoint_id),
        previous_endpoint_id: observation.previous_endpoint_id.as_deref(),
        rotation_receipt_ref: observation.rotation_receipt_ref.as_deref(),
        key_source_class: input.operation,
        backend_ref: input.backend_ref,
        source_metadata_ref: Some(input.source_metadata_ref),
        permission_status: input.permission_status,
        policy_refs: &input.config.policy_refs,
        diagnostic: observation.diagnostic,
        checks: &checks,
    })
}

pub(super) fn pass_checks(observation_kind: IrohEndpointObservationDecisionKind) -> Vec<&'static str> {
    let mut checks = vec![
        "resolution-order",
        "stable-endpoint-id",
        "restricted-secret-file",
        "no-secret-material",
        "identity-grants-no-authority",
        "config-contract",
    ];
    if observation_kind == IrohEndpointObservationDecisionKind::Rotate {
        checks.push("rotation-receipt-admitted");
    }
    checks
}

pub(super) fn receipt_value(input: &ReceiptValueInput<'_>) -> IoValue {
    record("node-identity-receipt-v1", vec![
        string(crate::codec::NODE_IDENTITY_RECEIPT_SCHEMA),
        record("operation", vec![string(input.operation)]),
        record("decision", vec![string(input.decision)]),
        record("node", vec![string(input.node_id)]),
        record("identity", vec![optional_ref_value(input.identity_ref)]),
        record("endpoint-id", vec![optional_string_value(input.endpoint_id)]),
        record("previous-endpoint-id", vec![optional_string_value(input.previous_endpoint_id)]),
        record("rotation-receipt", vec![optional_ref_value(input.rotation_receipt_ref)]),
        record("key-source", vec![
            record("class", vec![string(input.key_source_class)]),
            record("backend-ref", vec![string(input.backend_ref)]),
            record("source-metadata-ref", vec![optional_ref_value(input.source_metadata_ref)]),
            record("permission", vec![string(input.permission_status.as_str())]),
        ]),
        record("policy", vec![crate::codec::sequence(input.policy_refs.iter().map(string).collect())]),
        record("diagnostic", vec![string(input.diagnostic)]),
        record("checks", vec![crate::codec::sequence(
            input.checks.iter().map(|check| record("check", vec![string(check), string("pass")])).collect(),
        )]),
    ])
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EndpointMaterial {
    pub public_key: String,
    pub endpoint_id: String,
    pub secret_ref: String,
}

pub(super) fn derive_endpoint_material(secret_record: &[u8], backend_ref: &str) -> Result<EndpointMaterial> {
    let material = crate::fabric_crypto_identity::transport_endpoint_material(secret_record, backend_ref)?;
    Ok(EndpointMaterial {
        public_key: format!("ed25519:{}", material.public_key),
        endpoint_id: material.endpoint_id,
        secret_ref: material.handle_ref,
    })
}

pub(super) fn selected_backend_ref(config: &Config, source_class: &str) -> Result<String> {
    if source_class == KEY_SOURCE_MANAGED_BACKEND
        && let Some(backend_ref) = config.secret_backend_ref.as_deref()
    {
        crate::codec::require_content_ref_field(backend_ref, crate::codec::FieldLabel("managed secret backend ref"))?;
        return Ok(backend_ref.to_string());
    }
    backend_ref(source_class)
}

pub(super) fn backend_ref(source_class: &str) -> Result<String> {
    crate::codec::canonical_hash(&record("node-identity-backend", vec![
        record("class", vec![string(source_class)]),
        record("namespace", vec![string(IDENTITY_NAMESPACE_LABEL)]),
    ]))
}
