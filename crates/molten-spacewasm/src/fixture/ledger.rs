use super::*;

pub struct Replay {
    pub segmented: Report,
    pub uninterrupted: Report,
    pub receipt: String,
}

/// Both profiles must have been independently admitted against the same artifact,
/// input and authority. No plan or profile is mutated to manufacture a schedule.
pub fn replay(segmented: Request<'_>, uninterrupted: Request<'_>) -> Result<Replay, String> {
    compare_replay(run(segmented)?, run(uninterrupted)?)
}

pub fn compare_replay(segmented: Report, uninterrupted: Report) -> Result<Replay, String> {
    let (left, right) = (&segmented.binding, &uninterrupted.binding);
    let is_same_identity =
        segmented.name == uninterrupted.name && left.actor == right.actor && left.generation == right.generation;
    let is_same_inputs = left.artifact == right.artifact && left.input == right.input;
    let is_same_grants =
        left.authority == right.authority && left.resource == right.resource && left.effects == right.effects;
    if !is_same_identity || !is_same_inputs || !is_same_grants {
        return Err("replay binding differs beyond independently admitted profile".into());
    }
    if !segmented.passed || !uninterrupted.passed {
        return Err("fixture expectations failed before replay comparison".into());
    }
    validate_schedule(&segmented, &uninterrupted)?;
    let left = segmented.observation.as_ref().ok_or("segmented observation absent")?;
    let right = uninterrupted.observation.as_ref().ok_or("uninterrupted observation absent")?;
    terminal_evidence(&segmented, left)?;
    terminal_evidence(&uninterrupted, right)?;
    let receipt = crate::receipt::replay(left, right)?;
    debug_assert!(segmented.passed && uninterrupted.passed);
    debug_assert!(!receipt.is_empty());
    Ok(Replay {
        segmented,
        uninterrupted,
        receipt,
    })
}

pub(super) fn terminal_evidence(report: &Report, observation: &crate::receipt::Observation) -> Result<(), String> {
    let binding = report.binding.identity()?;
    let identity = observation.identity()?;
    crate::receipt::validate_events(&report.events, &binding)?;
    let mut terminals = report.events.iter().filter(|event| event.phase() == "terminal");
    if terminals.next().is_none_or(|event| event.detail() != identity) || terminals.next().is_some() {
        return Err("terminal event does not bind actual observation".into());
    }
    if !report.events.windows(2).any(|pair| {
        pair[0].phase() == "resource" && pair[0].detail() == observation.resource_class && pair[1].phase() == "terminal"
    }) {
        return Err("actual terminal resource event absent".into());
    }
    Ok(())
}

fn validate_schedule(segmented: &Report, uninterrupted: &Report) -> Result<(), String> {
    let yielded =
        |report: &Report| report.events.iter().any(|event| event.phase() == "yield" && event.detail() == "out-of-fuel");
    let boundary = |report: &Report| {
        report.events.iter().all(|event| event.segment().is_none())
            && report
                .events
                .iter()
                .any(|event| event.phase() == "boundary" && event.detail() == "no-instruction-execution")
            && matches!(
                &report.outcome,
                Outcome::Failed(crate::continuation::Failure::Denied(_) | crate::continuation::Failure::Cancelled(_))
            )
    };
    if yielded(uninterrupted) || (!yielded(segmented) && !(boundary(segmented) && boundary(uninterrupted))) {
        return Err("actual executed segmentation or deterministic no-execution boundary not observed".into());
    }
    Ok(())
}

pub struct DeniedReport {
    pub name: String,
    pub artifact: String,
    pub profile: String,
    pub evidence: String,
    pub actor: String,
    pub generation: u64,
    pub authority: String,
    pub resource: String,
    pub blockers: Vec<crate::admission::Blocker>,
    pub passed: bool,
}

/// The fixed two-page Mantle memory fixture must fail real admission at one page.
/// Missing evidence, stale authority or unrelated profile failures never pass.
pub fn admission_denial(name: &str, request: crate::admission::Request<'_>) -> Result<DeniedReport, String> {
    if name != "molten-abi-memory-limit" {
        return Err("this fixture requires execution, not admission denial".into());
    }
    let evidence = request.evidence.ok_or("verified external evidence required")?;
    if evidence.fixture_name() != name {
        return Err("verified bundle member does not bind the memory-limit fixture".into());
    }
    let profile = request.profile.ok_or("explicit one-page profile required")?;
    if profile.limits.memory_pages != 1 {
        return Err("memory-limit diagnostic requires exactly one memory page".into());
    }
    let mut report = DeniedReport {
        name: name.into(),
        artifact: request.artifact_ref.into(),
        profile: profile.content_ref()?,
        evidence: evidence.evidence_ref().into(),
        actor: request.actor.into(),
        generation: request.generation,
        authority: request.authority_ref.into(),
        resource: request.resource_ref.into(),
        blockers: Vec::new(),
        passed: false,
    };
    match crate::admission::admit(request) {
        Ok(_) => return Err("memory-limit artifact was unexpectedly admitted".into()),
        Err(blockers) => report.blockers = blockers,
    }
    report.passed = report.blockers
        == vec![crate::admission::Blocker::Module(
            "explicit bounded MVP memory maximum required".into(),
        )];
    debug_assert!(!report.blockers.is_empty());
    debug_assert_eq!(report.name, "molten-abi-memory-limit");
    Ok(report)
}
