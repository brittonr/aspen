//! Membership-probe, runbook and soak runs re-judged by the validators that judged them live,
//! against their retained selection: the cohort every read must cover is the declared members'
//! endpoint set, the probes and runbook actions must be exactly the ones the selection admitted,
//! and a soak's bounds must be the selected bounds. None of these transcripts carries a member's
//! signature; their environment and binding rest on the selection the summary binds.

type Issue = super::Issue;
type Retained = super::Retained;
type RunKind = super::RunKind;

pub(super) const MEMBERSHIP: &str = "membership-transcript.json";
pub(super) const RUNBOOK: &str = "runbook-transcript.json";
pub(super) const SOAK: &str = "soak.json";

/// Exactly the selected probes, in order, each denied; a foreign teardown's response answers the
/// signed teardown of its host's endpoint in the selected cohort run.
// r[impl molten.fabric_consistency.production_evidence_content]
pub(super) fn membership(run: &super::Run<'_>, retained: &Retained) -> Result<RunKind, Issue> {
    let transcript: crate::live_reliability::campaign::membership::Transcript = super::parsed(retained, MEMBERSHIP)?;
    run.identity(&transcript.run_id)?;
    let super::super::super::config::Scenario::MembershipProbes { probes } = &run.config().scenario else {
        return Err(Issue::ScenarioConflict);
    };
    let is_selected = transcript.probes.iter().map(|observed| &observed.probe).eq(probes.iter());
    let is_answered = transcript.probes.iter().all(|observed| {
        let host = run.admitted.host(&observed.probe.host);
        observed.response.as_ref().is_none_or(|response| {
            host.is_some_and(|host| response.endpoint == host.endpoint) && response.run_id == run.config().cohort_run_id
        })
    });
    if !is_selected || !is_answered {
        return Err(Issue::Transcript);
    }
    crate::live_reliability::campaign::membership::validate(&transcript, &run.endpoints())
        .map_err(|_| Issue::Transcript)?;
    debug_assert_eq!(transcript.probes.len(), probes.len());
    debug_assert_eq!(transcript.run_id, run.run_id);
    Ok(RunKind::MembershipProbes)
}

/// Exactly the selected runbook steps, in order, each having run every admitted action on every
/// host it names (`all`: every member, in selection order), and every action having succeeded.
// r[impl molten.fabric_consistency.production_evidence_content]
pub(super) fn runbook(run: &super::Run<'_>, retained: &Retained) -> Result<RunKind, Issue> {
    let transcript: crate::live_reliability::campaign::runbook::Transcript = super::parsed(retained, RUNBOOK)?;
    run.identity(&transcript.run_id)?;
    let super::super::super::config::Scenario::OperatorRecovery { steps } = &run.config().scenario else {
        return Err(Issue::ScenarioConflict);
    };
    let is_planned = transcript.steps.len() == steps.len()
        && transcript.steps.iter().zip(steps).all(|(recorded, planned)| {
            let executed = recorded.executed.iter().map(|executed| (executed.host.as_str(), executed.command.as_str()));
            recorded.id == planned.id && recorded.kind == planned.kind && executed.eq(expanded(run, planned))
        });
    if !is_planned {
        return Err(Issue::Transcript);
    }
    crate::live_reliability::campaign::runbook::validate(&transcript, &run.endpoints())
        .map_err(|_| Issue::Transcript)?;
    Ok(RunKind::OperatorRecovery)
}

/// `step`'s actions expanded per host, as the recorder runs them.
fn expanded<'a>(
    run: &'a super::Run<'_>,
    step: &'a crate::live_reliability::campaign::runbook::Step,
) -> impl Iterator<Item = (&'a str, &'a str)> {
    step.actions.iter().flat_map(move |action| {
        let is_addressed = |host: &&crate::live_reliability::campaign::config::Host| {
            action.host == crate::live_reliability::campaign::runbook::ALL_HOSTS || host.node == action.host
        };
        run.config()
            .hosts
            .iter()
            .filter(is_addressed)
            .map(|host| (host.node.as_str(), action.script.as_str()))
    })
}

/// A soak whose live evaluation passed and whose retained report is exactly what its samples yield
/// against the bounds its selection declared, over the whole selected cohort.
// r[impl molten.fabric_consistency.production_evidence_content]
pub(super) fn soak(run: &super::Run<'_>, retained: &Retained) -> Result<RunKind, Issue> {
    let soak: crate::live_reliability::campaign::sampler::Soak = super::parsed(retained, SOAK)?;
    if soak.schema != crate::live_reliability::campaign::sampler::SCHEMA {
        return Err(Issue::RunMalformed);
    }
    run.identity(&soak.run_id)?;
    let super::super::super::config::Scenario::ResourceSoak { declared, .. } = &run.config().scenario else {
        return Err(Issue::ScenarioConflict);
    };
    let report = soak.report.as_ref().filter(|_| soak.issue.is_none()).ok_or(Issue::Soak)?;
    if report.declared != *declared {
        return Err(Issue::Soak);
    }
    let rejudged = crate::live_reliability::campaign::soak::evaluate(declared, &soak.samples);
    if rejudged.as_ref() != Ok(report) {
        return Err(Issue::Soak);
    }
    Ok(RunKind::ResourceSoak)
}

// A stale-epoch replay re-judged against its selection and authenticated as far as its retained
// exchange allows: every recorded request must carry the controller's signature under its declared
// client key, over exactly that request, its nonce and fence term, and name the selection's cohort
// run and a declared endpoint; every recorded response must answer its request. Responses are
// unsigned: what a member answered is the controller's record, not the member's signed statement.
type Transcript = crate::live_reliability::campaign::replay::Transcript;

pub(super) const FILE: &str = "replay-transcript.json";

// r[impl molten.fabric_consistency.production_evidence_content]
pub(super) fn check(run: &super::Run<'_>, retained: &Retained) -> Result<RunKind, Issue> {
    let transcript: Transcript = super::parsed(retained, FILE)?;
    run.identity(&transcript.run_id)?;
    let super::super::super::config::Scenario::StaleEpochReplay { member } = &run.config().scenario else {
        return Err(Issue::ScenarioConflict);
    };
    if transcript.member != *member {
        return Err(Issue::Transcript);
    }
    let endpoints = run.endpoints();
    if !is_stepped_cohort(&transcript) {
        return Err(Issue::Transcript);
    }
    crate::live_reliability::campaign::replay::validate(&transcript, &endpoints).map_err(|_| Issue::Transcript)?;
    authenticate(run, &transcript, &endpoints)?;
    Ok(RunKind::StaleEpochReplay)
}

/// The final reads name exactly the distinct endpoints the replay's steps addressed, each once.
fn is_stepped_cohort(transcript: &Transcript) -> bool {
    let stepped: std::collections::BTreeSet<&str> =
        transcript.steps.iter().map(|step| step.endpoint.as_str()).collect();
    let read: std::collections::BTreeSet<&str> =
        transcript.after.reads.iter().map(|read| read.endpoint.as_str()).collect();
    read.len() == transcript.after.reads.len() && read == stepped
}

/// Every exchange step's request signed under the declared client key for the selected cohort run
/// and a declared endpoint, answered by a response bound to it; every other step a remote action or
/// an attempt the controller never sent.
// r[impl molten.fabric_consistency.production_evidence_keys]
fn authenticate(
    run: &super::Run<'_>,
    transcript: &Transcript,
    endpoints: &std::collections::BTreeSet<String>,
) -> Result<(), Issue> {
    let client = &run.declaration.topology.controller_client_public_key;
    for step in &transcript.steps {
        let (request, response) = match (&step.request, &step.response, step.exit) {
            (Some(request), Some(response), None) => (request, response),
            (None, None, Some(_)) => continue,
            (None, Some(response), None) if is_unsent_attempt(run, step, response) => continue,
            _ => return Err(Issue::Transcript),
        };
        let authorization = request.authorization.as_ref().ok_or(Issue::RequestSignature)?;
        let mut unsigned = request.clone();
        unsigned.authorization = None;
        crate::live_reliability::authority::verify_invocation(client, &unsigned, authorization)
            .map_err(|_| Issue::RequestSignature)?;
        if request.run_id != run.config().cohort_run_id || !endpoints.contains(&request.endpoint) {
            return Err(Issue::RequestSignature);
        }
        crate::live_reliability::protocol::validate_response(request, response.clone())
            .map_err(|_| Issue::Transcript)?;
    }
    debug_assert!(!client.is_empty());
    debug_assert!(!endpoints.is_empty());
    Ok(())
}

/// A capture or retry attempt the controller never sent, because it got no fence term or could not
/// sign: its own pre-effect failure in the selected cohort run at the step's endpoint. It carries
/// no request, so no signature stands for it and it evidences nothing the validator counts.
fn is_unsent_attempt(
    run: &super::Run<'_>,
    step: &crate::live_reliability::campaign::replay::Step,
    response: &crate::live_reliability::protocol::Response,
) -> bool {
    let is_attempt = matches!(
        step.kind,
        crate::live_reliability::campaign::replay::Kind::Capture
            | crate::live_reliability::campaign::replay::Kind::FailoverRetry
            | crate::live_reliability::campaign::replay::Kind::ResignedRetry
    );
    let is_own_denial = response.outcome == crate::live_reliability::protocol::Outcome::Fail
        && response.pre_effect_denial
        && response.run_id == run.config().cohort_run_id
        && response.endpoint == step.endpoint;
    is_attempt && is_own_denial
}
