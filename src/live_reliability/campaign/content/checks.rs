//! What a bundled run must contain: its campaign summary, the campaign selection the summary binds
//! by digest, and the retained content of exactly that selection's scenario, re-judged by the
//! verifiers that judged the live run and authenticated against the environment declaration's
//! keys. A workload run's retained `live-reliability/` tree and `import-inputs/` re-run intake and
//! import, and every member's signed readiness proof must verify under its declared probe key; a
//! replay, membership-probe or runbook transcript re-runs its validator against its selection,
//! and a replay's signed requests must verify under the declared controller client key; a soak
//! re-judges its samples against its selected bounds. The run must be valid, of a kind its class
//! admits, and selected for the bundle's run, environment, binding and declared cohort. A summary
//! alone is metadata, never evidence.

type Input = super::super::bundle::Input;
type Issue = super::super::bundle::Issue;
type Declaration = super::super::bundle::Declaration;
type RunKind = super::super::classes::RunKind;
type Admitted = super::super::config::Admitted;

/// Retained files keyed by their path relative to the run directory `<run_id>/`.
pub type Retained = std::collections::BTreeMap<String, Vec<u8>>;

/// The run directory's campaign summary, as `molten reliability campaign` writes it.
pub const SUMMARY_FILE: &str = "summary.json";
/// The admitted campaign selection the run retains; its summary names its digest `selection_ref`.
pub const SELECTION_FILE: &str = "selection.json";
/// The only classification a summary of admissible evidence carries.
pub const BOUNDED_LIVE_VALID: &str = "bounded-live-valid";

#[derive(serde::Deserialize)]
struct Probe {
    schema: Option<String>,
}

#[derive(serde::Deserialize)]
struct Summary {
    run_id: String,
    environment: String,
    aspen_rev: String,
    mode: String,
    production_admission: String,
    source_binding_ref: String,
}

/// The run-level fields that qualify a run and bind its selection.
#[derive(serde::Deserialize)]
struct RunSummary {
    scenario: Option<String>,
    classification: String,
    selection_ref: Option<String>,
}

/// A retained campaign summary, wherever it is listed, must be a live, denied run of this rev,
/// environment, binding and entry.
// r[impl molten.fabric_consistency.production_evidence_binding]
pub(in super::super) fn check_summary(input: &Input, run_id: &str, bytes: &[u8]) -> Result<(), Issue> {
    if !is_summary(bytes) {
        return Ok(());
    }
    let summary: Summary = serde_json::from_slice(bytes).map_err(|_| Issue::Summary)?;
    super::super::bundle::first_failed([
        (summary.mode == "live", Issue::SummaryMode),
        (summary.production_admission == super::super::DENIAL_MODE, Issue::SummaryAdmission),
        (summary.aspen_rev == input.aspen_rev, Issue::SummaryRev),
        (summary.environment == input.environment, Issue::SummaryEnvironment),
        (summary.run_id == run_id, Issue::SummaryRun),
        (summary.source_binding_ref == input.binding_ref, Issue::SummaryBinding),
    ])
}

/// Re-judges one run from the retained files its scenario's judge needs and returns its kind,
/// which `input.class` must admit. The kind comes from the selection the summary binds, never from
/// the summary alone, and the run may retain no other scenario's artifacts.
// r[impl molten.fabric_consistency.production_evidence_content]
// r[impl molten.fabric_consistency.production_evidence_classes]
pub(in super::super) fn check(
    input: &Input,
    declaration: &Declaration,
    mut artifacts: Artifacts<'_, '_>,
) -> Result<RunKind, Issue> {
    let summary = artifacts.file(SUMMARY_FILE)?.filter(|bytes| is_summary(bytes)).ok_or(Issue::NoSummary)?;
    let summary: RunSummary = serde_json::from_slice(&summary).map_err(|_| Issue::Summary)?;
    if summary.classification != BOUNDED_LIVE_VALID {
        return Err(Issue::SummaryClassification);
    }
    let admitted = selected(&mut artifacts, summary.selection_ref.as_deref())?;
    let run_id = artifacts.run_id();
    let run = Run {
        input,
        declaration,
        run_id,
        admitted: &admitted,
    };
    run.bind()?;
    let family = Family::of(&admitted.config.scenario);
    if summary.scenario.as_deref() != Some(family.name()) {
        return Err(Issue::SummaryScenario);
    }
    if artifacts.paths().any(|path| family.is_foreign(path)) {
        return Err(Issue::ScenarioConflict);
    }
    let kind = match family {
        Family::Workload => workload::check(&run, artifacts.load(workload::is_judged)?)?,
        Family::Replay => transcripts::check(&run, &artifacts.load(|path| path == transcripts::FILE)?)?,
        Family::Membership => transcripts::membership(&run, &artifacts.load(|path| path == transcripts::MEMBERSHIP)?)?,
        Family::Runbook => transcripts::runbook(&run, &artifacts.load(|path| path == transcripts::RUNBOOK)?)?,
        Family::Soak => transcripts::soak(&run, &artifacts.load(|path| path == transcripts::SOAK)?)?,
    };
    if !super::super::classes::admissible(&input.class).contains(&kind) {
        return Err(Issue::RunKind);
    }
    debug_assert_eq!(summary.classification, BOUNDED_LIVE_VALID);
    debug_assert!(super::super::classes::admissible(&input.class).contains(&kind));
    Ok(kind)
}

/// The retained selection, which must be the one the summary binds by digest and must admit.
fn selected(artifacts: &mut Artifacts<'_, '_>, selection_ref: Option<&str>) -> Result<Admitted, Issue> {
    let bytes = artifacts.file(SELECTION_FILE)?.ok_or(Issue::RunContent)?;
    if selection_ref != Some(super::super::digest(&bytes).as_str()) {
        return Err(Issue::Selection);
    }
    let selection = serde_json::from_slice(&bytes).map_err(|_| Issue::Selection)?;
    super::super::config::admit(selection).map_err(|_| Issue::Selection)
}

/// One scenario family: the files only it retains and the summary name it reports.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[octet::sealed_enum]
enum Family {
    Workload,
    Replay,
    Membership,
    Runbook,
    Soak,
}

const FAMILIES: [Family; 5] = [
    Family::Workload,
    Family::Replay,
    Family::Membership,
    Family::Runbook,
    Family::Soak,
];

impl Family {
    fn of(scenario: &super::super::config::Scenario) -> Self {
        match scenario {
            super::super::config::Scenario::Workload { .. } => Self::Workload,
            super::super::config::Scenario::StaleEpochReplay { .. } => Self::Replay,
            super::super::config::Scenario::MembershipProbes { .. } => Self::Membership,
            super::super::config::Scenario::OperatorRecovery { .. } => Self::Runbook,
            super::super::config::Scenario::ResourceSoak { .. } => Self::Soak,
        }
    }

    /// The `scenario` the campaign summary states.
    const fn name(self) -> &'static str {
        match self {
            Self::Workload => "workload",
            Self::Replay => "stale-epoch-replay",
            Self::Membership => "membership-probes",
            Self::Runbook => "operator-recovery",
            Self::Soak => "resource-soak",
        }
    }

    /// Path prefixes of the files only this family's campaigns retain.
    const fn files(self) -> &'static [&'static str] {
        match self {
            Self::Workload => &[
                "live-reliability/",
                "import-inputs/fault.json",
                "expected.json",
                "observed.json",
                "receipt.preserves",
                "import-work/",
                "ledger/",
            ],
            Self::Replay => &[transcripts::FILE],
            Self::Membership => &[transcripts::MEMBERSHIP],
            Self::Runbook => &[transcripts::RUNBOOK],
            Self::Soak => &[transcripts::SOAK],
        }
    }

    /// Whether `path` is a file another family's campaign retains.
    fn is_foreign(self, path: &str) -> bool {
        FAMILIES
            .into_iter()
            .filter(|family| *family != self)
            .any(|family| family.files().iter().any(|prefix| path.starts_with(prefix)))
    }
}

/// The bundle header, the declaration, and the selection a run's content is judged against.
struct Run<'a> {
    input: &'a Input,
    declaration: &'a Declaration,
    run_id: &'a str,
    admitted: &'a Admitted,
}

impl Run<'_> {
    /// The run id its content states must be the bundle entry's.
    fn identity(&self, stated: &str) -> Result<(), Issue> {
        if stated == self.run_id {
            Ok(())
        } else {
            Err(Issue::RunIdentity)
        }
    }

    /// The selection ran this entry, on the bundle's rev, environment and binding, over exactly
    /// the declared members at their declared endpoints.
    fn bind(&self) -> Result<(), Issue> {
        let config = &self.admitted.config;
        self.identity(&config.run_id)?;
        let selected: std::collections::BTreeSet<(&str, String)> =
            config.hosts.iter().map(|host| (host.node.as_str(), host.endpoint.clone())).collect();
        let declared: std::collections::BTreeSet<(&str, String)> =
            self.declaration.hosts.iter().map(|host| (host.node_id.as_str(), host.endpoint())).collect();
        super::super::bundle::first_failed([
            (config.environment == self.input.environment, Issue::RunEnvironment),
            (config.source_binding_ref == self.input.binding_ref, Issue::RunBinding),
            (config.aspen_rev == self.input.aspen_rev, Issue::Selection),
            (selected == declared, Issue::Cohort),
        ])
    }

    fn config(&self) -> &super::super::config::Selection {
        &self.admitted.config
    }

    /// The declared members' public endpoints, which the selection serves exactly.
    fn endpoints(&self) -> std::collections::BTreeSet<String> {
        self.declaration
            .hosts
            .iter()
            .map(crate::fabric_consistency::raft::source::DeclaredHost::endpoint)
            .collect()
    }
}

fn is_summary(bytes: &[u8]) -> bool {
    serde_json::from_slice::<Probe>(bytes)
        .is_ok_and(|probe| probe.schema.as_deref() == Some(super::super::SUMMARY_SCHEMA))
}

/// One retained JSON document: absent is missing content, unparsable is malformed content.
fn parsed<T: serde::de::DeserializeOwned>(retained: &Retained, name: &str) -> Result<T, Issue> {
    let bytes = retained.get(name).ok_or(Issue::RunContent)?;
    serde_json::from_slice(bytes).map_err(|_| Issue::RunMalformed)
}

/// A run's listed artifacts, re-read on demand within its bound.
pub(in super::super) type Artifacts<'a, 'r> = super::super::bundle::artifacts::Listed<'a, 'r>;

mod transcripts;

mod workload;
