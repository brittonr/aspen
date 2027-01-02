//! Artifact parsers over either value representation.
// r[impl molten.resources.no_std_retention_and_resources_kernels]

mod hold_parsers {
    pub fn parse_class_profile(
        value: &dyn super::super::bridge::ArtifactValue,
    ) -> crate::failures::Result<molten_retention_core::holds::standing::ClassProfile> {
        Ok(molten_retention_core::holds::standing::parse_class_profile(&value.packed()?)?)
    }

    pub fn parse_pin(
        value: &dyn super::super::bridge::ArtifactValue,
    ) -> crate::failures::Result<molten_retention_core::holds::anchor::Pin> {
        Ok(molten_retention_core::holds::anchor::parse_pin(&value.packed()?)?)
    }

    pub fn parse_reference_index(
        value: &dyn super::super::bridge::ArtifactValue,
    ) -> crate::failures::Result<molten_retention_core::holds::reach::ReferenceIndex> {
        Ok(molten_retention_core::holds::reach::parse_reference_index(&value.packed()?)?)
    }

    pub fn parse_receipt(
        value: &dyn super::super::bridge::ArtifactValue,
    ) -> crate::failures::Result<molten_retention_core::holds::verdict::Receipt> {
        Ok(molten_retention_core::holds::verdict::parse_receipt(&value.packed()?)?)
    }

    pub fn parse_tombstone(
        value: &dyn super::super::bridge::ArtifactValue,
    ) -> crate::failures::Result<molten_retention_core::holds::verdict::Tombstone> {
        Ok(molten_retention_core::holds::verdict::parse_tombstone(&value.packed()?)?)
    }

    pub fn parse_evidence_admission(
        value: &dyn super::super::bridge::ArtifactValue,
    ) -> crate::failures::Result<molten_retention_core::screen::consent::EvidenceAdmission> {
        Ok(molten_retention_core::screen::consent::parse_evidence_admission(&value.packed()?)?)
    }

    pub fn parse_remote_gc_clearance(
        value: &dyn super::super::bridge::ArtifactValue,
    ) -> crate::failures::Result<molten_retention_core::peer::slip::RemoteGcClearance> {
        Ok(molten_retention_core::peer::slip::parse_remote_gc_clearance(&value.packed()?)?)
    }

    pub fn parse_remote_gc_clearance_request(
        value: &dyn super::super::bridge::ArtifactValue,
    ) -> crate::failures::Result<molten_retention_core::peer::ask::RemoteGcClearanceRequest> {
        Ok(molten_retention_core::peer::ask::parse_remote_gc_clearance_request(&value.packed()?)?)
    }

    pub fn parse_remote_gc_clearance_response(
        value: &dyn super::super::bridge::ArtifactValue,
    ) -> crate::failures::Result<molten_retention_core::peer::answer::RemoteGcClearanceResponse> {
        Ok(molten_retention_core::peer::answer::parse_remote_gc_clearance_response(&value.packed()?)?)
    }

    pub fn parse_remote_gc_clearance_import(
        value: &dyn super::super::bridge::ArtifactValue,
    ) -> crate::failures::Result<molten_retention_core::peer::intake::RemoteGcClearanceImport> {
        Ok(molten_retention_core::peer::intake::parse_remote_gc_clearance_import(&value.packed()?)?)
    }
}

mod sweep_parsers {
    pub fn parse_remote_gc_clearance_live_workflow(
        value: &dyn super::super::bridge::ArtifactValue,
    ) -> crate::failures::Result<molten_retention_core::peer::relay::RemoteGcClearanceLiveWorkflow> {
        Ok(molten_retention_core::peer::relay::parse_remote_gc_clearance_live_workflow(&value.packed()?)?)
    }

    pub fn parse_gc_plan(
        value: &dyn super::super::bridge::ArtifactValue,
    ) -> crate::failures::Result<molten_retention_core::sweep::draft::GcPlan> {
        Ok(molten_retention_core::sweep::draft::parse_gc_plan(&value.packed()?)?)
    }

    pub fn parse_gc_apply(
        value: &dyn super::super::bridge::ArtifactValue,
    ) -> crate::failures::Result<molten_retention_core::sweep::commit::GcApply> {
        Ok(molten_retention_core::sweep::commit::parse_gc_apply(&value.packed()?)?)
    }

    pub fn parse_gc_execution_gate(
        value: &dyn super::super::bridge::ArtifactValue,
    ) -> crate::failures::Result<molten_retention_core::sweep::launch::GcExecutionGate> {
        Ok(molten_retention_core::sweep::launch::parse_gc_execution_gate(&value.packed()?)?)
    }

    pub fn parse_gc_audit(
        value: &dyn super::super::bridge::ArtifactValue,
    ) -> crate::failures::Result<molten_retention_core::sweep::trail::GcAudit> {
        Ok(molten_retention_core::sweep::trail::parse_gc_audit(&value.packed()?)?)
    }

    pub fn parse_candidate_explain(
        value: &dyn super::super::bridge::ArtifactValue,
    ) -> crate::failures::Result<molten_retention_core::review::survey::CandidateExplain> {
        Ok(molten_retention_core::review::survey::parse_candidate_explain(&value.packed()?)?)
    }

    pub fn parse_candidate_bundle(
        value: &dyn super::super::bridge::ArtifactValue,
    ) -> crate::failures::Result<molten_retention_core::review::manifest::CandidateBundle> {
        Ok(molten_retention_core::review::manifest::parse_candidate_bundle(&value.packed()?)?)
    }

    pub fn parse_candidate_bundle_profile(
        value: &dyn super::super::bridge::ArtifactValue,
    ) -> crate::failures::Result<molten_retention_core::review::disclosure::CandidateBundleProfile> {
        Ok(molten_retention_core::review::disclosure::parse_candidate_bundle_profile(&value.packed()?)?)
    }

    pub fn parse_candidate_bundle_verify(
        value: &dyn super::super::bridge::ArtifactValue,
    ) -> crate::failures::Result<molten_retention_core::review::attest::CandidateBundleVerify> {
        Ok(molten_retention_core::review::attest::parse_candidate_bundle_verify(&value.packed()?)?)
    }

    /// The one-line operator summary of a retention artifact.
    pub fn summary(value: &dyn super::super::bridge::ArtifactValue) -> crate::failures::Result<String> {
        Ok(molten_retention_core::digest::summary(&value.packed()?)?)
    }
}

pub use self::hold_parsers::*;
pub use self::sweep_parsers::*;
