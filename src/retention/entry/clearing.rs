//! Remote GC clearances, requests, responses, imports, and live workflows in the capability store.
// r[impl molten.resources.no_std_retention_and_resources_kernels]

#[derive(Debug, Clone, Copy)]
pub struct RemoteGcClearanceResponseInput<'a, Root: ?Sized = std::path::Path> {
    pub root: &'a Root,
    pub request_value: &'a dyn super::super::bridge::ArtifactValue,
    pub evidence_refs: &'a [String],
    pub retained_refs: &'a [String],
    pub is_current: bool,
    pub revoked_refs: &'a [String],
    pub diagnostics: &'a [String],
}

#[derive(Debug, Clone, Copy)]
pub struct RemoteGcClearanceImportInput<'a, Root: ?Sized = std::path::Path> {
    pub root: &'a Root,
    pub request_value: &'a dyn super::super::bridge::ArtifactValue,
    pub response_value: &'a dyn super::super::bridge::ArtifactValue,
    pub expected_peer_ref: Option<&'a str>,
    pub expected_remote_ref: Option<&'a str>,
}

fn open(root: &std::path::Path) -> crate::failures::Result<super::super::CapabilityRetentionRoot> {
    super::super::stockroom::open_capability_retention_root(root)
}

pub fn store_remote_gc_clearance(
    root: &std::path::Path,
    input: &molten_retention_core::peer::slip::RemoteGcClearanceInput<'_>,
) -> crate::failures::Result<molten_retention_core::peer::slip::RemoteGcClearance> {
    store_remote_gc_clearance_with_root(&open(root)?, input)
}

pub fn store_remote_gc_clearance_with_root(
    root: &super::super::CapabilityRetentionRoot,
    input: &molten_retention_core::peer::slip::RemoteGcClearanceInput<'_>,
) -> crate::failures::Result<molten_retention_core::peer::slip::RemoteGcClearance> {
    super::super::stockroom::ensure_store(root)?;
    let value = molten_retention_core::peer::slip::remote_gc_clearance_value(input)?;
    let clearance = molten_retention_core::peer::slip::parse_remote_gc_clearance(&value)?;
    let clearances = molten_retention_core::port::Directory::RemoteClearances;
    super::super::stockroom::write_artifact(root, clearances, &clearance.clearance_ref, &clearance.value)?;
    Ok(clearance)
}

pub fn store_remote_gc_clearance_request(
    root: &std::path::Path,
    input: &molten_retention_core::peer::ask::RemoteGcClearanceRequestInput<'_>,
) -> crate::failures::Result<molten_retention_core::peer::ask::RemoteGcClearanceRequest> {
    store_remote_gc_clearance_request_with_root(&open(root)?, input)
}

pub fn store_remote_gc_clearance_request_with_root(
    root: &super::super::CapabilityRetentionRoot,
    input: &molten_retention_core::peer::ask::RemoteGcClearanceRequestInput<'_>,
) -> crate::failures::Result<molten_retention_core::peer::ask::RemoteGcClearanceRequest> {
    super::super::stockroom::ensure_store(root)?;
    let value = molten_retention_core::peer::ask::remote_gc_clearance_request_value(input)?;
    let request = molten_retention_core::peer::ask::parse_remote_gc_clearance_request(&value)?;
    let requests = molten_retention_core::port::Directory::RemoteClearanceRequests;
    super::super::stockroom::write_artifact(root, requests, &request.request_ref, &request.value)?;
    Ok(request)
}

pub fn store_remote_gc_clearance_response(
    input: RemoteGcClearanceResponseInput<'_>,
) -> crate::failures::Result<molten_retention_core::peer::answer::RemoteGcClearanceResponse> {
    let root = open(input.root)?;
    store_remote_gc_clearance_response_with_root(RemoteGcClearanceResponseInput {
        root: &root,
        request_value: input.request_value,
        evidence_refs: input.evidence_refs,
        retained_refs: input.retained_refs,
        is_current: input.is_current,
        revoked_refs: input.revoked_refs,
        diagnostics: input.diagnostics,
    })
}

pub fn store_remote_gc_clearance_response_with_root(
    input: RemoteGcClearanceResponseInput<'_, super::super::CapabilityRetentionRoot>,
) -> crate::failures::Result<molten_retention_core::peer::answer::RemoteGcClearanceResponse> {
    super::super::stockroom::ensure_store(input.root)?;
    let terms = molten_retention_core::peer::answer::ResponseTerms {
        evidence_refs: input.evidence_refs,
        retained_refs: input.retained_refs,
        is_current: input.is_current,
        revoked_refs: input.revoked_refs,
        diagnostics: input.diagnostics,
    };
    let response = molten_retention_core::peer::answer::respond_to_request(&input.request_value.packed()?, &terms)?;
    let responses = molten_retention_core::port::Directory::RemoteClearanceResponses;
    super::super::stockroom::write_artifact(input.root, responses, &response.response_ref, &response.value)?;
    Ok(response)
}

pub fn import_remote_gc_clearance_response(
    input: RemoteGcClearanceImportInput<'_>,
) -> crate::failures::Result<molten_retention_core::peer::intake::RemoteGcClearanceImport> {
    let root = open(input.root)?;
    import_remote_gc_clearance_response_with_root(RemoteGcClearanceImportInput {
        root: &root,
        request_value: input.request_value,
        response_value: input.response_value,
        expected_peer_ref: input.expected_peer_ref,
        expected_remote_ref: input.expected_remote_ref,
    })
}

pub fn import_remote_gc_clearance_response_with_root(
    input: RemoteGcClearanceImportInput<'_, super::super::CapabilityRetentionRoot>,
) -> crate::failures::Result<molten_retention_core::peer::intake::RemoteGcClearanceImport> {
    super::super::stockroom::ensure_store(input.root)?;
    let request_value = input.request_value.packed()?;
    let response_value = input.response_value.packed()?;
    let terms = molten_retention_core::peer::intake::ImportTerms {
        request_value: &request_value,
        response_value: &response_value,
        expected_peer_ref: input.expected_peer_ref,
        expected_remote_ref: input.expected_remote_ref,
    };
    let outcome = molten_retention_core::peer::intake::import_remote_gc_clearance_response(&terms)?;
    if let Some(clearance) = outcome.clearance.as_ref() {
        let clearances = molten_retention_core::port::Directory::RemoteClearances;
        super::super::stockroom::write_artifact(input.root, clearances, &clearance.clearance_ref, &clearance.value)?;
    }
    let imports = molten_retention_core::port::Directory::RemoteClearanceImports;
    super::super::stockroom::write_artifact(input.root, imports, &outcome.import.import_ref, &outcome.import.value)?;
    Ok(outcome.import)
}

pub fn store_remote_gc_clearance_live_workflow(
    root: &std::path::Path,
    value: &dyn super::super::bridge::ArtifactValue,
) -> crate::failures::Result<molten_retention_core::peer::relay::RemoteGcClearanceLiveWorkflow> {
    store_remote_gc_clearance_live_workflow_with_root(&open(root)?, value)
}

pub fn store_remote_gc_clearance_live_workflow_with_root(
    root: &super::super::CapabilityRetentionRoot,
    value: &dyn super::super::bridge::ArtifactValue,
) -> crate::failures::Result<molten_retention_core::peer::relay::RemoteGcClearanceLiveWorkflow> {
    super::super::stockroom::ensure_store(root)?;
    let workflow = molten_retention_core::peer::relay::parse_remote_gc_clearance_live_workflow(&value.packed()?)?;
    let workflows = molten_retention_core::port::Directory::RemoteClearanceLiveWorkflows;
    super::super::stockroom::write_artifact(root, workflows, &workflow.workflow_ref, &workflow.value)?;
    Ok(workflow)
}
