pub(super) const EXECUTION_SCHEMA: &str = "molten-spacewasm-fixture-status-v2";
pub(super) const REPLAY_SCHEMA: &str = "molten-spacewasm-fixture-replay-status-v2";

fn scenario(value: &super::fixture::Scenario) -> preserves::IOValue {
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

fn outcome(value: &super::fixture::Outcome) -> preserves::IOValue {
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
        molten_preserves_shell::bool_value(report.passed),
        outcome(&report.outcome),
        molten_preserves_shell::sequence(observation),
        molten_preserves_shell::sequence(events),
        molten_preserves_shell::u64_value(report.host_dispatches as u64),
        molten_preserves_shell::u64_value(report.host_pauses as u64),
        molten_preserves_shell::bool_value(report.cleanup),
        molten_preserves_shell::bool_value(report.stale_generation_observed),
        molten_preserves_shell::sequence(blockers),
        molten_preserves_shell::sequence(diagnostic),
        molten_preserves_shell::bool_value(false),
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
        molten_preserves_shell::bool_value(report.passed),
        molten_preserves_shell::sequence(blockers),
        molten_preserves_shell::sequence(diagnostic),
        molten_preserves_shell::bool_value(false),
        molten_preserves_shell::string("experimental-not-release-evidence"),
    ])
}

pub fn replay_value(replay: &super::fixture::Replay, diagnostic: Option<&str>) -> preserves::IOValue {
    molten_preserves_shell::record(REPLAY_SCHEMA, vec![
        value(&replay.segmented, diagnostic),
        value(&replay.uninterrupted, diagnostic),
        molten_preserves_shell::string(&replay.receipt),
        molten_preserves_shell::bool_value(false),
        molten_preserves_shell::string("experimental-not-release-evidence"),
    ])
}

#[derive(Clone, Copy)]
pub enum Kind {
    Execution,
    AdmissionDenial,
    Replay,
}

pub struct Expected<'a> {
    pub kind: Kind,
    pub receipt: &'a str,
    /// One profile for execution/denial; segmented then uninterrupted for replay.
    pub profiles: &'a [&'a str],
}

pub struct Readback {
    identity: String,
    fixture: String,
    passed: bool,
    value: preserves::IOValue,
}

impl Readback {
    pub fn value(&self) -> &preserves::IOValue {
        &self.value
    }
    pub fn identity(&self) -> &str {
        &self.identity
    }
    // r[impl molten.spacewasm_core.nonclaims]
    pub fn render(&self) -> String {
        format!(
            "SpaceWasm fixture: {}\nProfile: {}\nStatus: {}\nReceipt: {}\n\
             Production evidence: false\nexperimental-not-release-evidence\n\
             Promotion blocker: experimental pilot; promotion requires a later accepted change",
            self.fixture,
            super::profile::ID,
            if self.passed { "passed" } else { "blocked" },
            self.identity
        )
    }
}

/// Bounded, capability-relative canonical readback; identity/profile expectations
/// come from the operator's receipt reference, never from the submitted file.
pub fn readback(
    root: &cap_std::fs::Dir,
    relative: &std::path::Path,
    expected: Expected<'_>,
) -> Result<Readback, String> {
    if relative.as_os_str().is_empty()
        || relative.components().any(|part| !matches!(part, std::path::Component::Normal(_)))
    {
        return Err("status path must be capability-relative without traversal".into());
    }
    const MAX_BYTES: u64 = 1_048_576;
    let file = root.open(relative).map_err(|error| error.to_string())?;
    if file.metadata().map_err(|error| error.to_string())?.len() > MAX_BYTES {
        return Err("status receipt exceeds readback bound".into());
    }
    let mut bounded = std::io::Read::take(file, MAX_BYTES + 1);
    let mut bytes = Vec::new();
    std::io::Read::read_to_end(&mut bounded, &mut bytes).map_err(|error| error.to_string())?;
    if bytes.len() as u64 > MAX_BYTES {
        return Err("status receipt exceeds readback bound".into());
    }
    let value = molten_preserves_shell::parse_canonical_bytes(&bytes).map_err(|error| error.to_string())?;
    let identity = molten_preserves_shell::canonical_hash(&value).map_err(|error| error.to_string())?;
    if identity != expected.receipt {
        return Err("status receipt identity mismatch".into());
    }
    let (fixture, passed) = validate(&value, expected.kind, expected.profiles)?;
    Ok(Readback {
        identity,
        fixture,
        passed,
        value,
    })
}

fn validate(value: &preserves::IOValue, kind: Kind, profiles: &[&str]) -> Result<(String, bool), String> {
    if matches!(kind, Kind::Replay) {
        if profiles.len() != 2 {
            return Err("replay requires both expected profiles".into());
        }
        let fields =
            molten_preserves_shell::simple_record_fields(value, REPLAY_SCHEMA, 5).map_err(|error| error.to_string())?;
        if fields[3].as_boolean() != Some(false)
            || fields[4].as_string().as_deref() != Some("experimental-not-release-evidence")
        {
            return Err("production evidence overclaim".into());
        }
        molten_preserves_shell::required_content_ref_string(&fields[2], "replay receipt")
            .map_err(|error| error.to_string())?;
        let left = validate_leaf(&molten_preserves_shell::value_to_iovalue(&fields[0]), Kind::Execution, profiles[0])?;
        let right = validate_leaf(&molten_preserves_shell::value_to_iovalue(&fields[1]), Kind::Execution, profiles[1])?;
        if left.0 != right.0 {
            return Err("replay fixture identities differ".into());
        }
        return Ok((left.0, left.1 && right.1));
    }
    if profiles.len() != 1 {
        return Err("one expected profile required".into());
    }
    validate_leaf(value, kind, profiles[0])
}

fn validate_leaf(value: &preserves::IOValue, kind: Kind, expected_profile: &str) -> Result<(String, bool), String> {
    let (label, arity, profile_index, passed_index, production_index) = match kind {
        Kind::Execution => (EXECUTION_SCHEMA, 25, 5, 13, 23),
        Kind::AdmissionDenial => ("molten-spacewasm-fixture-admission-status-v1", 15, 4, 10, 13),
        Kind::Replay => return Err("invalid nested replay".into()),
    };
    let fields =
        molten_preserves_shell::simple_record_fields(value, label, arity).map_err(|error| error.to_string())?;
    if fields[0].as_string().as_deref() != Some(super::profile::ID)
        || fields[1].as_string().as_deref() != Some(super::profile::REVISION)
        || fields[profile_index].as_string().as_deref() != Some(expected_profile)
    {
        return Err("status profile or source cohort mismatch".into());
    }
    if fields[production_index].as_boolean() != Some(false)
        || fields[production_index + 1].as_string().as_deref() != Some("experimental-not-release-evidence")
    {
        return Err("production evidence overclaim".into());
    }
    let name =
        molten_preserves_shell::required_string_field(&fields[2], "fixture").map_err(|error| error.to_string())?;
    if !super::fixture::NAMES.contains(&name.as_str()) {
        return Err("unknown fixture identity".into());
    }
    let is_passed = fields[passed_index].as_boolean().ok_or("status outcome must be boolean")?;
    Ok((name, is_passed))
}

#[cfg(test)]
mod tests {
    fn sample() -> super::super::fixture::DeniedReport {
        super::super::fixture::DeniedReport {
            name: "molten-abi-memory-limit".into(),
            artifact: molten_preserves_shell::content_ref_from_bytes(b"artifact"),
            profile: molten_preserves_shell::content_ref_from_bytes(b"profile"),
            evidence: molten_preserves_shell::content_ref_from_bytes(b"evidence"),
            actor: "actor".into(),
            generation: 7,
            authority: molten_preserves_shell::content_ref_from_bytes(b"authority"),
            resource: molten_preserves_shell::content_ref_from_bytes(b"resource"),
            blockers: vec![super::super::admission::Blocker::Module(
                "explicit bounded MVP memory maximum required".into(),
            )],
            passed: true,
        }
    }

    fn root() -> (tempfile::TempDir, cap_std::fs::Dir) {
        let temporary = tempfile::tempdir().unwrap();
        let root = cap_std::fs::Dir::open_ambient_dir(temporary.path(), cap_std::ambient_authority()).unwrap();
        (temporary, root)
    }

    fn store(root: &cap_std::fs::Dir, value: &preserves::IOValue) -> String {
        root.write("receipt", molten_preserves_shell::canonical_bytes(value).unwrap()).unwrap();
        molten_preserves_shell::canonical_hash(value).unwrap()
    }

    #[test]
    fn readback_binds_identity_profile_record_kind_and_canonical_encoding() {
        let (_temporary, root) = root();
        let report = sample();
        let value = super::denial_value(&report, None);
        let identity = store(&root, &value);
        let profiles = [report.profile.as_str()];
        let expected = || super::Expected {
            kind: super::Kind::AdmissionDenial,
            receipt: &identity,
            profiles: &profiles,
        };
        let path = std::path::Path::new("receipt");
        drop(super::readback(&root, path, expected()).unwrap());
        assert!(
            super::readback(&root, path, super::Expected {
                receipt: "wrong",
                ..expected()
            })
            .is_err()
        );
        assert!(
            super::readback(&root, path, super::Expected {
                profiles: &["different"],
                ..expected()
            })
            .is_err()
        );
        assert!(
            super::readback(&root, path, super::Expected {
                kind: super::Kind::Execution,
                ..expected()
            })
            .is_err()
        );
        let mut bytes = molten_preserves_shell::canonical_bytes(&value).unwrap();
        bytes.push(0);
        root.write("receipt", bytes).unwrap();
        assert!(super::readback(&root, path, expected()).is_err());
    }

    // r[verify molten.spacewasm_core.nonclaims]
    #[test]
    fn passing_fixture_readback_reports_promotion_blocker() {
        let (_temporary, root) = root();
        let report = sample();
        let identity = store(&root, &super::denial_value(&report, None));
        let readback = super::readback(&root, std::path::Path::new("receipt"), super::Expected {
            kind: super::Kind::AdmissionDenial,
            receipt: &identity,
            profiles: &[&report.profile],
        })
        .unwrap();
        let display = readback.render();
        assert!(display.lines().any(|line| line == "Profile: spacewasm-core-mvp-pilot"));
        assert!(display.lines().any(|line| line == "Status: passed"));
        assert!(display.lines().any(|line| line == "Production evidence: false"));
        assert!(display.lines().any(|line| line.starts_with("Promotion blocker: ")));
    }

    #[test]
    fn matching_receipt_hash_cannot_authorize_production_overclaim() {
        let (_temporary, root) = root();
        let report = sample();
        let value = super::denial_value(&report, None);
        let mut fields: Vec<_> =
            molten_preserves_shell::simple_record_fields(&value, "molten-spacewasm-fixture-admission-status-v1", 15)
                .unwrap()
                .fields_iter()
                .map(molten_preserves_shell::value_to_iovalue)
                .collect();
        fields[13] = molten_preserves_shell::bool_value(true);
        let overclaim = molten_preserves_shell::record("molten-spacewasm-fixture-admission-status-v1", fields);
        let identity = store(&root, &overclaim);
        assert!(
            super::readback(&root, std::path::Path::new("receipt"), super::Expected {
                kind: super::Kind::AdmissionDenial,
                receipt: &identity,
                profiles: &[&report.profile],
            })
            .is_err()
        );
    }

    #[test]
    fn readback_refuses_ambient_paths_and_oversized_receipts() {
        let (temporary, root) = root();
        let report = sample();
        let profiles = [report.profile.as_str()];
        let identity = store(&root, &super::denial_value(&report, None));
        root.create_dir("inside").unwrap();
        let child = root.open_dir("inside").unwrap();
        let expected = || super::Expected {
            kind: super::Kind::AdmissionDenial,
            receipt: &identity,
            profiles: &profiles,
        };
        for path in [std::path::PathBuf::from("../receipt"), temporary.path().join("receipt")] {
            assert!(super::readback(&child, &path, expected()).is_err());
        }
        let diagnostic = "x".repeat(1_048_576);
        let oversized = super::denial_value(&report, Some(&diagnostic));
        let oversized_ref = store(&root, &oversized);
        assert!(
            super::readback(&root, std::path::Path::new("receipt"), super::Expected {
                receipt: &oversized_ref,
                ..expected()
            })
            .is_err()
        );
    }

    #[test]
    fn terminal_outcome_preserves_failure_phase_reason_and_cancel_schedule() {
        let failures = [
            super::super::continuation::Failure::Trap("same".into()),
            super::super::continuation::Failure::Uncertain("same".into()),
            super::super::continuation::Failure::Cancelled("same".into()),
            super::super::continuation::Failure::Denied("same".into()),
        ];
        let values: Vec<_> = failures
            .iter()
            .map(|failure| {
                let value = super::outcome(&super::super::fixture::Outcome::Failed(failure.clone()));
                let packed = molten_preserves_shell::canonical_bytes(&value).unwrap();
                assert_eq!(molten_preserves_shell::parse_canonical_bytes(&packed).unwrap(), value);
                let fields = molten_preserves_shell::simple_record_fields(&value, "failed", 1).unwrap();
                assert_eq!(molten_preserves_shell::value_to_iovalue(&fields[0]), failure.value());
                value
            })
            .collect();
        for (index, left) in values.iter().enumerate() {
            for right in &values[index + 1..] {
                assert_ne!(left, right);
            }
        }
        assert_ne!(
            super::outcome(&super::super::fixture::Outcome::ProofFailed(super::super::continuation::Failure::Proof(
                "missing state".into()
            ))),
            values[0]
        );
        let cancel = |after_segments| {
            super::scenario(&super::super::fixture::Scenario::Cancel {
                after_segments,
                reason: "operator request".into(),
            })
        };
        assert_ne!(cancel(0), cancel(1));
        let absent = super::super::receipt::Output::Absent.value();
        let rejected = super::super::receipt::Output::Rejected {
            bytes: vec![0xff],
            issue: "canonical-validation-failed".into(),
        }
        .value();
        let canonical = super::super::receipt::Output::Canonical(
            molten_preserves_shell::canonical_bytes(&molten_preserves_shell::bool_value(false)).unwrap(),
        )
        .value();
        assert_ne!(absent, rejected);
        assert_ne!(canonical, rejected);
        assert_ne!(canonical, absent);
    }
}
