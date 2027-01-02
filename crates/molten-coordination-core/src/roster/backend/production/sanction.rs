//! Environment-scoped production policies, parsed from canonical values. A committed policy alone
//! admits, for its environment and its startup source binding; the crate only parses it.

#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
const POLICY_LABEL: &str = "consensus-engine-production-policy-v2";
const EVIDENCE_CLASS_LABEL: &str = "evidence-class";
const EVIDENCE_CLASS_ARITY: u64 = 2;

// r[impl molten.fabric_consistency.production_admission_decision]
// r[impl molten.fabric_consistency.production_admission_source_binding]
pub fn parse_consensus_engine_production_policy(
    value: &molten_preserves_core::model::PackedValue,
) -> crate::roster::denial::Result<super::types::ConsensusEngineProductionPolicy> {
    let fields = crate::roster::columns::record_fields_or(
        value,
        crate::roster::screening::RegistryLabel(POLICY_LABEL),
        super::CONSENSUS_ENGINE_PRODUCTION_POLICY_FIELD_COUNT,
        "expected <consensus-engine-production-policy-v2 ...>",
    )?;
    crate::roster::columns::require_schema(
        &fields[0],
        super::CONSENSUS_ENGINE_PRODUCTION_POLICY_SCHEMA,
        crate::roster::screening::RegistryLabel("consensus engine production policy schema"),
    )?;
    let policy = super::types::ConsensusEngineProductionPolicy {
        policy_ref: molten_preserves_core::build::canonical_hash(value),
        policy_id: crate::roster::columns::record_string(&fields[1], "policy-id")?,
        algorithm_profile: crate::roster::columns::record_string(&fields[2], "profile")?,
        profile_version: crate::roster::columns::record_string(&fields[3], "version")?,
        implementation_id: crate::roster::columns::record_string(&fields[4], "implementation")?,
        environment: crate::roster::columns::record_string(&fields[5], "environment")?,
        failure_model_ref: crate::roster::columns::record_ref(&fields[6], "failure-model")?,
        source_binding_ref: crate::roster::columns::record_ref(&fields[7], "source-binding")?,
        evidence: parse_evidence_classes(&fields[8])?,
        rollback_posture: crate::roster::columns::record_string(&fields[9], "rollback")?,
        value: value.clone(),
    };
    validate_policy(&policy)?;
    debug_assert!(!policy.policy_id.is_empty());
    debug_assert!(!policy.environment.is_empty());
    Ok(policy)
}

fn validate_policy(policy: &super::types::ConsensusEngineProductionPolicy) -> crate::roster::denial::Result<()> {
    crate::roster::screening::validate_non_empty(
        &policy.policy_id,
        crate::roster::screening::RegistryLabel("production policy id"),
    )?;
    crate::roster::screening::validate_non_empty(
        &policy.algorithm_profile,
        crate::roster::screening::RegistryLabel("production policy profile"),
    )?;
    crate::roster::screening::validate_non_empty(
        &policy.profile_version,
        crate::roster::screening::RegistryLabel("production policy profile version"),
    )?;
    crate::roster::screening::validate_non_empty(
        &policy.implementation_id,
        crate::roster::screening::RegistryLabel("production policy implementation"),
    )?;
    crate::roster::screening::validate_non_empty(
        &policy.environment,
        crate::roster::screening::RegistryLabel("production policy environment"),
    )?;
    crate::roster::screening::validate_non_empty(
        &policy.rollback_posture,
        crate::roster::screening::RegistryLabel("production policy rollback posture"),
    )?;
    debug_assert!(!policy.policy_id.is_empty());
    debug_assert!(!policy.rollback_posture.is_empty());
    Ok(())
}

/// `<evidence [<evidence-class class ref> ...]>`: one accepted evidence ref per known class.
fn parse_evidence_classes(
    value: &molten_preserves_core::model::PackedValue,
) -> crate::roster::denial::Result<alloc::collections::BTreeMap<String, String>> {
    let items = crate::roster::columns::field_sequence(value, "evidence")?;
    crate::roster::screening::ensure_count_at_most(
        crate::roster::screening::CountLimit {
            actual: items.len(),
            maximum: super::PRODUCTION_EVIDENCE_CLASSES.len(),
        },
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
