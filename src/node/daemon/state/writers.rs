//! Supervisor receipt and ingress envelope writes.

pub(in super::super) fn write_supervisor_receipt(
    root: &crate::node_state::DirectoryRoot,
    input: &super::super::services::SupervisorReceiptValueInput<'_>,
) -> crate::failures::Result<String> {
    let value = super::super::services::supervisor_receipt_value(input)?;
    let receipt_ref = crate::codec::canonical_hash(&value)?;
    super::super::storage::write_preserves(
        root,
        &super::super::paths::control_supervisor_receipt_path(&receipt_ref)?,
        &value,
    )?;
    super::super::storage::import_artifact(root, &value)?;
    Ok(receipt_ref)
}

pub(in super::super) fn write_ingress_envelope_and_verify(
    root: &crate::node_state::DirectoryRoot,
    topic: &str,
    envelope: &super::super::transits::ControlIngressEnvelope,
) -> crate::failures::Result<()> {
    let path = super::super::paths::control_ingress_envelope_path(topic, &envelope.envelope_ref)?;
    super::super::storage::publish_preserves(root, &path, &envelope.value)?;
    let read_value = super::super::storage::read_preserves(root, &path)?;
    let read_envelope = super::super::delivery::parse_control_ingress_envelope(&read_value)?;
    if read_envelope.envelope_ref != envelope.envelope_ref {
        return Err(crate::failures::Failure::invalid_harness(format!(
            "node control ingress materialized envelope ref {} does not match written {}",
            read_envelope.envelope_ref, envelope.envelope_ref
        )));
    }
    Ok(())
}
