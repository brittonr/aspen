use super::*;

pub(super) fn source_metadata_ref(key_source: KeySourceBinding<'_>) -> Result<String> {
    crate::codec::canonical_hash(&record("node-identity-source-metadata", vec![
        record("class", vec![string(key_source.key_source_class)]),
        record("backend-ref", vec![string(key_source.backend_ref)]),
        record("path-class", vec![string("node-state-redacted")]),
        record("namespace", vec![string(IDENTITY_NAMESPACE_LABEL)]),
    ]))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EndpointRotation<'a> {
    pub previous_endpoint_id: &'a str,
    pub next_endpoint_id: &'a str,
}

pub fn admitted_rotation_receipt_ref(rotation: EndpointRotation<'_>, policy_refs: &[String]) -> Result<String> {
    validate_endpoint_id(rotation.previous_endpoint_id, crate::codec::FieldLabel("previous endpoint id"))?;
    validate_endpoint_id(rotation.next_endpoint_id, crate::codec::FieldLabel("next endpoint id"))?;
    validate_refs(policy_refs, "node identity rotation policy ref")?;
    crate::codec::canonical_hash(&record("node-identity-rotation-admission-v1", vec![
        record("previous-endpoint-id", vec![string(rotation.previous_endpoint_id)]),
        record("next-endpoint-id", vec![string(rotation.next_endpoint_id)]),
        record("policy", vec![crate::codec::sequence(policy_refs.iter().map(string).collect())]),
        record("checks", vec![crate::codec::sequence(vec![
            record("check", vec![string("operator-authority-required"), string("pass")]),
            record("check", vec![string("peer-refresh-obligation-recorded"), string("pass")]),
        ])]),
    ]))
}

pub(super) fn validate_identity_namespace(root: &crate::node_state::Scope) -> Result<()> {
    match root.kind() {
        crate::node_state::NamespaceKind::Identity | crate::node_state::NamespaceKind::Secrets => Ok(()),
        other => Err(Failure::invalid_harness(format!(
            "node identity requires identity or secrets namespace, got {other:?}"
        ))),
    }
}

pub(super) fn validate_config(config: &Config) -> Result<()> {
    if config.node_id.trim().is_empty() {
        return Err(Failure::invalid_harness("node id must not be empty"));
    }
    if config.display_name.trim().is_empty() {
        return Err(Failure::invalid_harness("node display name must not be empty"));
    }
    if config.data_dir.as_os_str().is_empty() {
        return Err(Failure::invalid_harness("node data dir must not be empty"));
    }
    if let Some(backend_ref) = config.secret_backend_ref.as_deref() {
        crate::codec::require_content_ref_field(backend_ref, crate::codec::FieldLabel("managed secret backend ref"))?;
    }
    if let Some(rotation_receipt_ref) = config.rotation_receipt_ref.as_deref() {
        crate::codec::require_content_ref_field(
            rotation_receipt_ref,
            crate::codec::FieldLabel("node identity rotation receipt ref"),
        )?;
    }
    debug_assert!(!config.node_id.trim().is_empty());
    debug_assert!(!config.display_name.trim().is_empty());
    validate_refs(&config.policy_refs, "node identity policy ref")
}

pub(super) fn persist_new_secret(
    root: &crate::node_state::Scope,
    path: &crate::node_state::RelativePath,
    secret_record: &[u8],
) -> Result<()> {
    root.write_new_restricted(path, secret_record, OWNER_ONLY_SECRET_FILE_MODE)
}

pub(super) fn read_observed_secret(observation: crate::node_state::FileObservation) -> Result<Vec<u8>> {
    let crate::node_state::FileObservation::Regular(file) = observation else {
        return Err(Failure::invalid_harness("persisted endpoint secret changed after source selection"));
    };
    file.read_bounded(crate::node_state::MAX_NODE_SECRET_BYTES)
}

pub(super) fn secret_file_permission_status(
    observation: &crate::node_state::FileObservation,
) -> IrohSecretPermissionStatus {
    match observation {
        crate::node_state::FileObservation::Missing => IrohSecretPermissionStatus::NotPresent,
        crate::node_state::FileObservation::NonRegular(_) => IrohSecretPermissionStatus::Unsafe,
        crate::node_state::FileObservation::Regular(file) => {
            #[cfg(unix)]
            {
                file.unix_mode().map_or(IrohSecretPermissionStatus::Unsupported, |mode| {
                    if mode & GROUP_OR_OTHER_SECRET_PERMISSION_BITS == 0 {
                        IrohSecretPermissionStatus::Restricted
                    } else {
                        IrohSecretPermissionStatus::Unsafe
                    }
                })
            }
            #[cfg(not(unix))]
            {
                let _ = file;
                IrohSecretPermissionStatus::Unsupported
            }
        }
    }
}

pub(super) fn optional_ref_value(value: Option<&str>) -> IoValue {
    crate::codec::optional_ref_value(value)
}

pub(super) fn optional_string_value(value: Option<&str>) -> IoValue {
    crate::codec::optional_string_value(value)
}

pub(super) fn validate_refs(refs: &[String], field: &str) -> Result<()> {
    crate::codec::validate_content_ref_fields(refs, field)
}

pub(super) fn validate_endpoint_id(endpoint_id: &str, field: crate::codec::FieldLabel<'_>) -> Result<()> {
    if endpoint_id.starts_with(IROH_ENDPOINT_PREFIX) && endpoint_id.len() > IROH_ENDPOINT_PREFIX.len() {
        return Ok(());
    }
    Err(Failure::invalid_harness(format!(
        "expected Iroh endpoint id for {}, got {endpoint_id}",
        field.as_str()
    )))
}

pub(crate) fn parse_ref_sequence(value: &Value<IoValue>, label: &str) -> Result<Vec<String>> {
    let value = value_to_iovalue(value);
    let record = value
        .collect_simple_record(label, Some(1))
        .ok_or_else(|| Failure::invalid_harness(format!("expected <{label} ...>")))?;
    let values = record[0]
        .collect_sequence()
        .ok_or_else(|| Failure::invalid_harness(format!("expected sequence for {label}")))?;
    values
        .iter()
        .map(|value| {
            let reference = required_string(value, label)?;
            crate::codec::require_content_ref_field(&reference, crate::codec::FieldLabel(label))?;
            Ok(reference)
        })
        .collect()
}

pub(crate) fn record_string(value: &Value<IoValue>, label: &str) -> Result<String> {
    let value = value_to_iovalue(value);
    let record = value
        .collect_simple_record(label, Some(1))
        .ok_or_else(|| Failure::invalid_harness(format!("expected <{label} ...>")))?;
    required_string(&record[0], label)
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
