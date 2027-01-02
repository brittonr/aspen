//! Guest history: the producer's consumer-oracle intake recomputed from the retained records,
//! and Molten's own Phase 1 chain projection rules applied to the same records.

/// The producer's blocker for a participant that reported more than one boundary projection.
const CONFLICTING_BOUNDARY_PROJECTIONS: &str = "conflicting boundary projections";

pub(super) struct Recomputed {
    pub sources_ref: String,
    pub cohort_ref: String,
    pub oracle_ref: String,
    pub history: chaoscontrol_smr::HistoryReport,
}

struct Intake<'a> {
    sources: &'a [chaoscontrol_smr::observation::guest::GuestSource],
    execution_ref: &'a str,
    records: &'a [chaoscontrol_smr::observation::ProtocolObservation],
    drains: &'a [chaoscontrol_smr::observation::Drain],
}

impl chaoscontrol_smr::observation::guest::MultiNodeGuestIntake for Intake<'_> {
    fn sources(&self) -> &[chaoscontrol_smr::observation::guest::GuestSource] {
        self.sources
    }
    fn execution_ref(&self) -> &str {
        self.execution_ref
    }
    fn observations(&self) -> &[chaoscontrol_smr::observation::ProtocolObservation] {
        self.records
    }
    fn drains(&self) -> &[chaoscontrol_smr::observation::Drain] {
        self.drains
    }
}

/// Recompute `validate_guest_history` exactly as the producer revision does: a complete cohort,
/// or one whose only blocker is a repeated boundary projection that the chain oracle proves to be
/// a safety violation.
pub(super) fn recompute(
    expected: &super::ExpectedGuestExecution,
    plan: &chaoscontrol_smr::SmrWorkloadPlan,
    retained: &super::RetainedRun,
) -> Result<(Recomputed, Vec<chaoscontrol_smr::ChainObservation>), super::ImportIssue> {
    let (records, drains) = (retained.records, retained.drains);
    let intake = Intake {
        sources: retained.sources,
        execution_ref: &retained.bundle.execution_ref,
        records,
        drains,
    };
    let sources_ref = chaoscontrol_smr::observation::guest::validate_sources(&expected.protocol, &intake)
        .map_err(|_| super::ImportIssue::Source)?;
    let cohort =
        chaoscontrol_smr::observation::assemble_cohort(&expected.protocol, &expected.boundary_ref, records, drains)
            .map_err(|_| super::ImportIssue::History)?;
    let is_repeated_boundary = cohort.completeness == chaoscontrol_smr::observation::Completeness::Conflicting
        && cohort.blockers.iter().all(|blocker| blocker == CONFLICTING_BOUNDARY_PROJECTIONS);
    if cohort.completeness != chaoscontrol_smr::observation::Completeness::Complete && !is_repeated_boundary {
        return Err(super::ImportIssue::History);
    }
    if u64::try_from(records.len()).map_err(|_| super::ImportIssue::Bounds)? > expected.protocol.bounds.oracle_work {
        return Err(super::ImportIssue::Bounds);
    }
    let chains = records.iter().map(decode_projection).collect::<Result<Vec<_>, _>>()?;
    let history = chaoscontrol_smr::validate_history(plan, &chains).map_err(|_| super::ImportIssue::History)?;
    if is_repeated_boundary && history.verdict != chaoscontrol_smr::SafetyVerdict::Fail {
        return Err(super::ImportIssue::History);
    }
    let recomputed = Recomputed {
        sources_ref,
        cohort_ref: cohort.cohort_ref,
        oracle_ref: expected.protocol.independent_oracle_ref.clone(),
        history,
    };
    Ok((recomputed, chains))
}

fn decode_projection(
    record: &chaoscontrol_smr::observation::ProtocolObservation,
) -> Result<chaoscontrol_smr::ChainObservation, super::ImportIssue> {
    let bytes = record.projection.as_deref().ok_or(super::ImportIssue::Observation)?;
    let observation: chaoscontrol_smr::ChainObservation =
        serde_json::from_slice(bytes).map_err(|_| super::ImportIssue::Observation)?;
    if Some(observation.replica_id.as_str()) != record.participant_ref.strip_prefix(chaoscontrol_smr::DIGEST_PREFIX)
        || observation.event_sequence != record.source_sequence
    {
        return Err(super::ImportIssue::Observation);
    }
    Ok(observation)
}

/// One departure from Molten's committed-apply projection rules.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub(super) struct MoltenViolation {
    pub replica_id: String,
    pub source_sequence: u64,
    pub command_index: u64,
    pub rule: &'static str,
}

/// Molten's Phase 1 rules over each record: inline, source-bound projection bytes within the
/// wire bound, the admitted envelope, and the workload's own chain profile.
// r[impl molten.consensus.chaoscontrol_chain_observation]
pub(super) fn admit_records(
    expected: &super::ExpectedGuestExecution,
    plan: &chaoscontrol_smr::SmrWorkloadPlan,
    profile_ref: &str,
    records: &[chaoscontrol_smr::observation::ProtocolObservation],
    chains: &[chaoscontrol_smr::ChainObservation],
) -> Result<(), super::ImportIssue> {
    for (record, observation) in records.iter().zip(chains) {
        let bytes = record.projection.as_deref().ok_or(super::ImportIssue::Observation)?;
        let length = u64::try_from(bytes.len()).map_err(|_| super::ImportIssue::Bounds)?;
        if length > super::super::wire::MAX_INLINE_PROJECTION_BYTES
            || chaoscontrol_smr::observation::projection_ref(bytes) != record.projection_ref
            || observation.profile_ref != plan.profile_ref
        {
            return Err(super::ImportIssue::Observation);
        }
        record.admit(&expected.protocol, profile_ref).map_err(|_| super::ImportIssue::Observation)?;
    }
    Ok(())
}

/// Molten's Phase 1 committed-apply rules, per replica in source order and across replicas:
/// command indices start at one and stay contiguous, the first prior digest is Molten's own
/// genesis for the bound initial state, each prior digest links the previous transition, and every
/// replica agrees on the digest and application state at each command index.
// r[impl molten.consensus.chaoscontrol_safety]
pub(super) fn molten_violations(
    plan: &chaoscontrol_smr::SmrWorkloadPlan,
    records: &[chaoscontrol_smr::observation::ProtocolObservation],
    chains: &[chaoscontrol_smr::ChainObservation],
) -> Result<Vec<MoltenViolation>, super::ImportIssue> {
    let genesis = crate::fabric_consistency::chaoscontrol::chain_genesis(
        crate::fabric_consistency::chaoscontrol::ProfileRef(&plan.profile_ref),
        &plan.profile.initial_state_ref,
    );
    if genesis != plan.genesis_digest {
        return Err(super::ImportIssue::Observation);
    }
    let mut order: Vec<(&str, u64, &chaoscontrol_smr::ChainObservation)> = records
        .iter()
        .zip(chains)
        .map(|(record, chain)| (record.participant_ref.as_str(), record.source_sequence, chain))
        .collect();
    order.sort_by(|left, right| (left.0, left.1).cmp(&(right.0, right.1)));
    let mut violations = Vec::with_capacity(order.len());
    let mut agreed: std::collections::BTreeMap<u64, (&str, &str)> = std::collections::BTreeMap::new();
    let mut cursor: (&str, u64, &str) = ("", 0, "");
    for (participant, source_sequence, chain) in order {
        if cursor.0 != participant {
            let first = crate::fabric_consistency::chaoscontrol::FIRST_CHAOSCONTROL_COMMAND_INDEX;
            cursor = (participant, first, genesis.as_str());
        }
        let violation = |rule| MoltenViolation {
            replica_id: chain.replica_id.clone(),
            source_sequence,
            command_index: chain.command_index,
            rule,
        };
        if let Some(rule) = link_rule(chain, cursor.1, cursor.2) {
            violations.push(violation(rule));
            continue;
        }
        cursor = (participant, cursor.1.saturating_add(1), chain.digest.as_str());
        let state = (chain.digest.as_str(), chain.application_state_ref.as_str());
        if *agreed.entry(chain.command_index).or_insert(state) != state {
            violations.push(violation("divergent-transition"));
        }
    }
    Ok(violations)
}

fn link_rule(chain: &chaoscontrol_smr::ChainObservation, next_index: u64, prior_digest: &str) -> Option<&'static str> {
    if chain.command_index < next_index {
        Some("stale-or-duplicate-apply")
    } else if chain.command_index > next_index {
        Some("noncontiguous-apply")
    } else if chain.prior_digest != prior_digest {
        Some("prior-digest")
    } else {
        None
    }
}

/// Molten's verdict over its own rules.
pub(super) fn molten_verdict(violations: &[MoltenViolation]) -> chaoscontrol_smr::SafetyVerdict {
    if violations.is_empty() {
        chaoscontrol_smr::SafetyVerdict::Pass
    } else {
        chaoscontrol_smr::SafetyVerdict::Fail
    }
}
