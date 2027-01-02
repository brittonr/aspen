//! Canonical resource grants and their deterministic consumption.

use super::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

const GRANT_LABEL: &str = "resource-grant-v1";
const CONSUMPTION_LABEL: &str = "resource-consumption-v1";
const GRANT_ARITY: u64 = 13;
const CONSUMPTION_ARITY: u64 = 6;

pub fn resource_grant_value(input: &ResourceGrantInput) -> Result<PackedValue> {
    require_ref(&input.subject_ref, FieldLabel("resource grant subject ref"))?;
    validate_non_empty(&input.scope, FieldLabel("resource grant scope"))?;
    validate_resource_kind(&input.kind)?;
    require_refs(&input.revocation_refs, "resource grant revocation ref")?;
    require_refs(&input.policy_refs, "resource grant policy ref")?;
    require_refs(&input.evidence_refs, "resource grant evidence ref")?;
    if let Some(parent_ref) = input.parent_ref.as_deref() {
        require_ref(parent_ref, FieldLabel("resource grant parent ref"))?;
    }
    debug_assert!(!input.subject_ref.is_empty());
    debug_assert!(!input.scope.is_empty());
    Ok(record(GRANT_LABEL, vec![
        string(molten_preserves_core::schema::RESOURCE_GRANT_SCHEMA),
        record("subject", vec![string(&input.subject_ref)]),
        record("scope", vec![string(&input.scope)]),
        record("kind", vec![string(&input.kind)]),
        record("amount", vec![u64_value(input.amount)]),
        record("rate", vec![optional_u64_value(input.rate)]),
        record("window", vec![optional_u64_value(input.window)]),
        record("validity", vec![
            optional_u64_value(input.not_before),
            optional_u64_value(input.expires_at),
        ]),
        record("parent", vec![optional_ref_value(input.parent_ref.as_deref())]),
        record("revocations", vec![refs_sequence(&input.revocation_refs)]),
        record("policy", vec![refs_sequence(&input.policy_refs)]),
        record("evidence", vec![refs_sequence(&input.evidence_refs)]),
        checks_value(&[
            ("resource-grant-not-data-authority", "pass"),
            ("bounded-resource", "pass"),
            ("policy-bound-grant", "pass"),
        ]),
    ]))
}

pub fn parse_resource_grant(value: &PackedValue) -> Result<ResourceGrant> {
    let fields = record_fields(value, GRANT_LABEL, GRANT_ARITY)?;
    require_schema(
        &fields[0],
        molten_preserves_core::schema::RESOURCE_GRANT_SCHEMA,
        FieldLabel("resource grant schema"),
    )?;
    let Some([not_before, expires_at]) = fields[7].symbol_record_fields("validity", 2) else {
        return Err(ResourceError::Decode(DecodeError::MissingValidity));
    };
    let checks = parse_checks(&fields[12])?;
    require_check(&checks, "resource-grant-not-data-authority")?;
    debug_assert_eq!(fields.len(), usize::try_from(GRANT_ARITY).unwrap_or(13));
    debug_assert!(!checks.is_empty());
    Ok(ResourceGrant {
        grant_ref: canonical_hash(value),
        subject_ref: record_string(&fields[1], "subject")?,
        scope: record_string(&fields[2], "scope")?,
        kind: record_string(&fields[3], "kind")?,
        amount: record_u64(&fields[4], "amount")?,
        rate: parse_optional_u64_record(&fields[5], "rate")?,
        window: parse_optional_u64_record(&fields[6], "window")?,
        not_before: parse_optional_u64_value(not_before)?,
        expires_at: parse_optional_u64_value(expires_at)?,
        parent_ref: parse_optional_ref_record(&fields[8], "parent")?,
        revocation_refs: parse_ref_sequence(&fields[9], "revocations")?,
        policy_refs: parse_ref_sequence(&fields[10], "policy")?,
        evidence_refs: parse_ref_sequence(&fields[11], "evidence")?,
        value: value.clone(),
    })
}

/// Consume `amount` of a grant: pass, throttle past the granted amount, or deny when revoked,
/// expired, or not yet valid. Every outcome is receipted; a refused amount consumes nothing.
pub fn consume_resource(input: &ConsumeInput<'_>) -> Result<ResourceDecision> {
    let grant = parse_resource_grant(input.grant_value)?;
    let already = input
        .prior_consumptions
        .iter()
        .filter(|consumption| consumption.grant_ref == grant.grant_ref && consumption.kind == grant.kind)
        .map(|consumption| consumption.amount)
        .sum::<u64>();
    let is_over_budget = already.saturating_add(input.amount) > grant.amount;
    let blocker = consumption_blocker(&grant, input, is_over_budget);
    // Over-budget work is throttled even when an earlier blocker also applies; every other
    // refusal is a denial.
    let decision = match blocker {
        None => "pass",
        Some(_) if is_over_budget => "throttle",
        Some(_) => "deny",
    };
    let consumed = if blocker.is_none() { input.amount } else { 0 };
    let remaining = grant.amount.saturating_sub(already.saturating_add(consumed));
    let consumption_ref = canonical_hash(&resource_consumption_value(&grant, ConsumptionValueInput {
        amount: consumed,
        sequence_number: input.sequence,
    }));
    let receipt_value = resource_receipt_value(&ReceiptValueInput {
        operation: "consume",
        decision,
        grant_ref: &grant.grant_ref,
        kind: &grant.kind,
        requested: input.amount,
        consumed,
        remaining,
        diagnostics: &[blocker.map_or("admitted", ConsumptionBlocker::diagnostic)],
        consumption_ref: Some(&consumption_ref),
    });
    debug_assert!(consumed <= input.amount);
    debug_assert_eq!(decision == "pass", blocker.is_none());
    Ok(ResourceDecision {
        decision: decision.to_string(),
        consumed,
        remaining,
        receipt_value,
    })
}

/// Why a consumption is refused, in the order the receipt diagnostic reports them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[octet::sealed_enum]
enum ConsumptionBlocker {
    Revoked,
    Expired,
    NotYetValid,
    OverBudget,
}

impl ConsumptionBlocker {
    fn diagnostic(self) -> &'static str {
        match self {
            Self::Revoked => "revoked",
            Self::Expired => "expired",
            Self::NotYetValid => "not-yet-valid",
            Self::OverBudget => "over-budget",
        }
    }
}

/// The first blocker, which the receipt diagnostic names.
fn consumption_blocker(
    grant: &ResourceGrant,
    input: &ConsumeInput<'_>,
    is_over_budget: bool,
) -> Option<ConsumptionBlocker> {
    let is_expired = grant.expires_at.is_some_and(|expires_at| input.logical_time >= expires_at);
    let is_before_window = grant.not_before.is_some_and(|not_before| input.logical_time < not_before);
    [
        (input.is_revoked, ConsumptionBlocker::Revoked),
        (is_expired, ConsumptionBlocker::Expired),
        (is_before_window, ConsumptionBlocker::NotYetValid),
        (is_over_budget, ConsumptionBlocker::OverBudget),
    ]
    .into_iter()
    .find_map(|(applies, blocker)| applies.then_some(blocker))
}

/// Consumption amount and sequence coordinates for [`resource_consumption_value`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ConsumptionValueInput {
    pub amount: u64,
    pub sequence_number: u64,
}

pub fn resource_consumption_value(grant: &ResourceGrant, input: ConsumptionValueInput) -> PackedValue {
    record(CONSUMPTION_LABEL, vec![
        string(molten_preserves_core::schema::RESOURCE_CONSUMPTION_SCHEMA),
        record("grant", vec![string(&grant.grant_ref)]),
        record("kind", vec![string(&grant.kind)]),
        record("amount", vec![u64_value(input.amount)]),
        record("sequence", vec![u64_value(input.sequence_number)]),
        checks_value(&[("deterministic-consumption", "pass"), ("no-silent-drop", "pass")]),
    ])
}

pub fn parse_consumption(value: &PackedValue) -> Result<ResourceConsumption> {
    let fields = record_fields(value, CONSUMPTION_LABEL, CONSUMPTION_ARITY)?;
    require_schema(
        &fields[0],
        molten_preserves_core::schema::RESOURCE_CONSUMPTION_SCHEMA,
        FieldLabel("resource consumption schema"),
    )?;
    Ok(ResourceConsumption {
        grant_ref: record_string(&fields[1], "grant")?,
        kind: record_string(&fields[2], "kind")?,
        amount: record_u64(&fields[3], "amount")?,
        sequence: record_u64(&fields[4], "sequence")?,
        value: value.clone(),
    })
}
