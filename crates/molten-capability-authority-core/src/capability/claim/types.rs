//! Claim records and the inputs and outcomes of claim admission, use, and peer diagnostics.

use molten_preserves_core::model::PackedValue;

use crate::capability::tokens::CapabilityAdmissionReceipt;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SubjectSelector {
    pub selector_kind: String,
    pub selector_value: String,
    pub subject_kind: String,
    pub policy_refs: Vec<String>,
    pub resource_refs: Vec<String>,
    pub caveats: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Statement {
    pub issuer_ref: String,
    pub holder_ref: String,
    pub session_ref: String,
    pub context_ref: String,
    pub subject_selector_ref: String,
    pub exact_subject_refs: Vec<String>,
    pub claim_kind: String,
    pub claim_value_ref: String,
    pub evidence_refs: Vec<String>,
    pub policy_refs: Vec<String>,
    pub resource_refs: Vec<String>,
    pub freshness_ref: String,
    pub revocation_refs: Vec<String>,
    pub caveats: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AdmissionInput<V = PackedValue> {
    pub selector: SubjectSelector,
    pub claim: Statement,
    pub at_tick: u64,
    pub capability_admission: Option<CapabilityAdmissionReceipt<V>>,
    pub ucan_verification_refs: Vec<String>,
    pub basalt_enforcement_refs: Vec<String>,
    pub local_policy_refs: Vec<String>,
    pub local_resource_refs: Vec<String>,
    pub freshness_refs: Vec<String>,
    pub revocation_refs: Vec<String>,
    pub peer_context_refs: Vec<String>,
    pub transport_observation_refs: Vec<String>,
    pub registry_discovery_refs: Vec<String>,
    pub local_fixture_grant_refs: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Admission<V = PackedValue> {
    pub decision: String,
    pub diagnostics: Vec<String>,
    pub claim_ref: String,
    pub selector_ref: String,
    pub value: V,
    pub receipt_ref: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UseInput<V = PackedValue> {
    pub admission: Admission<V>,
    pub required_selector_ref: String,
    pub required_claim_kind: String,
    pub subject_ref: String,
    pub subsystem: String,
    pub policy_refs: Vec<String>,
    pub resource_refs: Vec<String>,
    pub freshness_ref: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UseDecision<V = PackedValue> {
    pub decision: String,
    pub diagnostics: Vec<String>,
    pub value: V,
    pub decision_ref: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PeerDiagnosticInput<V = PackedValue> {
    pub peer_ref: String,
    pub bootstrap_ref: Option<String>,
    pub session_ref: Option<String>,
    pub transport_refs: Vec<String>,
    pub claim_admission: Option<Admission<V>>,
    pub claim_kind: String,
    pub selector_ref: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PeerDiagnostic<V = PackedValue> {
    pub decision: String,
    pub diagnostics: Vec<String>,
    pub value: V,
    pub diagnostic_ref: String,
}

pub struct RequestInput<'a> {
    pub holder_ref: &'a str,
    pub session_ref: &'a str,
    pub context_ref: &'a str,
    pub selector_ref: &'a str,
    pub claim_kind: &'a str,
    pub at_tick: u64,
    pub policy_refs: &'a [String],
    pub resource_refs: &'a [String],
}

crate::carrier::value_carrier!(Admission {
    decision,
    diagnostics,
    claim_ref,
    selector_ref,
    receipt_ref,
});

crate::carrier::value_carrier!(UseDecision {
    decision,
    diagnostics,
    decision_ref,
});

crate::carrier::value_carrier!(PeerDiagnostic {
    decision,
    diagnostics,
    diagnostic_ref,
});
