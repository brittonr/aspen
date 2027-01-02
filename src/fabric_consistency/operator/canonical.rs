use super::*;

pub(super) fn preflight_ref(action: Action, dry_run: bool, plan: &PortPlan) -> crate::failures::Result<String> {
    crate::codec::validate_content_ref(&plan.plan_ref)?;
    crate::codec::canonical_hash(&crate::codec::record("fabric-consistency-operator-preflight-v1", vec![
        crate::codec::string(action.as_str()),
        crate::codec::bool_value(crate::codec::BooleanAtom::from(dry_run)),
        crate::codec::string(&plan.plan_ref),
        crate::codec::string(plan.decision.as_str()),
        crate::codec::string(plan.lifecycle_before.as_str()),
        crate::codec::string(plan.lifecycle_after.as_str()),
    ]))
}

pub(super) fn execution_ref(
    preflight: &Preflight,
    status: ExecutionStatus,
    effect_ref: Option<&str>,
) -> crate::failures::Result<String> {
    let effect = match effect_ref {
        Some(reference) => {
            crate::codec::validate_content_ref(reference)?;
            crate::codec::record("some", vec![crate::codec::string(reference)])
        }
        None => crate::codec::record("none", Vec::new()),
    };
    crate::codec::canonical_hash(&crate::codec::record("fabric-consistency-operator-execution-v1", vec![
        crate::codec::string(&preflight.preflight_ref),
        crate::codec::string(preflight.action.as_str()),
        crate::codec::string(status.as_str()),
        effect,
    ]))
}

pub(super) fn readback_ref(
    binding: &Group,
    replica: &ReplicaState,
    evidence_refs: &[String],
    evidence_truncated: bool,
    health: &crate::fabric_consistency::raft::ReplicaAggregateHealth,
) -> crate::failures::Result<String> {
    for reference in evidence_refs {
        crate::codec::validate_content_ref(reference)?;
    }
    debug_assert!(!binding.binding_ref.is_empty());
    debug_assert!(!replica.node_id.is_empty());
    crate::codec::canonical_hash(&crate::codec::record("fabric-consistency-operator-readback-v1", vec![
        crate::codec::string(&binding.binding_ref),
        crate::codec::string(&binding.group_id),
        crate::codec::string(&binding.extension_id),
        crate::codec::string(&binding.service_id),
        crate::codec::u64_value(binding.service_generation),
        crate::codec::string(binding.lifecycle.as_str()),
        crate::codec::string(&replica.node_id),
        crate::codec::string(replica.role.as_str()),
        crate::codec::string(replica.lifecycle.as_str()),
        crate::codec::u64_value(replica.term),
        crate::codec::u64_value(replica.commit_index),
        crate::codec::u64_value(replica.last_applied),
        crate::codec::sequence(evidence_refs.iter().map(crate::codec::string).collect()),
        crate::codec::bool_value(crate::codec::BooleanAtom::from(evidence_truncated)),
        crate::codec::string(&health.evidence_ref),
        crate::codec::bool_value(crate::codec::BooleanAtom::from(health.production_admitted)),
    ]))
}
