//! Status and shutdown dispatch and queue receipts.

pub(in super::super) fn prior_dispatch_for_request(
    root: &crate::node_state::DirectoryRoot,
    request: &crate::kernel::ControlRequest,
) -> crate::failures::Result<Option<super::super::vocabulary::outcomes::ControlDispatch>> {
    let receipt_path = super::super::store::paths::control_outbox_receipt_path(&request.request_ref)?;
    if !root.try_exists(&receipt_path)? {
        return Ok(None);
    }
    let archived_path = super::super::store::paths::control_outbox_request_path(&request.request_ref)?;
    if root.try_exists(&archived_path)? {
        let archived_value = super::super::store::storage::read_preserves(root, &archived_path)?;
        let archived_ref = crate::codec::canonical_hash(&archived_value)?;
        if archived_ref != request.request_ref {
            return Err(crate::failures::Failure::invalid_harness(
                "node control duplicate request conflicts with archived request evidence",
            ));
        }
    }
    let control_receipt_value = super::super::store::storage::read_preserves(root, &receipt_path)?;
    let control = crate::kernel::parse_control_receipt(&control_receipt_value)?;
    if control.request_ref != request.request_ref {
        return Err(crate::failures::Failure::invalid_harness(
            "node control duplicate receipt conflicts with request ref",
        ));
    }
    debug_assert_eq!(control.request_ref, request.request_ref);
    debug_assert!(!control.receipt_ref.is_empty());
    Ok(Some(super::super::vocabulary::outcomes::ControlDispatch {
        operation: request.operation.clone(),
        request_ref: request.request_ref.clone(),
        control_receipt_ref: control.receipt_ref,
        control_receipt_value: control.value,
        subreceipt_refs: control.subreceipt_refs,
    }))
}

pub(in super::super) fn write_dispatch_queue_receipt(
    root: &crate::node_state::DirectoryRoot,
    request: &crate::kernel::ControlRequest,
    phase: &str,
) -> crate::failures::Result<String> {
    let location_ref = super::super::store::storage::local_ref(
        "node-control-outbox-path",
        crate::codec::FieldLabel(
            &super::super::store::paths::control_outbox_receipt_path(&request.request_ref)?.display(),
        ),
    )?;
    let diagnostics = Vec::new();
    let queue_receipt = super::super::stamping::operations::queue_receipt_value(
        &super::super::stamping::operations::QueueReceiptValueInput {
            decision: "pass",
            phase,
            operation: &request.operation,
            request_ref: &request.request_ref,
            location_ref: &location_ref,
            diagnostics: &diagnostics,
        },
    )?;
    let queue_receipt_ref = crate::codec::canonical_hash(&queue_receipt)?;
    super::super::store::storage::write_preserves(
        root,
        &super::super::store::paths::dispatch_receipt_path(&request.request_ref)?,
        &queue_receipt,
    )?;
    super::super::store::storage::import_artifact(root, &queue_receipt)?;
    debug_assert!(!queue_receipt_ref.is_empty());
    debug_assert!(!phase.is_empty());
    Ok(queue_receipt_ref)
}

pub(in super::super) fn dispatch_status_request(
    root: &crate::node_state::DirectoryRoot,
    request: &crate::kernel::ControlRequest,
) -> crate::failures::Result<super::super::vocabulary::outcomes::ControlDispatch> {
    let status = super::super::lifecycle::running::status_local_node_with_request(root, request)?;
    super::super::store::storage::write_preserves(
        root,
        &super::super::store::paths::control_outbox_receipt_path(&request.request_ref)?,
        &status.control_receipt_value,
    )?;
    Ok(super::super::vocabulary::outcomes::ControlDispatch {
        operation: request.operation.clone(),
        request_ref: request.request_ref.clone(),
        control_receipt_ref: status.control_receipt_ref,
        control_receipt_value: status.control_receipt_value,
        subreceipt_refs: vec![status.health_ref],
    })
}

pub(in super::super) fn dispatch_shutdown_request(
    root: &crate::node_state::DirectoryRoot,
    request: &crate::kernel::ControlRequest,
) -> crate::failures::Result<super::super::vocabulary::outcomes::ControlDispatch> {
    let startup = super::super::store::leases::current_startup_receipt(root)?;
    let admission = super::super::lifecycle::stopping::admit_shutdown_request(root, request, &startup)?;
    let Some(plan) = admission.plan else {
        return super::super::route::gating::finalize_operation_dispatch(
            &super::super::route::gating::OperationFinalizeInput {
                state_root: root,
                request,
                startup_receipt_ref: &startup.receipt_ref,
                subreceipt_refs: &[],
                diagnostics: &admission.diagnostics,
            },
        );
    };
    let stop = super::super::lifecycle::stopping::execute_shutdown_plan(root, request, &plan)?;
    super::super::store::storage::write_preserves(
        root,
        &super::super::store::paths::control_outbox_receipt_path(&request.request_ref)?,
        &stop.control_receipt_value,
    )?;
    debug_assert!(!stop.control_receipt_ref.is_empty());
    debug_assert!(!stop.shutdown_ref.is_empty());
    Ok(super::super::vocabulary::outcomes::ControlDispatch {
        operation: request.operation.clone(),
        request_ref: request.request_ref.clone(),
        control_receipt_ref: stop.control_receipt_ref,
        control_receipt_value: stop.control_receipt_value,
        subreceipt_refs: vec![stop.shutdown_ref],
    })
}

#[derive(Debug, Clone, Copy)]
pub(in super::super) struct ControlProvenanceInput<'a> {
    pub(in super::super) state_root: &'a crate::node_state::DirectoryRoot,
    pub(in super::super) request: &'a crate::kernel::ControlRequest,
    pub(in super::super) artifact_ref: &'a str,
    pub(in super::super) operation: &'a str,
    pub(in super::super) subreceipt_kind: &'a str,
}

pub(in super::super) fn evaluate_control_provenance(
    input: &ControlProvenanceInput<'_>,
) -> crate::failures::Result<crate::lineage_meta::Evaluation> {
    let mut provenance_diagnostics = Vec::with_capacity(input.request.evidence_refs.len().saturating_add(1));
    if input.request.evidence_refs.is_empty() {
        provenance_diagnostics.push("node control provenance evidence refs missing".to_string());
    }
    let mut provenance_values = Vec::with_capacity(input.request.evidence_refs.len());
    let mut build_verification_values = Vec::with_capacity(input.request.evidence_refs.len());
    for evidence_ref in &input.request.evidence_refs {
        match super::super::store::storage::read_ledger_artifact(input.state_root, evidence_ref) {
            Ok(value) => {
                if crate::lineage_meta::parse_build_verification_receipt(&value).is_ok() {
                    build_verification_values.push(value);
                } else {
                    provenance_values.push(value);
                }
            }
            Err(error) => provenance_diagnostics
                .push(format!("node control provenance evidence {evidence_ref} not found in node ledger: {error}")),
        }
    }
    let evaluation = crate::lineage_meta::evaluate(&crate::lineage_meta::EvaluationInput {
        operation: input.operation,
        profile: "node-control",
        artifact_ref: input.artifact_ref,
        provenance_values: &provenance_values,
        build_verification_values: &build_verification_values,
        prior_diagnostics: &provenance_diagnostics,
    })?;
    super::super::store::storage::write_preserves(
        input.state_root,
        &super::super::store::paths::control_operation_subreceipt_path(
            &input.request.request_ref,
            crate::codec::FieldLabel(input.subreceipt_kind),
        )?,
        &evaluation.receipt_value,
    )?;
    super::super::store::storage::import_artifact(input.state_root, &evaluation.receipt_value)?;
    debug_assert!(!evaluation.receipt_ref.is_empty());
    debug_assert!(!input.artifact_ref.is_empty());
    Ok(evaluation)
}
