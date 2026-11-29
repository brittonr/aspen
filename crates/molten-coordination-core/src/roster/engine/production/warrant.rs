//! Environment-scoped production policies and operator approval receipts, parsed from canonical
//! values. The crate only parses them: no function here or elsewhere in it builds an approval, so
//! an approval can only arrive as a value an operator produced.

const POLICY_LABEL: &str = "consensus-engine-production-policy-v1";
const APPROVAL_LABEL: &str = "consensus-engine-operator-approval-v1";
const EVIDENCE_CLASS_LABEL: &str = "evidence-class";
const EVIDENCE_CLASS_ARITY: u64 = 2;
const ADJACENT_PAIR: usize = 2;

// r[impl molten.fabric_consistency.production_admission_decision]
pub fn parse_consensus_engine_production_policy(
    value: &molten_preserves_core::model::PackedValue,
) -> crate::roster::denial::Result<super::types::ConsensusEngineProductionPolicy> {
    let fields = crate::roster::columns::record_fields_or(
        value,
        POLICY_LABEL,
        super::CONSENSUS_ENGINE_PRODUCTION_POLICY_FIELD_COUNT,
        "expected <consensus-engine-production-policy-v1 ...>",
    )?;
    crate::roster::columns::require_schema(
        &fields[0],
        super::CONSENSUS_ENGINE_PRODUCTION_POLICY_SCHEMA,
        "consensus engine production policy schema",
    )?;
    let policy = super::types::ConsensusEngineProductionPolicy {
        policy_ref: molten_preserves_core::build::canonical_hash(value),
        policy_id: crate::roster::columns::record_string(&fields[1], "policy-id")?,
        algorithm_profile: crate::roster::columns::record_string(&fields[2], "profile")?,
        profile_version: crate::roster::columns::record_string(&fields[3], "version")?,
        implementation_id: crate::roster::columns::record_string(&fields[4], "implementation")?,
        environment: crate::roster::columns::record_string(&fields[5], "environment")?,
        failure_model_ref: crate::roster::columns::record_ref(&fields[6], "failure-model")?,
        evidence: parse_evidence_classes(&fields[7])?,
        max_approval_seconds: crate::roster::columns::record_u64(&fields[8], "approval-window")?,
        rollback_posture: crate::roster::columns::record_string(&fields[9], "rollback")?,
        value: value.clone(),
    };
    validate_policy(&policy)?;
    Ok(policy)
}

fn validate_policy(policy: &super::types::ConsensusEngineProductionPolicy) -> crate::roster::denial::Result<()> {
    crate::roster::screening::validate_non_empty(&policy.policy_id, "production policy id")?;
    crate::roster::screening::validate_non_empty(&policy.algorithm_profile, "production policy profile")?;
    crate::roster::screening::validate_non_empty(&policy.profile_version, "production policy profile version")?;
    crate::roster::screening::validate_non_empty(&policy.implementation_id, "production policy implementation")?;
    crate::roster::screening::validate_non_empty(&policy.environment, "production policy environment")?;
    crate::roster::screening::validate_non_empty(&policy.rollback_posture, "production policy rollback posture")?;
    if policy.max_approval_seconds == 0 {
        return Err(crate::roster::denial::RegistryError::Denied("production policy approval window must be positive"));
    }
    Ok(())
}

/// `<evidence [<evidence-class class ref> ...]>`: one accepted evidence ref per known class.
fn parse_evidence_classes(
    value: &molten_preserves_core::model::PackedValue,
) -> crate::roster::denial::Result<alloc::collections::BTreeMap<String, String>> {
    let items = crate::roster::columns::field_sequence(value, "evidence")?;
    crate::roster::screening::ensure_count_at_most(
        items.len(),
        super::PRODUCTION_EVIDENCE_CLASSES.len(),
        "production policy evidence classes",
    )?;
    let mut evidence = alloc::collections::BTreeMap::new();
    for item in items {
        let (class, reference) = parse_evidence_class(item)?;
        if evidence.insert(class, reference).is_some() {
            return Err(crate::roster::denial::RegistryError::Denied("production policy repeats an evidence class"));
        }
    }
    Ok(evidence)
}

fn parse_evidence_class(
    item: &molten_preserves_core::model::PackedValue,
) -> crate::roster::denial::Result<(String, String)> {
    let [class, reference] = crate::roster::columns::record_fields(item, EVIDENCE_CLASS_LABEL, EVIDENCE_CLASS_ARITY)?
    else {
        return Err(crate::roster::denial::RegistryError::RecordShape {
            label: EVIDENCE_CLASS_LABEL,
        });
    };
    let class = crate::roster::columns::required_string(class, "evidence class")?;
    if !super::PRODUCTION_EVIDENCE_CLASSES.contains(&class.as_str()) {
        return Err(crate::roster::denial::RegistryError::Unsupported {
            subject: "production evidence class",
            value: class,
        });
    }
    Ok((class, crate::roster::columns::required_ref(reference, "evidence class ref")?))
}

// r[impl molten.fabric_consistency.production_admission_decision]
pub fn parse_consensus_engine_operator_approval(
    value: &molten_preserves_core::model::PackedValue,
) -> crate::roster::denial::Result<super::types::ConsensusEngineOperatorApproval> {
    let fields = crate::roster::columns::record_fields_or(
        value,
        APPROVAL_LABEL,
        super::CONSENSUS_ENGINE_OPERATOR_APPROVAL_FIELD_COUNT,
        "expected <consensus-engine-operator-approval-v1 ...>",
    )?;
    crate::roster::columns::require_schema(
        &fields[0],
        super::CONSENSUS_ENGINE_OPERATOR_APPROVAL_SCHEMA,
        "consensus engine operator approval schema",
    )?;
    let approval = super::types::ConsensusEngineOperatorApproval {
        approval_ref: molten_preserves_core::build::canonical_hash(value),
        operator_id: crate::roster::columns::record_string(&fields[1], "operator")?,
        policy_ref: crate::roster::columns::record_ref(&fields[2], "policy")?,
        descriptor_ref: crate::roster::columns::record_ref(&fields[3], "descriptor")?,
        environment: crate::roster::columns::record_string(&fields[4], "environment")?,
        failure_model_ref: crate::roster::columns::record_ref(&fields[5], "failure-model")?,
        evidence_refs: crate::roster::columns::parse_ref_sequence(&fields[6], "evidence")?,
        approved_at: crate::roster::columns::record_u64(&fields[7], "approved-at")?,
        expires_at: crate::roster::columns::record_u64(&fields[8], "expires-at")?,
        value: value.clone(),
    };
    validate_approval(&approval)?;
    Ok(approval)
}

fn validate_approval(approval: &super::types::ConsensusEngineOperatorApproval) -> crate::roster::denial::Result<()> {
    crate::roster::screening::validate_non_empty(&approval.operator_id, "operator approval operator")?;
    crate::roster::screening::validate_non_empty(&approval.environment, "operator approval environment")?;
    if approval.expires_at <= approval.approved_at {
        return Err(crate::roster::denial::RegistryError::Denied("operator approval must expire after it is approved"));
    }
    let is_sorted_unique = approval.evidence_refs.windows(ADJACENT_PAIR).all(|pair| pair[0] < pair[1]);
    if approval.evidence_refs.is_empty() || !is_sorted_unique {
        return Err(crate::roster::denial::RegistryError::Denied(
            "operator approval evidence refs must be non-empty, sorted and unique",
        ));
    }
    Ok(())
}
