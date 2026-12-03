//! Non-workload runs re-judged by the validators that judged them live. A transcript retains no
//! campaign selection, so the cohort it must have served on every endpoint is the endpoint set its
//! own post-phase cohort reads name: one set across every read, of a static voter count. No
//! transcript or soak carries the startup source binding or environment; for these runs both rest
//! on the run's summary, which [`super::check_summary`] binds to the bundle.

type Issue = super::Issue;
type Retained = super::Retained;
type RunKind = super::RunKind;

type Endpoints = std::collections::BTreeSet<String>;

const REPLAY: &str = "replay-transcript.json";
const MEMBERSHIP: &str = "membership-transcript.json";
const RUNBOOK: &str = "runbook-transcript.json";
const SOAK: &str = "soak.json";

// r[impl molten.fabric_consistency.production_evidence_content]
pub(super) fn replay(run: &super::Run<'_>, retained: &Retained) -> Result<RunKind, Issue> {
    let transcript: crate::live_reliability::campaign::replay::Transcript = super::parsed(retained, REPLAY)?;
    run.identity(&transcript.run_id)?;
    let endpoints = cohort([&transcript.after])?;
    crate::live_reliability::campaign::replay::validate(&transcript, &endpoints).map_err(|_| Issue::Transcript)?;
    Ok(RunKind::StaleEpochReplay)
}

// r[impl molten.fabric_consistency.production_evidence_content]
pub(super) fn membership(run: &super::Run<'_>, retained: &Retained) -> Result<RunKind, Issue> {
    let transcript: crate::live_reliability::campaign::membership::Transcript = super::parsed(retained, MEMBERSHIP)?;
    run.identity(&transcript.run_id)?;
    let endpoints = cohort([&transcript.after])?;
    crate::live_reliability::campaign::membership::validate(&transcript, &endpoints).map_err(|_| Issue::Transcript)?;
    Ok(RunKind::MembershipProbes)
}

// r[impl molten.fabric_consistency.production_evidence_content]
pub(super) fn runbook(run: &super::Run<'_>, retained: &Retained) -> Result<RunKind, Issue> {
    let transcript: crate::live_reliability::campaign::runbook::Transcript = super::parsed(retained, RUNBOOK)?;
    run.identity(&transcript.run_id)?;
    let endpoints = cohort(transcript.steps.iter().map(|step| &step.after))?;
    crate::live_reliability::campaign::runbook::validate(&transcript, &endpoints).map_err(|_| Issue::Transcript)?;
    Ok(RunKind::OperatorRecovery)
}

/// A soak whose live evaluation passed, sampled the whole cohort, and whose retained report is
/// exactly what its samples yield against the bounds it declared.
// r[impl molten.fabric_consistency.production_evidence_content]
pub(super) fn soak(run: &super::Run<'_>, retained: &Retained) -> Result<RunKind, Issue> {
    let soak: crate::live_reliability::campaign::sampler::Soak = super::parsed(retained, SOAK)?;
    if soak.schema != crate::live_reliability::campaign::sampler::SCHEMA {
        return Err(Issue::RunMalformed);
    }
    run.identity(&soak.run_id)?;
    let report = soak.report.as_ref().filter(|_| soak.issue.is_none()).ok_or(Issue::Soak)?;
    if !is_voter_count(report.declared.hosts.len()) {
        return Err(Issue::Soak);
    }
    let rejudged = crate::live_reliability::campaign::soak::evaluate(&report.declared, &soak.samples);
    if rejudged.as_ref() != Ok(report) {
        return Err(Issue::Soak);
    }
    Ok(RunKind::ResourceSoak)
}

/// The one endpoint set every cohort observation read, when it is a static voter count.
fn cohort<'a>(
    observations: impl IntoIterator<Item = &'a crate::live_reliability::campaign::verify::Cohort>,
) -> Result<Endpoints, Issue> {
    let mut sets = observations
        .into_iter()
        .map(|cohort| cohort.reads.iter().map(|read| read.endpoint.clone()).collect::<Endpoints>());
    let endpoints = sets.next().ok_or(Issue::Transcript)?;
    if !is_voter_count(endpoints.len()) || sets.any(|set| set != endpoints) {
        return Err(Issue::Transcript);
    }
    Ok(endpoints)
}

fn is_voter_count(count: usize) -> bool {
    crate::live_reliability::campaign::config::VOTER_COUNTS.contains(&count)
}
