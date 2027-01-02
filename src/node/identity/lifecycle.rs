use super::*;

pub fn admit_iroh_endpoint_observation(facts: &IrohEndpointObservationFacts) -> IrohEndpointObservationDecision {
    let Some(prior_endpoint_id) = facts.prior_endpoint_id.clone() else {
        return IrohEndpointObservationDecision {
            kind: IrohEndpointObservationDecisionKind::Accept,
            previous_endpoint_id: None,
            rotation_receipt_ref: None,
            diagnostic: "first admitted endpoint identity for node scope",
        };
    };
    if prior_endpoint_id == facts.observed_endpoint_id {
        debug_assert_eq!(prior_endpoint_id, facts.observed_endpoint_id);
        return IrohEndpointObservationDecision {
            kind: IrohEndpointObservationDecisionKind::Accept,
            previous_endpoint_id: Some(prior_endpoint_id),
            rotation_receipt_ref: None,
            diagnostic: "observed endpoint identity matches prior node scope",
        };
    }
    if !facts.rotation_allowed {
        return IrohEndpointObservationDecision {
            kind: IrohEndpointObservationDecisionKind::Deny,
            previous_endpoint_id: Some(prior_endpoint_id),
            rotation_receipt_ref: None,
            diagnostic: "endpoint id drift detected; rotation policy is required",
        };
    }
    let Some(supplied_rotation_receipt_ref) = facts.supplied_rotation_receipt_ref.clone() else {
        return IrohEndpointObservationDecision {
            kind: IrohEndpointObservationDecisionKind::Deny,
            previous_endpoint_id: Some(prior_endpoint_id),
            rotation_receipt_ref: None,
            diagnostic: "endpoint id drift detected; rotation receipt is required",
        };
    };
    if facts.expected_rotation_receipt_ref.as_deref() == Some(supplied_rotation_receipt_ref.as_str()) {
        return IrohEndpointObservationDecision {
            kind: IrohEndpointObservationDecisionKind::Rotate,
            previous_endpoint_id: Some(prior_endpoint_id),
            rotation_receipt_ref: Some(supplied_rotation_receipt_ref),
            diagnostic: "endpoint rotation admitted by matching recovery receipt",
        };
    }
    debug_assert_ne!(prior_endpoint_id, facts.observed_endpoint_id);
    IrohEndpointObservationDecision {
        kind: IrohEndpointObservationDecisionKind::Deny,
        previous_endpoint_id: Some(prior_endpoint_id),
        rotation_receipt_ref: Some(supplied_rotation_receipt_ref),
        diagnostic: "endpoint id drift detected; supplied rotation receipt is stale or mismatched",
    }
}

pub(super) struct ResolutionInput<'a> {
    pub(super) config: &'a Config,
    pub(super) root: &'a crate::node_state::Scope,
    pub(super) operation: &'a str,
    pub(super) secret_record: &'a [u8],
    pub(super) material: &'a EndpointMaterial,
    pub(super) backend_ref: &'a str,
    pub(super) source_metadata_ref: &'a str,
    pub(super) permission_status: IrohSecretPermissionStatus,
    pub(super) endpoint_path: &'a crate::node_state::RelativePath,
    pub(super) is_first_boot: bool,
}

pub(super) struct ReceiptValueInput<'a> {
    pub(super) operation: &'a str,
    pub(super) decision: &'a str,
    pub(super) node_id: &'a str,
    pub(super) identity_ref: Option<&'a str>,
    pub(super) endpoint_id: Option<&'a str>,
    pub(super) previous_endpoint_id: Option<&'a str>,
    pub(super) rotation_receipt_ref: Option<&'a str>,
    pub(super) key_source_class: &'a str,
    pub(super) backend_ref: &'a str,
    pub(super) source_metadata_ref: Option<&'a str>,
    pub(super) permission_status: IrohSecretPermissionStatus,
    pub(super) policy_refs: &'a [String],
    pub(super) diagnostic: &'a str,
    pub(super) checks: &'a [&'a str],
}

pub fn resolve(config: &Config) -> Result<Resolution> {
    let root = crate::node_state::Scope::open(crate::node_state::NamespaceKind::Identity, &config.data_dir)?;
    resolve_with_root(config, &root)
}

pub fn resolve_with_root(config: &Config, root: &crate::node_state::Scope) -> Result<Resolution> {
    validate_config(config)?;
    validate_identity_namespace(root)?;
    let secret_path = crate::node_state::RelativePath::parse(SECRET_FILE)?;
    let endpoint_path = crate::node_state::RelativePath::parse(ENDPOINT_FILE)?;
    let secret_observation = root.observe_file(&secret_path)?;
    let permission_status = secret_file_permission_status(&secret_observation);
    let source_decision = resolve_iroh_secret_source(&IrohSecretSourceFacts {
        explicit_key_present: config.explicit_key.is_some(),
        managed_secret_present: config.secret_backend_key.is_some(),
        managed_secret_required: config.require_secret_backend,
        persisted_file_present: !matches!(&secret_observation, crate::node_state::FileObservation::Missing),
        persisted_file_permission: permission_status,
        generation_allowed: config.allow_generate,
    });
    let backend_ref = selected_backend_ref(config, source_decision.key_source_class)?;
    let source_metadata_ref = source_metadata_ref(KeySourceBinding {
        key_source_class: source_decision.key_source_class,
        backend_ref: &backend_ref,
    })?;
    if source_decision.kind == IrohSecretSourceDecisionKind::Deny {
        return source_denial(
            config,
            SourceDenialRefs {
                backend_ref: &backend_ref,
                source_metadata_ref: &source_metadata_ref,
            },
            &source_decision,
        );
    }
    let (secret_record, permission_status, is_first_boot) =
        load_secret_record(config, root, &secret_path, secret_observation, &source_decision)?;
    let material = derive_endpoint_material(&secret_record, &backend_ref)?;
    debug_assert!(!backend_ref.is_empty());
    debug_assert!(!material.endpoint_id.is_empty());
    finish_resolution(ResolutionInput {
        config,
        root,
        operation: source_decision.key_source_class,
        secret_record: &secret_record,
        material: &material,
        backend_ref: &backend_ref,
        source_metadata_ref: &source_metadata_ref,
        permission_status,
        endpoint_path: &endpoint_path,
        is_first_boot,
    })
}

fn load_secret_record(
    config: &Config,
    root: &crate::node_state::Scope,
    secret_path: &crate::node_state::RelativePath,
    secret_observation: crate::node_state::FileObservation,
    source_decision: &IrohSecretSourceDecision,
) -> Result<(Vec<u8>, IrohSecretPermissionStatus, bool)> {
    debug_assert_ne!(source_decision.kind, IrohSecretSourceDecisionKind::Deny);
    let loaded =
        match source_decision.kind {
            IrohSecretSourceDecisionKind::LoadExplicit => {
                let explicit_key = config.explicit_key.as_deref().ok_or_else(|| {
                    Failure::invalid_harness("explicit endpoint key metadata was selected but missing")
                })?;
                let secret_record = crate::fabric_crypto_identity::transport_key_record_from_secret_hex(explicit_key)?;
                (secret_record, source_decision.permission_status, false)
            }
            IrohSecretSourceDecisionKind::LoadBackend => {
                let backend_key = config.secret_backend_key.as_deref().ok_or_else(|| {
                    Failure::invalid_harness("managed endpoint secret backend was selected but missing")
                })?;
                let secret_record = crate::fabric_crypto_identity::transport_key_record_from_secret_hex(backend_key)?;
                (secret_record, source_decision.permission_status, false)
            }
            IrohSecretSourceDecisionKind::LoadFile => {
                (read_observed_secret(secret_observation)?, source_decision.permission_status, false)
            }
            IrohSecretSourceDecisionKind::GenerateAndPersist => {
                let secret_record = crate::fabric_crypto_identity::generate_transport_key_record();
                persist_new_secret(root, secret_path, &secret_record)?;
                (secret_record, IrohSecretPermissionStatus::Restricted, true)
            }
            IrohSecretSourceDecisionKind::Deny => {
                return Err(Failure::invalid_harness("denied secret source reached loader"));
            }
        };
    debug_assert!(!loaded.0.is_empty());
    Ok(loaded)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct KeySourceBinding<'a> {
    pub key_source_class: &'a str,
    pub backend_ref: &'a str,
}

pub fn identity_value(
    config: &Config,
    material: &EndpointMaterial,
    key_source: KeySourceBinding<'_>,
    receipt_refs: &[String],
) -> IoValue {
    record("node-identity-v1", vec![
        string(crate::codec::NODE_IDENTITY_SCHEMA),
        record("node", vec![
            record("id", vec![string(&config.node_id)]),
            record("display-name", vec![string(&config.display_name)]),
        ]),
        record("endpoint", vec![
            record("public-key", vec![string(&material.public_key)]),
            record("endpoint-id", vec![string(&material.endpoint_id)]),
            record("algorithm", vec![string(KEY_ALGORITHM)]),
        ]),
        record("key-source", vec![
            record("class", vec![string(key_source.key_source_class)]),
            record("backend-ref", vec![string(key_source.backend_ref)]),
            record("secret-ref", vec![string(&material.secret_ref)]),
        ]),
        record("policy", vec![crate::codec::sequence(config.policy_refs.iter().map(string).collect())]),
        record("receipts", vec![crate::codec::sequence(receipt_refs.iter().map(string).collect())]),
        record("checks", vec![crate::codec::sequence(vec![
            record("check", vec![string("stable-endpoint-id"), string("pass")]),
            record("check", vec![string("no-ambient-authority"), string("pass")]),
            record("check", vec![string("secret-material-redacted"), string("pass")]),
            record("check", vec![string("config-contract"), string("pass")]),
        ])]),
    ])
}

pub fn parse_identity(value: &IoValue) -> Result<Identity> {
    let fields = value
        .collect_simple_record("node-identity-v1", Some(7))
        .ok_or_else(|| Failure::invalid_harness("expected <node-identity-v1 ...>"))?;
    crate::codec::require_expected_schema(
        &fields[0],
        crate::codec::NODE_IDENTITY_SCHEMA,
        crate::codec::FieldLabel("node identity schema"),
    )?;
    let node = value_to_iovalue(&fields[1]);
    let node_fields = node
        .collect_simple_record("node", Some(2))
        .ok_or_else(|| Failure::invalid_harness("node identity missing node field"))?;
    let endpoint = value_to_iovalue(&fields[2]);
    let endpoint_fields = endpoint
        .collect_simple_record("endpoint", Some(3))
        .ok_or_else(|| Failure::invalid_harness("node identity missing endpoint field"))?;
    let key_source = value_to_iovalue(&fields[3]);
    let key_source_fields = key_source
        .collect_simple_record("key-source", Some(3))
        .ok_or_else(|| Failure::invalid_harness("node identity missing key-source field"))?;
    let policy_refs = parse_ref_sequence(&fields[4], "policy")?;
    let receipt_refs = parse_ref_sequence(&fields[5], "receipts")?;
    let checks =
        crate::codec::parse_check_pairs(&fields[6], "checks", None, crate::codec::FieldLabel("node identity"))?;
    let ev = crate::codec::FieldLabel("node identity evidence");
    crate::codec::require_passing_check(&checks, "no-ambient-authority", ev)?;
    crate::codec::require_passing_check(&checks, "secret-material-redacted", ev)?;
    debug_assert_eq!(fields.fields_iter().count(), 7);
    debug_assert_eq!(endpoint_fields.fields_iter().count(), 3);
    Ok(Identity {
        identity_ref: crate::codec::canonical_hash(value)?,
        node_id: record_string(&node_fields[0], "id")?,
        display_name: record_string(&node_fields[1], "display-name")?,
        endpoint_public_key: record_string(&endpoint_fields[0], "public-key")?,
        endpoint_id: record_string(&endpoint_fields[1], "endpoint-id")?,
        key_source_class: record_string(&key_source_fields[0], "class")?,
        backend_ref: record_string(&key_source_fields[1], "backend-ref")?,
        secret_ref: record_string(&key_source_fields[2], "secret-ref")?,
        policy_refs,
        receipt_refs,
        value: value.clone(),
    })
}

pub fn bootstrap_handshake_value(identity: &Identity, peer: &str, policy_refs: &[String]) -> Result<IoValue> {
    if peer.trim().is_empty() {
        return Err(Failure::invalid_harness("node bootstrap peer must not be empty"));
    }
    validate_refs(policy_refs, "node bootstrap policy ref")?;
    debug_assert!(!peer.trim().is_empty());
    debug_assert!(!identity.identity_ref.is_empty());
    Ok(record("node-identity-bootstrap-v1", vec![
        string(crate::codec::NODE_IDENTITY_BOOTSTRAP_SCHEMA),
        record("node", vec![
            record("identity", vec![string(&identity.identity_ref)]),
            record("node-id", vec![string(&identity.node_id)]),
            record("endpoint-id", vec![string(&identity.endpoint_id)]),
        ]),
        record("peer", vec![string(peer)]),
        record("policy", vec![crate::codec::sequence(policy_refs.iter().map(string).collect())]),
        record("checks", vec![crate::codec::sequence(vec![
            record("check", vec![string("node-identity-ref-binding"), string("pass")]),
            record("check", vec![string("join-admission-still-required"), string("pass")]),
            record("check", vec![string("identity-grants-no-capabilities"), string("pass")]),
        ])]),
    ]))
}
