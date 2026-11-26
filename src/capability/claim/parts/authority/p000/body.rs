type IoValue = preserves::IOValue;
type Result<T> = crate::error::Result<T>;
type MoltenError = crate::error::Failure;

use molten_capability_authority_core::capability::claim::AUTHORITY_CLAIM_SCHEMA;
use molten_capability_authority_core::capability::claim::CLAIM_ADMISSION_SCHEMA;
use molten_capability_authority_core::capability::claim::CLAIM_ATTEST_ABILITY;
use molten_capability_authority_core::capability::claim::CLAIM_SELECTOR_SCHEMA;
use molten_capability_authority_core::capability::claim::CLAIM_TOKEN_KIND;
use molten_capability_authority_core::capability::claim::CLAIM_USE_SCHEMA;
use molten_capability_authority_core::capability::claim::DECISION_DENY;
use molten_capability_authority_core::capability::claim::DECISION_PASS;
use molten_capability_authority_core::capability::claim::EVIDENCE_ONLY_CAVEAT;
use molten_capability_authority_core::capability::claim::MAX_CAVEATS;
use molten_capability_authority_core::capability::claim::MAX_DIAGNOSTICS;
use molten_capability_authority_core::capability::claim::MAX_REFS;
use molten_capability_authority_core::capability::claim::SELECTOR_ARTIFACT_CLASS;
use molten_capability_authority_core::capability::claim::SELECTOR_CLUSTER_ID;
use molten_capability_authority_core::capability::claim::SELECTOR_EXACT_REF;
use molten_capability_authority_core::capability::claim::SELECTOR_NAMESPACE;
use molten_capability_authority_core::capability::claim::SELECTOR_POLICY_DEFINED;
use molten_capability_authority_core::capability::claim::SELECTOR_REF_PREFIX;
use molten_capability_authority_core::capability::claim::SELECTOR_RELEASE_CHANNEL;
use molten_capability_authority_core::capability::claim::SELECTOR_SCHEMA_ID;
use molten_capability_authority_core::capability::claim::is_broad_selector;
use molten_capability_authority_core::capability::claim::selector_checks;
use molten_capability_authority_core::capability::claim::status;
pub use molten_capability_authority_core::capability::claim::RequestInput;
pub use molten_capability_authority_core::capability::claim::Statement;
pub use molten_capability_authority_core::capability::claim::SubjectSelector;

pub type AdmissionInput = molten_capability_authority_core::capability::claim::AdmissionInput<IoValue>;
pub type Admission = molten_capability_authority_core::capability::claim::Admission<IoValue>;
pub type UseInput = molten_capability_authority_core::capability::claim::UseInput<IoValue>;
pub type UseDecision = molten_capability_authority_core::capability::claim::UseDecision<IoValue>;
pub type PeerDiagnosticInput = molten_capability_authority_core::capability::claim::PeerDiagnosticInput<IoValue>;
pub type PeerDiagnostic = molten_capability_authority_core::capability::claim::PeerDiagnostic<IoValue>;

// r[impl molten.claim_authority.subject_selectors]
pub fn subject_selector_value(selector: &SubjectSelector) -> Result<IoValue> {
    validate_selector(selector)?;
    Ok(record("claim-subject-selector-v1", vec![
        string(CLAIM_SELECTOR_SCHEMA),
        field_string("selector-kind", &selector.selector_kind),
        field_string("selector-value", &selector.selector_value),
        field_string("subject-kind", &selector.subject_kind),
        field_sequence("policy", ref_values(&selector.policy_refs)?),
        field_sequence("resource", ref_values(&selector.resource_refs)?),
        field_sequence("caveats", string_values(&selector.caveats)?),
        checks_value(&selector_checks(selector)),
    ]))
}

// r[impl molten.claim_authority.claim_records]
pub fn value(claim: &Statement) -> Result<IoValue> {
    validate(claim)?;
    Ok(record("authority-claim-v1", vec![
        string(AUTHORITY_CLAIM_SCHEMA),
        field_string("issuer", &claim.issuer_ref),
        field_string("holder", &claim.holder_ref),
        field_string("session", &claim.session_ref),
        field_string("context", &claim.context_ref),
        field_string("subject-selector", &claim.subject_selector_ref),
        field_sequence("subjects", ref_values(&claim.exact_subject_refs)?),
        field_string("claim-kind", &claim.claim_kind),
        field_string("claim-value", &claim.claim_value_ref),
        field_sequence("evidence", ref_values(&claim.evidence_refs)?),
        field_sequence("policy", ref_values(&claim.policy_refs)?),
        field_sequence("resource", ref_values(&claim.resource_refs)?),
        field_string("freshness", &claim.freshness_ref),
        field_sequence("revocations", ref_values(&claim.revocation_refs)?),
        field_sequence("caveats", string_values(&claim.caveats)?),
        checks_value(&[("evidence-only-until-admitted", "pass"), ("canonical-claim", "pass")]),
    ]))
}



// r[impl molten.claim_authority.capability_profile]
pub fn capability_request(input: RequestInput<'_>) -> Result<crate::capability_tokens::CapabilityRequest> {
    let RequestInput {
        holder_ref,
        session_ref,
        context_ref,
        selector_ref,
        claim_kind,
        at_tick,
        policy_refs,
        resource_refs,
    } = input;
    validate_ref(holder_ref, "claim holder ref")?;
    validate_ref(session_ref, "claim session ref")?;
    validate_ref(context_ref, "claim context ref")?;
    validate_ref(selector_ref, "claim selector ref")?;
    validate_text("claim kind", claim_kind)?;
    validate_refs(policy_refs, "claim policy ref")?;
    validate_refs(resource_refs, "claim resource ref")?;
    Ok(crate::capability_tokens::CapabilityRequest {
        holder_ref: holder_ref.to_string(),
        session_ref: session_ref.to_string(),
        context_ref: context_ref.to_string(),
        resource_ref: selector_ref.to_string(),
        ability: CLAIM_ATTEST_ABILITY.to_string(),
        scope: claim_kind.to_string(),
        at_tick,
        required_policy_refs: policy_refs.to_vec(),
        required_resource_refs: resource_refs.to_vec(),
        required_token_kind: Some(CLAIM_TOKEN_KIND.to_string()),
        caveat_context: Vec::new(),
    })
}

// r[impl molten.claim_authority.claim_records]
// r[impl molten.claim_authority.no_parallel_trust]
// r[impl molten.claim_authority.peer_session_context]
pub fn admit(input: &AdmissionInput) -> Result<Admission> {
    let selector_value = subject_selector_value(&input.selector)?;
    let selector_ref = canonical_hash(&selector_value)?;
    if input.claim.subject_selector_ref != selector_ref {
        return denied_admission(input, selector_ref, vec!["claim-selector-ref-mismatch".to_string()]);
    }
    let claim_value = value(&input.claim)?;
    let claim_ref = canonical_hash(&claim_value)?;
    let mut diagnostics = admission_diagnostics(input, &selector_ref)?;
    diagnostics.sort();
    diagnostics.dedup();
    ensure_diagnostic_bound(diagnostics.len())?;
    let decision = if diagnostics.is_empty() {
        DECISION_PASS
    } else {
        DECISION_DENY
    };
    let admission_value = admission_value(input, decision, &diagnostics, &selector_ref, &claim_ref)?;
    let receipt_ref = canonical_hash(&admission_value)?;
    Ok(Admission {
        decision: decision.to_string(),
        diagnostics,
        claim_ref,
        selector_ref,
        value: admission_value,
        receipt_ref,
    })
}
