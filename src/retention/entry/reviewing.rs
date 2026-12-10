//! Read-only candidate explanations over the capability store.
// r[impl molten.resources.no_std_retention_and_resources_kernels]

#[derive(Debug, Clone, Copy)]
pub struct CandidateExplainInput<'a, Root: ?Sized = std::path::Path> {
    pub root: &'a Root,
    pub object_ref: &'a str,
    pub object_kind: Option<&'a str>,
    pub retention_class: Option<&'a str>,
    pub action: Option<&'a str>,
    pub subsystem: Option<&'a str>,
}

pub fn explain_candidate(
    input: CandidateExplainInput<'_>,
) -> crate::failures::Result<molten_retention_core::review::survey::CandidateExplain> {
    let root = super::super::stockroom::open_capability_retention_root(input.root)?;
    explain_candidate_with_root(CandidateExplainInput {
        root: &root,
        object_ref: input.object_ref,
        object_kind: input.object_kind,
        retention_class: input.retention_class,
        action: input.action,
        subsystem: input.subsystem,
    })
}

pub fn explain_candidate_with_root(
    input: CandidateExplainInput<'_, super::super::CapabilityRetentionRoot>,
) -> crate::failures::Result<molten_retention_core::review::survey::CandidateExplain> {
    let request = molten_retention_core::review::survey::CandidateExplainInput {
        object_ref: input.object_ref,
        object_kind: input.object_kind,
        retention_class: input.retention_class,
        action: input.action,
        subsystem: input.subsystem,
    };
    let store = super::super::stockroom::Shelf(input.root);
    Ok(molten_retention_core::review::survey::explain_candidate(&store, &request)?)
}
