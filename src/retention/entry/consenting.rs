//! Evidence admissions and destructive-evidence admission against the capability store.
// r[impl molten.resources.no_std_retention_and_resources_kernels]

pub struct DestructiveAdmissionInput<'a, Root: ?Sized = std::path::Path> {
    pub root: &'a Root,
    pub evidence: &'a molten_retention_core::screen::dossier::DestructiveEvidence,
    pub object_ref: &'a str,
    pub object_kind: &'a str,
    pub retention_class: &'a str,
    pub action: &'a str,
}

pub fn store_evidence_admission(
    root: &std::path::Path,
    input: &molten_retention_core::screen::consent::EvidenceAdmissionInput<'_>,
) -> crate::failures::Result<molten_retention_core::screen::consent::EvidenceAdmission> {
    store_evidence_admission_with_root(&super::super::stockroom::open_capability_retention_root(root)?, input)
}

pub fn store_evidence_admission_with_root(
    root: &super::super::CapabilityRetentionRoot,
    input: &molten_retention_core::screen::consent::EvidenceAdmissionInput<'_>,
) -> crate::failures::Result<molten_retention_core::screen::consent::EvidenceAdmission> {
    super::super::stockroom::ensure_store(root)?;
    let value = molten_retention_core::screen::consent::evidence_admission_value(input)?;
    let admission = molten_retention_core::screen::consent::parse_evidence_admission(&value)?;
    let admissions = molten_retention_core::port::Directory::Admissions;
    super::super::stockroom::write_artifact(root, admissions, &admission.admission_ref, &admission.value)?;
    Ok(admission)
}

pub fn admit_destructive_evidence(
    input: DestructiveAdmissionInput<'_>,
) -> crate::failures::Result<molten_retention_core::screen::gatekeeper::DestructiveAdmission> {
    let root = super::super::stockroom::open_capability_retention_root(input.root)?;
    admit_destructive_evidence_with_root(DestructiveAdmissionInput {
        root: &root,
        evidence: input.evidence,
        object_ref: input.object_ref,
        object_kind: input.object_kind,
        retention_class: input.retention_class,
        action: input.action,
    })
}

pub fn admit_destructive_evidence_with_root(
    input: DestructiveAdmissionInput<'_, super::super::CapabilityRetentionRoot>,
) -> crate::failures::Result<molten_retention_core::screen::gatekeeper::DestructiveAdmission> {
    super::super::stockroom::ensure_store(input.root)?;
    let request = molten_retention_core::screen::gatekeeper::DestructiveAdmissionInput {
        evidence: input.evidence,
        object_ref: input.object_ref,
        object_kind: input.object_kind,
        retention_class: input.retention_class,
        action: input.action,
    };
    let store = super::super::stockroom::Shelf(input.root);
    Ok(molten_retention_core::screen::gatekeeper::admit_destructive_evidence(&store, &request)?)
}
