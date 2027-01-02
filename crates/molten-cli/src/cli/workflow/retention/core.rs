pub(crate) fn class(args: super::command::base::Class) -> molten::failures::Result<()> {
    let super::command::base::Class {
        class_name,
        minimum_age_seconds,
        maximum_age_seconds,
        deletion_authority_ref,
        policy_refs,
        has_secret_redaction_hook,
        has_remote_gc_plan,
        has_compaction,
        out,
    } = args;
    let value = molten::custody::class_profile_value(&molten::custody::ClassProfileInput {
        class_name: class_name.clone(),
        minimum_age_seconds,
        maximum_age_seconds,
        deletion_authority_ref,
        policy_refs,
        has_secret_redaction_hook,
        has_remote_gc_plan,
        can_compact: has_compaction,
    })?;
    let profile = molten::custody::parse_class_profile(&value)?;
    debug_assert!(!profile.profile_ref.is_empty(), "class profile ref must be non-empty");
    debug_assert_eq!(profile.class_name, class_name, "parsed class profile must match class_name");
    let is_written_to_file = super::io::write_optional_preserves(out.as_ref(), &value)?;
    crate::app::shared::io::print_or_log_summary(
        is_written_to_file,
        &format!("retention class ref={} class={}", profile.profile_ref, profile.class_name),
    );
    Ok(())
}

pub(crate) fn pin(args: super::command::base::Pin) -> molten::failures::Result<()> {
    let super::command::base::Pin {
        root,
        object_ref,
        object_kind,
        retention_class,
        source,
        reason,
        owner_ref,
        expiry_ref,
        policy_refs,
        evidence_refs,
        has_authority,
        pin_out,
        receipt_out,
    } = args;
    let operation = molten::custody::pin_object(&root, molten::custody::PinInput {
        object_ref,
        object_kind,
        retention_class,
        source,
        reason,
        owner_ref,
        expiry_ref,
        policy_refs,
        evidence_refs,
        has_authority,
    })?;
    debug_assert!(!operation.pin.pin_ref.is_empty(), "pin_ref must be non-empty");
    debug_assert!(!operation.receipt.receipt_ref.is_empty(), "pin receipt_ref must be non-empty");
    super::io::write_optional_preserves(pin_out.as_ref(), &operation.pin.value)?;
    let is_receipt_written = super::io::write_optional_preserves(receipt_out.as_ref(), &operation.receipt.value)?;
    crate::app::shared::io::print_or_log_summary(
        is_receipt_written,
        &format!(
            "retention pin decision={} pin={} receipt={}",
            operation.receipt.decision, operation.pin.pin_ref, operation.receipt.receipt_ref
        ),
    );
    Ok(())
}

pub(crate) fn unpin(args: super::command::base::Unpin) -> molten::failures::Result<()> {
    let super::command::base::Unpin {
        root,
        pin_ref,
        requester_ref,
        policy_refs,
        evidence_refs,
        has_authority,
        receipt_out,
    } = args;
    let receipt = molten::custody::unpin_object(molten::custody::UnpinObjectInput {
        root: &root,
        pin_ref: &pin_ref,
        requester_ref: &requester_ref,
        policy_refs: &policy_refs,
        evidence_refs: &evidence_refs,
        has_authority,
    })?;
    debug_assert!(!receipt.decision.is_empty(), "unpin decision must be non-empty");
    debug_assert!(!receipt.receipt_ref.is_empty(), "unpin receipt_ref must be non-empty");
    let is_written_to_file = super::io::write_optional_preserves(receipt_out.as_ref(), &receipt.value)?;
    crate::app::shared::io::print_or_log_summary(
        is_written_to_file,
        &format!("retention unpin decision={} pin={} receipt={}", receipt.decision, pin_ref, receipt.receipt_ref),
    );
    Ok(())
}

pub(crate) fn admit(args: super::command::base::Admit) -> molten::failures::Result<()> {
    let super::command::base::Admit {
        root,
        kind,
        decision,
        requester_ref,
        object_ref,
        object_kind,
        retention_class,
        action,
        bound_refs,
        retained_refs,
        remote_refs,
        is_reference_index_complete,
        is_stale,
        revoked_refs,
        diagnostics,
        out,
    } = args;
    let admission = molten::custody::store_evidence_admission(&root, &molten::custody::EvidenceAdmissionInput {
        kind: &kind,
        decision: &decision,
        requester_ref: &requester_ref,
        object_ref: &object_ref,
        object_kind: &object_kind,
        retention_class: &retention_class,
        action: &action,
        bound_refs: &bound_refs,
        retained_refs: &retained_refs,
        remote_refs: &remote_refs,
        is_reference_index_complete,
        is_current: !is_stale,
        revoked_refs: &revoked_refs,
        diagnostics: &diagnostics,
    })?;
    debug_assert!(!admission.admission_ref.is_empty(), "admission_ref must be non-empty");
    debug_assert!(!admission.decision.is_empty(), "admission decision must be non-empty");
    let is_written_to_file = super::io::write_optional_preserves(out.as_ref(), &admission.value)?;
    crate::app::shared::io::print_or_log_summary(
        is_written_to_file,
        &format!(
            "retention admission ref={} kind={} decision={}",
            admission.admission_ref, admission.kind, admission.decision
        ),
    );
    Ok(())
}
