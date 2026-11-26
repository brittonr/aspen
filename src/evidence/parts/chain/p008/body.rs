
fn validate_producer(producer: &ChainProducer) -> Result<()> {
    validate::validate_producer(producer).map_err(evidence_failure)
}

fn validate_chain_link_shape(link: &ChainLink) -> Result<()> {
    validate::validate_chain_link_shape(link).map_err(evidence_failure)
}

fn validate_chain_predicate_receipt_shape(receipt: &ChainPredicateReceipt) -> Result<()> {
    validate::validate_chain_predicate_receipt_shape(receipt).map_err(evidence_failure)
}

fn validate_chain_fork_evidence_shape(fork: &ChainForkEvidence) -> Result<()> {
    validate::validate_chain_fork_evidence_shape(fork).map_err(evidence_failure)
}

fn validate_chain_anchor_shape(anchor: &ChainAnchor) -> Result<()> {
    validate::validate_chain_anchor_shape(anchor).map_err(evidence_failure)
}

fn validate_chain_checkpoint_shape(checkpoint: &ChainCheckpoint) -> Result<()> {
    validate::validate_chain_checkpoint_shape(checkpoint).map_err(evidence_failure)
}

fn require_ref(value: &str, field: &str) -> Result<()> {
    validate::require_ref(value, field).map_err(evidence_failure)
}

fn record_string(value: &Value<IoValue>, label: &str, field: &str) -> Result<String> {
    let value = value_to_iovalue(value);
    let record = value
        .collect_simple_record(label, Some(1))
        .ok_or_else(|| MoltenError::invalid_harness(format!("expected <{label} ...> for {field}")))?;
    required_string(&record[0], field)
}

fn record_optional_ref(value: &Value<IoValue>, label: &str) -> Result<Option<String>> {
    let value = value_to_iovalue(value);
    let record = value
        .collect_simple_record(label, Some(1))
        .ok_or_else(|| MoltenError::invalid_harness(format!("expected <{label} ...> optional ref")))?;
    let value = value_to_iovalue(&record[0]);
    if value.collect_simple_record("none", Some(0)).is_some() {
        Ok(None)
    } else if let Some(some) = value.collect_simple_record("some", Some(1)) {
        required_string(&some[0], label).map(Some)
    } else {
        Err(MoltenError::invalid_harness(format!("expected <some ref> or <none> for {label}")))
    }
}

fn record_ref_sequence(value: &Value<IoValue>, label: &str) -> Result<Vec<String>> {
    let value = value_to_iovalue(value);
    let record = value
        .collect_simple_record(label, Some(1))
        .ok_or_else(|| MoltenError::invalid_harness(format!("expected <{label} ...> ref sequence")))?;
    let sequence = record[0]
        .collect_sequence()
        .ok_or_else(|| MoltenError::invalid_harness(format!("expected sequence for {label}")))?;
    sequence.iter().map(|value| required_string(value, label)).collect()
}

fn record_u64(value: &Value<IoValue>, label: &str, field: &str) -> Result<u64> {
    let value = value_to_iovalue(value);
    let record = value
        .collect_simple_record(label, Some(1))
        .ok_or_else(|| MoltenError::invalid_harness(format!("expected <{label} ...> for {field}")))?;
    required_u64(&record[0], field)
}

fn require_schema(value: &Value<IoValue>, expected: &str, field: &str) -> Result<()> {
    let actual = required_string(value, field)?;
    if actual == expected {
        Ok(())
    } else {
        Err(MoltenError::invalid_harness(format!("unsupported {field} {actual}; expected {expected}")))
    }
}

fn required_string(value: &Value<IoValue>, field: &str) -> Result<String> {
    value
        .as_string()
        .map(|value| value.into_owned())
        .ok_or_else(|| MoltenError::invalid_harness(format!("expected string for {field}")))
}

fn required_u64(value: &Value<IoValue>, field: &str) -> Result<u64> {
    value
        .as_u64()
        .ok_or_else(|| MoltenError::invalid_harness(format!("expected u64 for {field}")))?
        .map_err(|error| MoltenError::invalid_harness(format!("u64 out of range for {field}: {error}")))
}

fn ensure_count_at_most(count: usize, maximum: usize, label: &str) -> Result<()> {
    if count > maximum {
        Err(MoltenError::invalid_harness(format!("{label} count {count} exceeds maximum {maximum}")))
    } else {
        Ok(())
    }
}

fn push_bounded<T>(values: &mut impl crate::bounded::VecSink<T>, value: T, maximum: usize, label: &str) -> Result<()> {
    let count = values
        .item_count()
        .checked_add(1)
        .ok_or_else(|| MoltenError::invalid_harness(format!("{label} count overflow")))?;
    ensure_count_at_most(count, maximum, label)?;
    values.push_item(value);
    Ok(())
}

#[cfg(test)]
mod tests {
    include!(concat!(env!("CARGO_MANIFEST_DIR"), "/src/evidence/parts/chain/tests/m000/p000/body.rs"));
    include!(concat!(env!("CARGO_MANIFEST_DIR"), "/src/evidence/parts/chain/tests/m000/p001/body.rs"));
    include!(concat!(env!("CARGO_MANIFEST_DIR"), "/src/evidence/parts/chain/tests/m000/p002/body.rs"));
    include!(concat!(env!("CARGO_MANIFEST_DIR"), "/src/evidence/parts/chain/tests/m000/p005/body.rs"));
    include!(concat!(env!("CARGO_MANIFEST_DIR"), "/src/evidence/parts/chain/tests/m000/p003/body.rs"));
    include!(concat!(env!("CARGO_MANIFEST_DIR"), "/src/evidence/parts/chain/tests/m000/p004/body.rs"));
    include!(concat!(env!("CARGO_MANIFEST_DIR"), "/src/evidence/parts/chain/tests/m000/p006/body.rs"));
}
