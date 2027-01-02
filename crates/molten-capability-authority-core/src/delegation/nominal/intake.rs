use molten_core::nominal::*;

#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

macro_rules! admit_role {
    ($role:ident, $value:expr) => {{
        admit_reference(ReferenceRole::$role, $value).map(|admitted| match admitted {
            AdmittedReference::$role(value) => value,
            _ => unreachable!("admit_reference returned mismatched role variant"),
        })
    }};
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

pub fn admit_context_refs<V>(context: &super::super::Context<V>) -> crate::denial::Result<AdmittedContextRefs> {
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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CurrentnessRequestRefs<'a> {
    pub requested_principal_ref: &'a str,
    pub requested_operation: &'a str,
    pub current_key_refs: &'a [String],
}

pub fn admit_currentness_request(
    request: CurrentnessRequestRefs<'_>,
) -> crate::denial::Result<AdmittedCurrentnessRequest> {
    Ok(AdmittedCurrentnessRequest {
        principal: admit_role!(Principal, request.requested_principal_ref).map_err(reference_error)?,
        operation: admit_role!(Operation, request.requested_operation).map_err(reference_error)?,
        current_keys: admit_many(request.current_key_refs, |value| admit_role!(Key, value))?,
    })
}

fn admit_many<D: ReferenceDomain, F>(values: &[String], constructor: F) -> crate::denial::Result<Vec<CanonicalRef<D>>>
where F: Fn(&str) -> Result<CanonicalRef<D>, ReferenceError> {
    values.iter().map(|value| constructor(value).map_err(reference_error)).collect()
}

fn reference_error(error: ReferenceError) -> crate::denial::KernelError {
    crate::denial::KernelError::NominalReference(error)
}
