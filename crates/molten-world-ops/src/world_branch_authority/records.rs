mod vocabulary;

use vocabulary::*;

const RECEIPT_SCHEMA: &str = "molten.world-branch-authority-receipt.v1";
const RECEIPT_RECORD: &str = "molten-world-branch-authority-receipt-v1";
const RECEIPT_IDENTITY_DOMAIN: &str = "onixresearch.molten.world-branch-authority.receipt.v1";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum LineageGovReceiptKind {
    Plan,
    Activation,
    ActivationOutcome,
}

impl LineageGovReceiptKind {
    const fn as_str(self) -> &'static str {
        match self {
            Self::Plan => "plan",
            Self::Activation => "activation",
            Self::ActivationOutcome => "activation-outcome",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LineageGovReceipt {
    pub schema: &'static str,
    pub kind: LineageGovReceiptKind,
    pub plan_ref: String,
    pub decision_ref: Option<String>,
    pub allowed: bool,
    pub policy_ref: String,
    pub capability_ref: String,
    pub mode: Option<String>,
    pub obligations: Vec<String>,
    pub diagnostic: String,
    pub operation_ref: Option<String>,
    pub promotion_plan_ref: Option<String>,
    pub release_reservation_ref: Option<String>,
    pub activation_outcome: Option<String>,
    pub evidence_refs: Vec<String>,
    pub non_claims: Vec<String>,
}

// r[impl molten.world_branch_authority.evidence]
pub fn plan_receipt(plan: &molten_core::world_branch_authority::LineageGovPlan) -> LineageGovReceipt {
    LineageGovReceipt {
        schema: RECEIPT_SCHEMA,
        kind: LineageGovReceiptKind::Plan,
        plan_ref: plan.plan_ref.clone(),
        decision_ref: None,
        allowed: plan.allowed,
        policy_ref: plan.policy_ref.clone(),
        capability_ref: plan.capability_ref.clone(),
        mode: plan.mode.map(|mode| mode.as_str().to_string()),
        obligations: plan.obligations.iter().map(|obligation| obligation.as_str().to_string()).collect(),
        diagnostic: diagnostic_text(plan.diagnostic).to_string(),
        operation_ref: None,
        promotion_plan_ref: None,
        release_reservation_ref: None,
        activation_outcome: None,
        evidence_refs: Vec::new(),
        non_claims: plan.non_claims.clone(),
    }
}

pub fn activation_receipt(
    plan: &molten_core::world_branch_authority::LineageGovPlan,
    observation: &molten_core::world_branch_authority::LineageRealizationObservation,
    decision: &molten_core::world_branch_authority::LineageActivationDecision,
) -> LineageGovReceipt {
    LineageGovReceipt {
        schema: RECEIPT_SCHEMA,
        kind: LineageGovReceiptKind::Activation,
        plan_ref: plan.plan_ref.clone(),
        decision_ref: Some(decision.decision_ref.clone()),
        allowed: decision.allowed,
        policy_ref: plan.policy_ref.clone(),
        capability_ref: plan.capability_ref.clone(),
        mode: plan.mode.map(|mode| mode.as_str().to_string()),
        obligations: plan.obligations.iter().map(|obligation| obligation.as_str().to_string()).collect(),
        diagnostic: diagnostic_text(decision.diagnostic).to_string(),
        operation_ref: Some(observation.operation_ref.clone()),
        promotion_plan_ref: observation
            .promotion_admission
            .as_ref()
            .map(|admission| admission.promotion_plan_ref.clone()),
        release_reservation_ref: observation.release_reservation_ref.clone(),
        activation_outcome: None,
        evidence_refs: observation.evidence_refs.clone(),
        non_claims: decision.non_claims.clone(),
    }
}

pub fn activation_outcome_receipt(
    plan: &molten_core::world_branch_authority::LineageGovPlan,
    observation: &molten_core::world_branch_authority::LineageRealizationObservation,
    decision: &molten_core::world_branch_authority::LineageActivationDecision,
    outcome: super::ports::ActivationOutcome,
) -> LineageGovReceipt {
    let diagnostic = match outcome {
        super::ports::ActivationOutcome::Activated => decision.diagnostic,
        super::ports::ActivationOutcome::Denied => {
            molten_core::world_branch_authority::LineageGovDiagnostic::ActivationDenied
        }
        super::ports::ActivationOutcome::Unknown => {
            molten_core::world_branch_authority::LineageGovDiagnostic::ActivationOutcomeUnknown
        }
    };
    let receipt = LineageGovReceipt {
        schema: RECEIPT_SCHEMA,
        kind: LineageGovReceiptKind::ActivationOutcome,
        plan_ref: plan.plan_ref.clone(),
        decision_ref: Some(decision.decision_ref.clone()),
        allowed: outcome == super::ports::ActivationOutcome::Activated,
        policy_ref: plan.policy_ref.clone(),
        capability_ref: plan.capability_ref.clone(),
        mode: plan.mode.map(|mode| mode.as_str().to_string()),
        obligations: plan.obligations.iter().map(|obligation| obligation.as_str().to_string()).collect(),
        diagnostic: diagnostic_text(diagnostic).to_string(),
        operation_ref: Some(observation.operation_ref.clone()),
        promotion_plan_ref: observation
            .promotion_admission
            .as_ref()
            .map(|admission| admission.promotion_plan_ref.clone()),
        release_reservation_ref: observation.release_reservation_ref.clone(),
        activation_outcome: Some(outcome.as_str().to_string()),
        evidence_refs: observation.evidence_refs.clone(),
        non_claims: decision.non_claims.clone(),
    };
    debug_assert_eq!(receipt.schema, RECEIPT_SCHEMA);
    debug_assert!(receipt.activation_outcome.is_some());
    receipt
}

pub fn encode_receipt(receipt: &LineageGovReceipt) -> molten_node_host::error::Result<(String, Vec<u8>)> {
    validate_receipt(receipt)?;
    let value = molten_preserves_shell::record(RECEIPT_RECORD, vec![
        string(receipt.schema),
        field("kind", string(receipt.kind.as_str())),
        field("plan-ref", string(&receipt.plan_ref)),
        field("decision-ref", optional_text(receipt.decision_ref.as_deref())),
        field("allowed", boolean(receipt.allowed)),
        field("policy-ref", optional_text(non_empty(&receipt.policy_ref))),
        field("capability-ref", optional_text(non_empty(&receipt.capability_ref))),
        field("mode", optional_text(receipt.mode.as_deref())),
        field("obligations", sequence(receipt.obligations.iter().map(string).collect())),
        field("diagnostic", string(&receipt.diagnostic)),
        field("operation-ref", optional_text(receipt.operation_ref.as_deref())),
        field("promotion-plan-ref", optional_text(receipt.promotion_plan_ref.as_deref())),
        field("release-reservation-ref", optional_text(receipt.release_reservation_ref.as_deref())),
        field("activation-outcome", optional_text(receipt.activation_outcome.as_deref())),
        field("evidence-refs", sequence(receipt.evidence_refs.iter().map(string).collect())),
        field("non-claims", sequence(receipt.non_claims.iter().map(string).collect())),
    ]);
    let bytes = molten_preserves_shell::canonical_bytes(&value)?;
    let mut hasher = blake3::Hasher::new_derive_key(RECEIPT_IDENTITY_DOMAIN);
    let length_bytes = u64::try_from(bytes.len())
        .map_err(|_| molten_node_host::error::Failure::invalid_harness("branch-authority receipt exceeds u64"))?;
    hasher.update(&length_bytes.to_le_bytes());
    hasher.update(&bytes);
    debug_assert!(!bytes.is_empty());
    debug_assert_eq!(receipt.schema, RECEIPT_SCHEMA);
    Ok((format!("blake3:{}", hasher.finalize().to_hex()), bytes))
}

fn validate_receipt(receipt: &LineageGovReceipt) -> molten_node_host::error::Result<()> {
    if receipt.schema != RECEIPT_SCHEMA || !molten_core::world_branch_authority::valid_content_ref(&receipt.plan_ref) {
        return Err(molten_node_host::error::Failure::invalid_harness(
            "world branch authority receipt schema or plan ref is invalid",
        ));
    }
    for reference in [
        receipt.decision_ref.as_deref(),
        non_empty(&receipt.policy_ref),
        non_empty(&receipt.capability_ref),
        receipt.operation_ref.as_deref(),
        receipt.promotion_plan_ref.as_deref(),
        receipt.release_reservation_ref.as_deref(),
    ]
    .into_iter()
    .flatten()
    {
        if !molten_core::world_branch_authority::valid_content_ref(reference) {
            return Err(molten_node_host::error::Failure::invalid_harness(
                "world branch authority receipt contains an invalid reference",
            ));
        }
    }
    if receipt.evidence_refs.len() > molten_core::world_branch_authority::MAXIMUM_REALIZATION_EVIDENCE
        || receipt
            .evidence_refs
            .iter()
            .any(|reference| !molten_core::world_branch_authority::valid_content_ref(reference))
    {
        return Err(molten_node_host::error::Failure::invalid_harness(
            "world branch authority receipt evidence is invalid",
        ));
    }
    let has_valid_obligations = !receipt.obligations.is_empty()
        && receipt.obligations.len() <= molten_core::world_branch_authority::MAXIMUM_REALIZATION_EVIDENCE
        && receipt.obligations.iter().all(|obligation| valid_obligation(obligation));
    let has_valid_vocab = receipt.mode.as_deref().is_none_or(valid_mode)
        && valid_diagnostic(&receipt.diagnostic)
        && receipt.activation_outcome.as_deref().is_none_or(valid_activation_outcome);
    if !has_valid_obligations || !has_valid_vocab {
        return Err(molten_node_host::error::Failure::invalid_harness(
            "world branch authority receipt contains non-closed vocabulary",
        ));
    }
    let expected = molten_core::world_branch_authority::WORLD_BRANCH_AUTHORITY_NON_CLAIMS
        .iter()
        .map(ToString::to_string)
        .collect::<Vec<_>>();
    if receipt.non_claims != expected {
        return Err(molten_node_host::error::Failure::invalid_harness(
            "world branch authority receipt non-claims are incomplete",
        ));
    }
    debug_assert_eq!(receipt.schema, RECEIPT_SCHEMA);
    debug_assert_eq!(receipt.non_claims, expected);
    Ok(())
}

fn non_empty(value: &str) -> Option<&str> {
    (!value.is_empty()).then_some(value)
}

fn field(label: &'static str, value: preserves::IOValue) -> preserves::IOValue {
    molten_preserves_shell::record(label, vec![value])
}

fn optional_text(value: Option<&str>) -> preserves::IOValue {
    molten_preserves_shell::optional_string_value(value)
}

fn boolean(value: bool) -> preserves::IOValue {
    molten_preserves_shell::record(if value { "true" } else { "false" }, Vec::new())
}

fn string(value: impl AsRef<str>) -> preserves::IOValue {
    molten_preserves_shell::string(value.as_ref())
}

fn sequence(values: Vec<preserves::IOValue>) -> preserves::IOValue {
    molten_preserves_shell::sequence(values)
}
