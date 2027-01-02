//! Replica placement reports: admitted members, fault-domain spread, and majority reachability.

// r[impl molten.consensus.replica_placement_evidence]
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
pub fn consensus_placement_report(
    input: &super::ConsensusPlacementInput,
) -> crate::roster::denial::Result<super::ConsensusPlacementReport> {
    validate_placement_input(input)?;
    let diagnostics = placement_diagnostics(input)?;
    let decision = if diagnostics.is_empty() { "pass" } else { "deny" };
    let value = consensus_placement_report_value(input, decision, &diagnostics);
    Ok(super::ConsensusPlacementReport {
        report_ref: molten_preserves_core::build::canonical_hash(&value),
        decision: decision.to_owned(),
        group_id: input.group_id.clone(),
        admitted_members: input.admitted_members.clone(),
        diagnostics,
        value,
    })
}

fn validate_placement_input(input: &super::ConsensusPlacementInput) -> crate::roster::denial::Result<()> {
    crate::roster::screening::validate_group_id(&input.group_id)?;
    crate::roster::screening::ensure_count_at_most(
        crate::roster::screening::CountLimit {
            actual: input.admitted_members.len(),
            maximum: crate::roster::MAX_RAFT_MEMBERS,
        },
        "consensus placement admitted members",
    )?;
    crate::roster::screening::validate_refs(&input.candidate_members, "consensus placement candidate member ref")?;
    crate::roster::screening::validate_refs(&input.admitted_members, "consensus placement admitted member ref")?;
    crate::roster::screening::validate_refs(&input.fault_domain_refs, "consensus placement fault domain ref")?;
    crate::roster::screening::require_ref(
        &input.fault_domain_policy_ref,
        crate::roster::screening::RegistryLabel("consensus placement fault-domain policy ref"),
    )?;
    crate::roster::screening::validate_refs(&input.membership_refs, "consensus placement membership ref")?;
    crate::roster::screening::validate_refs(&input.placement_policy_refs, "consensus placement policy ref")?;
    crate::roster::screening::validate_refs(&input.denied_candidates, "consensus placement denied candidate ref")?;
    crate::roster::screening::validate_refs(&input.refresh_refs, "consensus placement refresh ref")?;
    crate::roster::screening::validate_diagnostic_strings(
        &input.latency_diagnostics,
        "consensus placement latency diagnostics",
    )?;
    debug_assert!(!input.group_id.is_empty());
    debug_assert!(input.admitted_members.len() <= crate::roster::MAX_RAFT_MEMBERS);
    Ok(())
}

pub fn parse_consensus_placement_report(
    value: &molten_preserves_core::model::PackedValue,
) -> crate::roster::denial::Result<super::ConsensusPlacementReport> {
    let fields = crate::roster::columns::record_fields_or(
        value,
        crate::roster::screening::RegistryLabel("consensus-placement-report-v1"),
        super::CONSENSUS_PLACEMENT_FIELD_COUNT,
        "expected <consensus-placement-report-v1 ...>",
    )?;
    crate::roster::columns::require_schema(
        &fields[0],
        super::CONSENSUS_PLACEMENT_REPORT_SCHEMA,
        crate::roster::screening::RegistryLabel("consensus placement schema"),
    )?;
    let decision = crate::roster::columns::record_string(&fields[1], "decision")?;
    let group_id = crate::roster::columns::record_string(&fields[2], "group")?;
    let admitted_members = crate::roster::columns::parse_ref_sequence(&fields[4], "admitted-members")?;
    let diagnostics = crate::roster::columns::parse_string_sequence(&fields[10], "diagnostics")?;
    crate::roster::columns::require_check(
        &crate::roster::columns::parse_checks(&fields[12])?,
        "placement-evidence-bound",
        crate::roster::screening::RegistryLabel("consensus placement report"),
    )?;
    debug_assert!(!decision.is_empty());
    debug_assert!(!group_id.is_empty());
    Ok(super::ConsensusPlacementReport {
        report_ref: molten_preserves_core::build::canonical_hash(value),
        decision,
        group_id,
        admitted_members,
        diagnostics,
        value: value.clone(),
    })
}

fn consensus_placement_report_value(
    input: &super::ConsensusPlacementInput,
    decision: &str,
    diagnostics: &[String],
) -> molten_preserves_core::model::PackedValue {
    let fault_domain_policy_check = if input.fault_domain_policy_ref.is_empty() {
        "fail"
    } else {
        "pass"
    };
    debug_assert!(!decision.is_empty());
    debug_assert!(!input.group_id.is_empty());
    molten_preserves_core::build::record("consensus-placement-report-v1", vec![
        molten_preserves_core::build::string(super::CONSENSUS_PLACEMENT_REPORT_SCHEMA),
        molten_preserves_core::build::record("decision", vec![molten_preserves_core::build::string(decision)]),
        molten_preserves_core::build::record("group", vec![molten_preserves_core::build::string(&input.group_id)]),
        molten_preserves_core::build::record("candidate-members", vec![molten_preserves_core::build::refs_sequence(
            &input.candidate_members,
        )]),
        molten_preserves_core::build::record("admitted-members", vec![molten_preserves_core::build::refs_sequence(
            &input.admitted_members,
        )]),
        molten_preserves_core::build::record("fault-domains", vec![molten_preserves_core::build::refs_sequence(
            &input.fault_domain_refs,
        )]),
        molten_preserves_core::build::record("fault-domain-policy", vec![molten_preserves_core::build::string(
            &input.fault_domain_policy_ref,
        )]),
        molten_preserves_core::build::record("membership", vec![molten_preserves_core::build::refs_sequence(
            &input.membership_refs,
        )]),
        molten_preserves_core::build::record("placement-policy", vec![molten_preserves_core::build::refs_sequence(
            &input.placement_policy_refs,
        )]),
        molten_preserves_core::build::record("majority-reachable", vec![molten_preserves_core::build::bool_value(
            molten_preserves_core::build::BooleanAtom::from(input.majority_reachable),
        )]),
        molten_preserves_core::build::record("diagnostics", vec![molten_preserves_core::build::refs_sequence(
            diagnostics,
        )]),
        molten_preserves_core::build::record("refresh", vec![molten_preserves_core::build::refs_sequence(
            &input.refresh_refs,
        )]),
        molten_preserves_core::build::checks_value(&[
            ("placement-evidence-bound", "pass"),
            ("fault-domain-policy-bound", fault_domain_policy_check),
            ("majority-reachability", decision),
        ]),
    ])
}

fn placement_diagnostics(input: &super::ConsensusPlacementInput) -> crate::roster::denial::Result<Vec<String>> {
    let mut diagnostics = Vec::new();
    if input.candidate_members.is_empty() {
        diagnostics.push("consensus placement requires candidate members".to_owned());
    }
    if input.admitted_members.is_empty() {
        diagnostics.push("consensus placement requires admitted members".to_owned());
    }
    diagnostics.extend(
        input
            .admitted_members
            .iter()
            .filter(|member| !input.candidate_members.contains(member))
            .map(|member| format!("admitted member {member} is not a placement candidate")),
    );
    diagnostics.extend(evidence_diagnostics(input));
    let unique_fault_domains = input.fault_domain_refs.iter().collect::<alloc::collections::BTreeSet<_>>().len();
    let quorum = super::majority_count(input.admitted_members.len())?;
    if unique_fault_domains < quorum {
        diagnostics
            .push(format!("unsafe fault-domain concentration: {unique_fault_domains} domains for quorum {quorum}"));
    }
    debug_assert!(quorum > 0);
    debug_assert!(diagnostics.iter().all(|item| !item.is_empty()));
    Ok(diagnostics)
}

fn evidence_diagnostics(input: &super::ConsensusPlacementInput) -> impl Iterator<Item = String> {
    let denials = [
        (input.membership_refs.is_empty(), "consensus placement requires membership evidence"),
        (input.placement_policy_refs.is_empty(), "consensus placement requires placement policy evidence"),
        (!input.majority_reachable, "consensus placement lacks majority reachability"),
        (
            input.fault_domain_refs.len() < input.admitted_members.len(),
            "consensus placement lacks a fault-domain ref for every admitted member",
        ),
    ];
    denials.into_iter().filter(|(is_denied, _)| *is_denied).map(|(_, text)| text.to_owned())
}
