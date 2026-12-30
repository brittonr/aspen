//! Supervisor receipt and ingress envelope writes.

pub(in super::super) fn write_supervisor_receipt(
    root: &crate::node_state::DirectoryRoot,
    input: &super::super::stamping::services::SupervisorReceiptValueInput<'_>,
) -> crate::failures::Result<String> {
    let value = super::super::stamping::services::supervisor_receipt_value(input)?;
    let receipt_ref = crate::codec::canonical_hash(&value)?;
    super::super::state::storage::write_preserves(
        root,
        &super::super::state::paths::control_supervisor_receipt_path(&receipt_ref)?,
        &value,
    )?;
    super::super::state::storage::import_artifact(root, &value)?;
    Ok(receipt_ref)
}

pub(in super::super) fn write_ingress_envelope_and_verify(
    root: &crate::node_state::DirectoryRoot,
    topic: &str,
    envelope: &super::super::vocabulary::transits::ControlIngressEnvelope,
) -> crate::failures::Result<()> {
    let path = super::super::state::paths::control_ingress_envelope_path(topic, &envelope.envelope_ref)?;
    super::super::state::storage::publish_preserves(root, &path, &envelope.value)?;
    let read_value = super::super::state::storage::read_preserves(root, &path)?;
    let read_envelope = super::super::preflight::delivery::parse_control_ingress_envelope(&read_value)?;
    if read_envelope.envelope_ref != envelope.envelope_ref {
        return Err(crate::failures::Failure::invalid_harness(format!(
            "node control ingress materialized envelope ref {} does not match written {}",
            read_envelope.envelope_ref, envelope.envelope_ref
        )));
    }
    Ok(())
}
