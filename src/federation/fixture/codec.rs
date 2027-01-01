use super::*;

pub(super) fn parse_inventory_payload(value: &IoValue) -> Result<(String, Vec<Resource>, Vec<Delegate>)> {
    let fields = value
        .collect_simple_record("federation-inventory-payload", Some(4))
        .ok_or_else(|| MoltenError::invalid_harness("expected federation inventory payload"))?;
    let peer = record_string(&fields[0], "peer")?;
    let resources_field = value_to_iovalue(&fields[1]);
    let resources_record = resources_field
        .collect_simple_record("resources", Some(1))
        .ok_or_else(|| MoltenError::invalid_harness("expected federation inventory resources"))?;
    let resource_values = resources_record[0]
        .collect_sequence()
        .ok_or_else(|| MoltenError::invalid_harness("federation inventory resources must be a sequence"))?;
    let resources = resource_values
        .iter()
        .map(|resource| parse_resource(&value_to_iovalue(resource)))
        .collect::<Result<Vec<_>>>()?;
    let delegates_field = value_to_iovalue(&fields[2]);
    let delegates_record = delegates_field
        .collect_simple_record("delegates", Some(1))
        .ok_or_else(|| MoltenError::invalid_harness("expected federation inventory delegates"))?;
    let delegate_values = delegates_record[0]
        .collect_sequence()
        .ok_or_else(|| MoltenError::invalid_harness("federation inventory delegates must be a sequence"))?;
    let delegates = delegate_values
        .iter()
        .map(|delegate| parse_delegate_unverified(&value_to_iovalue(delegate)))
        .collect::<Result<Vec<_>>>()?;
    let checks = parse_checks(&fields[3])?;
    require_check(&checks, "inventory-does-not-import")?;
    Ok((peer, resources, delegates))
}

pub(super) fn parse_resource(value: &IoValue) -> Result<Resource> {
    let fields = value
        .collect_simple_record("federated-resource", Some(5))
        .ok_or_else(|| MoltenError::invalid_harness("expected federated resource"))?;
    let resource = Resource::new(
        record_string(&fields[0], "type")?,
        record_string(&fields[1], "ref")?,
        record_string(&fields[2], "schema")?,
        record_string(&fields[3], "transport")?,
        record_string(&fields[4], "source-peer")?,
    );
    validate_resource(&resource)?;
    Ok(resource)
}

pub(super) fn signature_record(
    payload: &IoValue,
    signer: &str,
    purpose: &str,
    trust_root: &str,
    key: &str,
) -> Result<IoValue> {
    if signer.trim().is_empty() {
        return Err(MoltenError::invalid_harness("federation signer must not be empty"));
    }
    if trust_root.trim().is_empty() {
        return Err(MoltenError::invalid_harness("federation trust root must not be empty"));
    }
    Ok(record("signature", vec![
        record("signer", vec![string(signer)]),
        record("purpose", vec![string(purpose)]),
        record("trust-root", vec![string(trust_root)]),
        record("algorithm", vec![string(SIGNATURE_ALGORITHM)]),
        record("value", vec![string(&signature_for(payload, signer, purpose, trust_root, key)?)]),
    ]))
}

pub(super) fn verify_signature_record(
    value: &Value<IoValue>,
    payload: &IoValue,
    purpose: &str,
    trust_root: &str,
    key: &str,
) -> Result<(String, String)> {
    let value = value_to_iovalue(value);
    let fields = value
        .collect_simple_record("signature", Some(5))
        .ok_or_else(|| MoltenError::invalid_harness("expected federation signature"))?;
    let signer = record_string(&fields[0], "signer")?;
    let actual_purpose = record_string(&fields[1], "purpose")?;
    if actual_purpose != purpose {
        return Err(MoltenError::invalid_harness(format!(
            "federation signature purpose {actual_purpose} does not match {purpose}"
        )));
    }
    let actual_trust_root = record_string(&fields[2], "trust-root")?;
    if actual_trust_root != trust_root {
        return Err(MoltenError::invalid_harness(format!(
            "federation signature trust root {actual_trust_root} does not match {trust_root}"
        )));
    }
    let algorithm = record_string(&fields[3], "algorithm")?;
    if algorithm != SIGNATURE_ALGORITHM {
        return Err(MoltenError::invalid_harness(format!("unsupported federation signature algorithm {algorithm}")));
    }
    let signature = record_string(&fields[4], "value")?;
    let expected = signature_for(payload, &signer, purpose, &actual_trust_root, key)?;
    if signature != expected {
        return Err(MoltenError::invalid_harness("federation signature verification failed"));
    }
    Ok((signer, actual_trust_root))
}

fn signature_for(payload: &IoValue, signer: &str, purpose: &str, trust_root: &str, key: &str) -> Result<String> {
    let mut material = canonical_bytes(payload)?;
    material.extend_from_slice(signer.as_bytes());
    material.push(0);
    material.extend_from_slice(purpose.as_bytes());
    material.push(0);
    material.extend_from_slice(trust_root.as_bytes());
    material.push(0);
    material.extend_from_slice(key.as_bytes());
    Ok(content_ref_from_bytes(&material))
}

pub(super) fn validate_resource(resource: &Resource) -> Result<()> {
    let required = [
        &resource.resource_type,
        &resource.schema,
        &resource.transport,
        &resource.source_peer,
    ];
    if required.iter().any(|field| field.trim().is_empty()) {
        return Err(MoltenError::invalid_harness("federated resource fields must not be empty"));
    }
    require_ref(&resource.resource_ref, "federated resource ref")
}

pub(super) fn validate_peer(peer: &str) -> Result<()> {
    crate::codec::validate_non_blank(peer, "federation peer")
}

pub(super) fn validate_refs(refs: &[String], field: &str) -> Result<()> {
    crate::codec::validate_content_ref_fields(refs, field)
}

pub(super) fn require_ref(reference: &str, field: &str) -> Result<()> {
    crate::codec::require_content_ref_field(reference, field)
}

pub(super) fn parse_ref_sequence(value: &Value<IoValue>, label: &str) -> Result<Vec<String>> {
    let value = value_to_iovalue(value);
    let record = value
        .collect_simple_record(label, Some(1))
        .ok_or_else(|| MoltenError::invalid_harness(format!("expected <{label} ...>")))?;
    let values = record[0]
        .collect_sequence()
        .ok_or_else(|| MoltenError::invalid_harness(format!("expected sequence for {label}")))?;
    values
        .iter()
        .map(|value| {
            let reference = required_string(value, label)?;
            require_ref(&reference, label)?;
            Ok(reference)
        })
        .collect()
}

pub(super) fn parse_checks(value: &Value<IoValue>) -> Result<Vec<(String, String)>> {
    crate::codec::parse_check_pairs(value, "checks", None, "federation")
}

pub(super) fn require_check(checks: &[(String, String)], name: &str) -> Result<()> {
    crate::codec::require_passing_check(checks, name, "federation evidence")
}

pub(super) fn record_value(value: &Value<IoValue>, label: &str) -> Result<IoValue> {
    let value = value_to_iovalue(value);
    let record = value
        .collect_simple_record(label, Some(1))
        .ok_or_else(|| MoltenError::invalid_harness(format!("expected <{label} ...>")))?;
    Ok(value_to_iovalue(&record[0]))
}

pub(super) fn record_string(value: &Value<IoValue>, label: &str) -> Result<String> {
    let value = value_to_iovalue(value);
    let record = value
        .collect_simple_record(label, Some(1))
        .ok_or_else(|| MoltenError::invalid_harness(format!("expected <{label} ...>")))?;
    required_string(&record[0], label)
}

pub(super) fn require_schema(value: &Value<IoValue>, expected: &str, field: &str) -> Result<()> {
    crate::codec::require_expected_schema(value, expected, field)
}

pub(super) fn required_string(value: &Value<IoValue>, field: &str) -> Result<String> {
    crate::codec::required_string_field(value, field)
}

pub(super) fn ensure_count_at_most(count: usize, maximum: usize, label: &str) -> Result<()> {
    if count > maximum {
        Err(MoltenError::invalid_harness(format!("{label} count {count} exceeds maximum {maximum}")))
    } else {
        Ok(())
    }
}

pub(super) fn push_bounded<T>(
    values: &mut impl crate::bounded::VecSink<T>,
    value: T,
    maximum: usize,
    label: &str,
) -> Result<()> {
    crate::bounded::push(values, value, maximum, label)
}
