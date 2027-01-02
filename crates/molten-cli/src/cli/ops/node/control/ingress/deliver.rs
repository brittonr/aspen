pub(crate) fn deliver(input: super::super::super::command::control::IngressDeliver) -> molten::failures::Result<()> {
    let super::super::super::command::control::IngressDeliver {
        state_root,
        topic,
        envelope_ref,
        receipt_out,
    } = input;
    let delivered = molten::daemon_core::deliver_control_ingress(&molten::daemon_core::ControlIngressDeliverInput {
        state_root: &state_root,
        topic: &topic,
        envelope_ref: &envelope_ref,
    })?;
    crate::app::shared::io::emit_named_receipt(
        receipt_out.as_ref(),
        "node control ingress receipt",
        &delivered.ingress_receipt_value,
    )?;
    println!(
        "node control ingress deliver envelope={} request={} receipt={} enqueued={}",
        delivered.envelope_ref,
        delivered.request_ref,
        delivered.ingress_receipt_ref,
        if delivered.has_enqueued { "yes" } else { "no" }
    );
    debug_assert!(!delivered.envelope_ref.is_empty());
    debug_assert!(!delivered.ingress_receipt_ref.is_empty());
    Ok(())
}
