#[cfg(test)]
mod tests;
mod verify;

pub use self::verify::Expected;
pub use self::verify::Kind;
pub use self::verify::Readback;
pub use self::verify::readback;

pub(super) const EXECUTION_SCHEMA: &str = "molten-spacewasm-fixture-status-v2";
pub(super) const REPLAY_SCHEMA: &str = "molten-spacewasm-fixture-replay-status-v2";

pub(super) fn scenario(value: &super::fixture::Scenario) -> preserves::IOValue {
    let (tag, fields) = match value {
        super::fixture::Scenario::Standard => ("standard", Vec::new()),
        super::fixture::Scenario::StaleGeneration => ("stale-generation", Vec::new()),
        super::fixture::Scenario::HostPause => ("host-pause", Vec::new()),
        super::fixture::Scenario::HostTrap { reason } => ("host-trap", vec![molten_preserves_shell::string(reason)]),
        super::fixture::Scenario::HostUncertain { reason } => {
            ("host-uncertain", vec![molten_preserves_shell::string(reason)])
        }
        super::fixture::Scenario::Cancel { after_segments, reason } => ("cancel", vec![
            molten_preserves_shell::u64_value(*after_segments as u64),
            molten_preserves_shell::string(reason),
        ]),
    };
    molten_preserves_shell::record(tag, fields)
}

pub(super) fn outcome(value: &super::fixture::Outcome) -> preserves::IOValue {
    match value {
        super::fixture::Outcome::Finished => molten_preserves_shell::record("finished", Vec::new()),
        super::fixture::Outcome::ScheduleExhausted => molten_preserves_shell::record("schedule-exhausted", Vec::new()),
        super::fixture::Outcome::Failed(error) => molten_preserves_shell::record("failed", vec![error.value()]),
        super::fixture::Outcome::ProofFailed(error) => {
            molten_preserves_shell::record("proof-failed", vec![error.value()])
        }
    }
}

fn blocker(value: &super::admission::Blocker) -> preserves::IOValue {
    let (tag, detail) = match value {
        super::admission::Blocker::ProfileAbsent => ("profile-absent", None),
        super::admission::Blocker::EngineMismatch => ("engine-mismatch", None),
        super::admission::Blocker::Profile(reason) => ("profile", Some(reason)),
        super::admission::Blocker::ArtifactMismatch => ("artifact-mismatch", None),
        super::admission::Blocker::Module(reason) => ("module", Some(reason)),
        super::admission::Blocker::StaleAuthority => ("stale-authority", None),
        super::admission::Blocker::StaleResources => ("stale-resources", None),
        super::admission::Blocker::HostcallDenied(name) => ("hostcall-denied", Some(name)),
        super::admission::Blocker::MissingEvidence => ("missing-evidence", None),
        super::admission::Blocker::EvidenceArtifactMismatch => ("evidence-artifact-mismatch", None),
    };
    molten_preserves_shell::record(
        tag,
        detail.map(|value| vec![molten_preserves_shell::string(value)]).unwrap_or_default(),
    )
}

/// A diagnostic reference never upgrades consumer-owned observations to release evidence.
pub fn value(report: &super::fixture::Report, diagnostic: Option<&str>) -> preserves::IOValue {
    let observation = report.observation.as_ref().map(|value| vec![value.value()]).unwrap_or_default();
    let events = report.events.iter().map(|event| event.value()).collect();
    let blockers = report.blockers.iter().map(molten_preserves_shell::string).collect();
    let diagnostic = diagnostic.map(|value| vec![molten_preserves_shell::string(value)]).unwrap_or_default();
    molten_preserves_shell::record(EXECUTION_SCHEMA, vec![
        molten_preserves_shell::string(super::profile::ID),
        molten_preserves_shell::string(super::profile::REVISION),
        molten_preserves_shell::string(&report.name),
        scenario(&report.scenario),
        molten_preserves_shell::string(&report.binding.artifact),
        molten_preserves_shell::string(&report.binding.profile),
        molten_preserves_shell::string(&report.evidence),
        molten_preserves_shell::string(&report.binding.actor),
        molten_preserves_shell::u64_value(report.binding.generation),
        molten_preserves_shell::string(&report.binding.input),
        molten_preserves_shell::string(&report.binding.authority),
        molten_preserves_shell::string(&report.binding.resource),
        molten_preserves_shell::string(&report.binding.effects),
        molten_preserves_shell::bool_value(molten_preserves_shell::BooleanAtom::from(report.passed)),
        outcome(&report.outcome),
        molten_preserves_shell::sequence(observation),
        molten_preserves_shell::sequence(events),
        molten_preserves_shell::u64_value(report.host_dispatches as u64),
        molten_preserves_shell::u64_value(report.host_pauses as u64),
        molten_preserves_shell::bool_value(molten_preserves_shell::BooleanAtom::from(report.cleanup)),
        molten_preserves_shell::bool_value(molten_preserves_shell::BooleanAtom::from(report.stale_generation_observed)),
        molten_preserves_shell::sequence(blockers),
        molten_preserves_shell::sequence(diagnostic),
        molten_preserves_shell::false_value(),
        molten_preserves_shell::string("experimental-not-release-evidence"),
    ])
}

pub fn identity(report: &super::fixture::Report, diagnostic: Option<&str>) -> Result<String, String> {
    molten_preserves_shell::canonical_hash(&value(report, diagnostic)).map_err(|error| error.to_string())
}

pub fn denial_value(report: &super::fixture::DeniedReport, diagnostic: Option<&str>) -> preserves::IOValue {
    let blockers = report.blockers.iter().map(blocker).collect();
    let diagnostic = diagnostic.map(|value| vec![molten_preserves_shell::string(value)]).unwrap_or_default();
    molten_preserves_shell::record("molten-spacewasm-fixture-admission-status-v1", vec![
        molten_preserves_shell::string(super::profile::ID),
        molten_preserves_shell::string(super::profile::REVISION),
        molten_preserves_shell::string(&report.name),
        molten_preserves_shell::string(&report.artifact),
        molten_preserves_shell::string(&report.profile),
        molten_preserves_shell::string(&report.evidence),
        molten_preserves_shell::string(&report.actor),
        molten_preserves_shell::u64_value(report.generation),
        molten_preserves_shell::string(&report.authority),
        molten_preserves_shell::string(&report.resource),
        molten_preserves_shell::bool_value(molten_preserves_shell::BooleanAtom::from(report.passed)),
        molten_preserves_shell::sequence(blockers),
        molten_preserves_shell::sequence(diagnostic),
        molten_preserves_shell::false_value(),
        molten_preserves_shell::string("experimental-not-release-evidence"),
    ])
}

pub fn replay_value(replay: &super::fixture::Replay, diagnostic: Option<&str>) -> preserves::IOValue {
    molten_preserves_shell::record(REPLAY_SCHEMA, vec![
        value(&replay.segmented, diagnostic),
        value(&replay.uninterrupted, diagnostic),
        molten_preserves_shell::string(&replay.receipt),
        molten_preserves_shell::false_value(),
        molten_preserves_shell::string("experimental-not-release-evidence"),
    ])
}
