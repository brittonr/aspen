//! Artifact value builders that return the `IOValue` the facade returned before the extraction.
// r[impl molten.resources.no_std_retention_and_resources_kernels]

pub fn class_profile_value(
    input: &molten_retention_core::holds::standing::ClassProfileInput,
) -> crate::failures::Result<preserves::IOValue> {
    super::bridge::io_result(molten_retention_core::holds::standing::class_profile_value(input))
}

pub fn pin_value(
    input: &molten_retention_core::holds::anchor::PinInput,
) -> crate::failures::Result<preserves::IOValue> {
    super::bridge::io_result(molten_retention_core::holds::anchor::pin_value(input))
}

pub fn reference_index_value(
    input: &molten_retention_core::holds::reach::ReferenceIndexInput,
) -> crate::failures::Result<preserves::IOValue> {
    super::bridge::io_result(molten_retention_core::holds::reach::reference_index_value(input))
}

pub fn evidence_admission_value(
    input: &molten_retention_core::screen::consent::EvidenceAdmissionInput<'_>,
) -> crate::failures::Result<preserves::IOValue> {
    super::bridge::io_result(molten_retention_core::screen::consent::evidence_admission_value(input))
}

pub fn destructive_evidence_value(
    input: &molten_retention_core::screen::dossier::DestructiveEvidence,
) -> crate::failures::Result<preserves::IOValue> {
    super::bridge::io_result(molten_retention_core::screen::dossier::destructive_evidence_value(input))
}

pub fn remote_gc_clearance_value(
    input: &molten_retention_core::peer::slip::RemoteGcClearanceInput<'_>,
) -> crate::failures::Result<preserves::IOValue> {
    super::bridge::io_result(molten_retention_core::peer::slip::remote_gc_clearance_value(input))
}

pub fn remote_gc_clearance_request_value(
    input: &molten_retention_core::peer::ask::RemoteGcClearanceRequestInput<'_>,
) -> crate::failures::Result<preserves::IOValue> {
    super::bridge::io_result(molten_retention_core::peer::ask::remote_gc_clearance_request_value(input))
}

pub fn remote_gc_clearance_response_value(
    request: &molten_retention_core::peer::ask::RemoteGcClearanceRequest,
    clearance: &molten_retention_core::peer::slip::RemoteGcClearance,
    decision: &str,
    diagnostics: &[String],
) -> crate::failures::Result<preserves::IOValue> {
    super::bridge::io_result(molten_retention_core::peer::answer::remote_gc_clearance_response_value(
        request,
        clearance,
        decision,
        diagnostics,
    ))
}

pub fn remote_gc_clearance_import_value(
    input: &molten_retention_core::peer::intake::RemoteGcClearanceImportValueInput<'_>,
) -> crate::failures::Result<preserves::IOValue> {
    super::bridge::io_result(molten_retention_core::peer::intake::remote_gc_clearance_import_value(input))
}

pub fn gc_plan_value(
    input: &molten_retention_core::sweep::draft::GcPlanValueInput<'_>,
) -> crate::failures::Result<preserves::IOValue> {
    super::bridge::io_result(molten_retention_core::sweep::draft::gc_plan_value(input))
}

/// The live workflow record over the request, response, and import the caller holds.
#[derive(Debug, Clone, Copy)]
pub struct RemoteGcClearanceLiveWorkflowValueInput<'a> {
    pub request_value: &'a dyn super::bridge::ArtifactValue,
    pub response_value: &'a dyn super::bridge::ArtifactValue,
    pub import_value: &'a dyn super::bridge::ArtifactValue,
    pub request_control_ref: &'a str,
    pub request_publish_ref: &'a str,
    pub request_receive_ref: &'a str,
    pub request_ingress_ref: &'a str,
    pub response_control_ref: &'a str,
    pub response_publish_ref: &'a str,
    pub response_receive_ref: &'a str,
    pub response_ingress_ref: &'a str,
    pub transport_diagnostics: &'a [String],
}

pub fn remote_gc_clearance_live_workflow_value(
    input: &RemoteGcClearanceLiveWorkflowValueInput<'_>,
) -> crate::failures::Result<preserves::IOValue> {
    let request_value = input.request_value.packed()?;
    let response_value = input.response_value.packed()?;
    let import_value = input.import_value.packed()?;
    let value = super::bridge::io_result(molten_retention_core::peer::relay::remote_gc_clearance_live_workflow_value(
        &molten_retention_core::peer::relay::RemoteGcClearanceLiveWorkflowValueInput {
            request_value: &request_value,
            response_value: &response_value,
            import_value: &import_value,
            request_control_ref: input.request_control_ref,
            request_publish_ref: input.request_publish_ref,
            request_receive_ref: input.request_receive_ref,
            request_ingress_ref: input.request_ingress_ref,
            response_control_ref: input.response_control_ref,
            response_publish_ref: input.response_publish_ref,
            response_receive_ref: input.response_receive_ref,
            response_ingress_ref: input.response_ingress_ref,
            transport_diagnostics: input.transport_diagnostics,
        },
    ))?;
    debug_assert!(!input.request_control_ref.is_empty());
    debug_assert!(!input.response_control_ref.is_empty());
    Ok(value)
}
