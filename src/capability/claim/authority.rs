type IoValue = preserves::IOValue;
type Result<T, E = crate::error::Failure> = core::result::Result<T, E>;

pub use molten_capability_authority_core::credential::claim::RequestInput;
pub use molten_capability_authority_core::credential::claim::Statement;
pub use molten_capability_authority_core::credential::claim::SubjectSelector;

pub type AdmissionInput = molten_capability_authority_core::credential::claim::AdmissionInput<IoValue>;
pub type Admission = molten_capability_authority_core::credential::claim::Admission<IoValue>;
pub type UseInput = molten_capability_authority_core::credential::claim::UseInput<IoValue>;
pub type UseDecision = molten_capability_authority_core::credential::claim::UseDecision<IoValue>;
pub type PeerDiagnosticInput = molten_capability_authority_core::credential::claim::PeerDiagnosticInput<IoValue>;
pub type PeerDiagnostic = molten_capability_authority_core::credential::claim::PeerDiagnostic<IoValue>;

fn kernel<T>(result: molten_capability_authority_core::denial::Result<T>) -> Result<T> {
    result.map_err(crate::delegation::authority_kernel_failure)
}

fn shell_value(value: &molten_preserves_core::model::PackedValue) -> Result<IoValue> {
    crate::preserves_rail::iovalue_from_packed(value)
}

// r[impl molten.claim_authority.capability_profile]
pub fn capability_request(input: RequestInput<'_>) -> Result<crate::capability_tokens::CapabilityRequest> {
    kernel(molten_capability_authority_core::credential::claim::capability_request(input))
}

// r[impl molten.claim_authority.subject_selectors]
pub fn subject_selector_value(selector: &SubjectSelector) -> Result<IoValue> {
    shell_value(&kernel(molten_capability_authority_core::credential::claim::subject_selector_value(selector))?)
}

// r[impl molten.claim_authority.claim_records]
pub fn value(claim: &Statement) -> Result<IoValue> {
    shell_value(&kernel(molten_capability_authority_core::credential::claim::value(claim))?)
}

// r[impl molten.claim_authority.claim_records]
// r[impl molten.claim_authority.no_parallel_trust]
// r[impl molten.claim_authority.peer_session_context]
pub fn admit(input: &AdmissionInput) -> Result<Admission> {
    let admission = kernel(molten_capability_authority_core::credential::claim::admit(input))?;
    admission.try_map_value(|value| shell_value(&value))
}

/// Downstream use binds the admitted claim kind structurally: the required kind must equal the
/// `<scope ...>` field of the admission record.
// r[impl molten.claim_authority.downstream_consumption]
pub fn decide_use(input: &UseInput) -> Result<UseDecision> {
    let admission =
        input.admission.clone().try_map_value(|value| crate::preserves_rail::packed_from_iovalue(&value))?;
    let input = molten_capability_authority_core::credential::claim::UseInput {
        admission,
        required_selector_ref: input.required_selector_ref.clone(),
        required_claim_kind: input.required_claim_kind.clone(),
        subject_ref: input.subject_ref.clone(),
        subsystem: input.subsystem.clone(),
        policy_refs: input.policy_refs.clone(),
        resource_refs: input.resource_refs.clone(),
        freshness_ref: input.freshness_ref.clone(),
    };
    let decision = kernel(molten_capability_authority_core::credential::claim::decide_use(&input))?;
    decision.try_map_value(|value| shell_value(&value))
}

// r[impl molten.claim_authority.peer_diagnostics]
// r[impl molten.claim_authority.peer_session_context]
pub fn peer_diagnostic(input: &PeerDiagnosticInput) -> Result<PeerDiagnostic> {
    let diagnostic = kernel(molten_capability_authority_core::credential::claim::peer_diagnostic(input))?;
    diagnostic.try_map_value(|value| shell_value(&value))
}

// r[impl molten.claim_authority.registry_readback]
pub fn readback_summary(value: &IoValue) -> Result<Option<String>> {
    let packed = crate::preserves_rail::packed_from_iovalue(value)?;
    Ok(molten_capability_authority_core::credential::claim::readback_summary(&packed).map(str::to_string))
}

#[cfg(test)]
#[path = "authority/binding/tests.rs"]
mod binding;
#[cfg(test)]
#[path = "authority/tests.rs"]
mod tests;
