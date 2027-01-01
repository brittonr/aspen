//! Wire-to-core admission for nominal authority and artifact references.
//!
//! r[impl molten.authority.nominal_references.wire_boundary]
//! r[impl molten.authority.nominal_references.authority_core]
//! r[impl molten.authority.nominal_references.execution_core]
//! r[impl molten.authority.nominal_references.artifact_core]
//! r[impl molten.authority.nominal_references.evidence_core]
//! r[impl molten.authority.nominal_references.compatibility]

pub use molten_core::nominal::*;

#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

// r[impl molten.authority.nominal_references.octet.validation]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AuthorityWireDto {
    pub holder: String,
    pub session: String,
    pub context: String,
    pub delegation: String,
    pub revocation: String,
    pub key: String,
    pub policy: String,
    pub resource: String,
    pub evidence: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExecutionWireDto {
    pub node: String,
    pub actor: String,
    pub service: String,
    pub session: String,
    pub operation: String,
    pub resource: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ArtifactWireDto {
    pub artifact: String,
    pub evidence: String,
    pub operation: String,
    pub receipt: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HistoricalWireDto {
    pub artifact: String,
    pub evidence: String,
    pub receipt: String,
    pub current_authority: bool,
}

macro_rules! admit_role {
    ($role:ident, $value:expr) => {{
        admit_reference(ReferenceRole::$role, $value).map(|admitted| match admitted {
            AdmittedReference::$role(value) => value,
            _ => unreachable!("admit_reference returned mismatched role variant"),
        })
    }};
}

// r[impl molten.authority.nominal_references.wire_boundary.valid]
// r[impl molten.authority.nominal_references.wire_boundary.invalid]
pub fn admit_authority_wire(wire: &AuthorityWireDto) -> Result<AuthorityReferenceSet, ReferenceError> {
    Ok(AuthorityReferenceSet {
        holder: admit_role!(Principal, &wire.holder)?,
        session: admit_role!(Session, &wire.session)?,
        context: admit_role!(AuthorityContext, &wire.context)?,
        delegation: admit_role!(Delegation, &wire.delegation)?,
        revocation: admit_role!(Revocation, &wire.revocation)?,
        key: admit_role!(Key, &wire.key)?,
        policy: admit_role!(Policy, &wire.policy)?,
        resource: admit_role!(Resource, &wire.resource)?,
        evidence: admit_role!(Evidence, &wire.evidence)?,
    })
}

pub fn admit_execution_wire(wire: &ExecutionWireDto) -> Result<ExecutionReferenceSet, ReferenceError> {
    Ok(ExecutionReferenceSet {
        node: admit_role!(Node, &wire.node)?,
        actor: admit_role!(Actor, &wire.actor)?,
        service: admit_role!(Service, &wire.service)?,
        session: admit_role!(Session, &wire.session)?,
        operation: admit_role!(Operation, &wire.operation)?,
        resource: admit_role!(Resource, &wire.resource)?,
    })
}

pub fn admit_artifact_wire(wire: &ArtifactWireDto) -> Result<ArtifactReferenceSet, ReferenceError> {
    Ok(ArtifactReferenceSet {
        artifact: admit_role!(Artifact, &wire.artifact)?,
        evidence: admit_role!(Evidence, &wire.evidence)?,
        operation: admit_role!(Operation, &wire.operation)?,
        receipt: admit_role!(Receipt, &wire.receipt)?,
    })
}

// r[impl molten.authority.nominal_references.evidence_core.replay]
pub fn admit_historical_wire(wire: &HistoricalWireDto) -> Result<HistoricalReferenceSet, ReferenceError> {
    Ok(HistoricalReferenceSet {
        artifact: admit_role!(Artifact, &wire.artifact)?,
        evidence: admit_role!(Evidence, &wire.evidence)?,
        receipt: admit_role!(Receipt, &wire.receipt)?,
        current_authority: wire.current_authority,
    })
}

pub fn project_authority_wire(core: &AuthorityReferenceSet) -> AuthorityWireDto {
    AuthorityWireDto {
        holder: core.holder.as_str().to_string(),
        session: core.session.as_str().to_string(),
        context: core.context.as_str().to_string(),
        delegation: core.delegation.as_str().to_string(),
        revocation: core.revocation.as_str().to_string(),
        key: core.key.as_str().to_string(),
        policy: core.policy.as_str().to_string(),
        resource: core.resource.as_str().to_string(),
        evidence: core.evidence.as_str().to_string(),
    }
}

pub fn project_execution_wire(core: &ExecutionReferenceSet) -> ExecutionWireDto {
    ExecutionWireDto {
        node: core.node.as_str().to_string(),
        actor: core.actor.as_str().to_string(),
        service: core.service.as_str().to_string(),
        session: core.session.as_str().to_string(),
        operation: core.operation.as_str().to_string(),
        resource: core.resource.as_str().to_string(),
    }
}

pub fn project_artifact_wire(core: &ArtifactReferenceSet) -> ArtifactWireDto {
    ArtifactWireDto {
        artifact: core.artifact.as_str().to_string(),
        evidence: core.evidence.as_str().to_string(),
        operation: core.operation.as_str().to_string(),
        receipt: core.receipt.as_str().to_string(),
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AdmittedContextRefs {
    pub context: AuthorityContextRef,
    pub subject: PrincipalRef,
    pub delegations: Vec<DelegationRef>,
    pub revocations: Vec<RevocationRef>,
    pub keys: Vec<KeyRef>,
    pub policies: Vec<PolicyRef>,
    pub evidence: Vec<EvidenceRef>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AdmittedCurrentnessRequest {
    pub principal: PrincipalRef,
    pub operation: OperationRef,
    pub current_keys: Vec<KeyRef>,
}

pub fn admit_context_refs<V>(context: &super::Context<V>) -> crate::denial::Result<AdmittedContextRefs> {
    Ok(AdmittedContextRefs {
        context: admit_role!(AuthorityContext, &context.context_ref).map_err(reference_error)?,
        subject: admit_role!(Principal, &context.subject_ref).map_err(reference_error)?,
        delegations: admit_many(&context.delegation_refs, |value| admit_role!(Delegation, value))?,
        revocations: admit_many(&context.revocation_refs, |value| admit_role!(Revocation, value))?,
        keys: admit_many(&context.key_refs, |value| admit_role!(Key, value))?,
        policies: admit_many(&context.policy_refs, |value| admit_role!(Policy, value))?,
        evidence: admit_many(&context.evidence_refs, |value| admit_role!(Evidence, value))?,
    })
}

pub fn admit_currentness_request(
    requested_principal_ref: &str,
    requested_operation: &str,
    current_key_refs: &[String],
) -> crate::denial::Result<AdmittedCurrentnessRequest> {
    Ok(AdmittedCurrentnessRequest {
        principal: admit_role!(Principal, requested_principal_ref).map_err(reference_error)?,
        operation: admit_role!(Operation, requested_operation).map_err(reference_error)?,
        current_keys: admit_many(current_key_refs, |value| admit_role!(Key, value))?,
    })
}

fn admit_many<D: ReferenceDomain, F>(values: &[String], constructor: F) -> crate::denial::Result<Vec<CanonicalRef<D>>>
where F: Fn(&str) -> Result<CanonicalRef<D>, ReferenceError> {
    values.iter().map(|value| constructor(value).map_err(reference_error)).collect()
}

fn reference_error(error: ReferenceError) -> crate::denial::AuthorityError {
    crate::denial::AuthorityError::NominalReference(error)
}
