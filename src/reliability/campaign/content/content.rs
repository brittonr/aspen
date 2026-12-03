//! What a bundled run must contain: its campaign summary and the retained content that summary
//! stands for, re-judged by the verifiers that judged the live run. A workload run's retained
//! `live-reliability/` tree and `import-inputs/` re-run intake and import; a replay, membership
//! probe or runbook transcript re-runs its validator; a soak re-judges its samples against its
//! declared bounds. The run must be valid, of a kind its class admits, and (where its content
//! carries them) on the bundle's environment and startup source binding. A summary alone is
//! metadata, never evidence.

type Input = super::bundle::Input;
type Issue = super::bundle::Issue;
type RunKind = super::classes::RunKind;

/// One run's retained files, keyed by their path relative to the run directory `<run_id>/`.
pub type Retained = std::collections::BTreeMap<String, Vec<u8>>;

/// The run directory's campaign summary, as `molten reliability campaign` writes it.
pub const SUMMARY_FILE: &str = "summary.json";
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

/// The run-level fields that select and qualify a run's content.
#[derive(serde::Deserialize)]
struct RunSummary {
    scenario: Option<String>,
    classification: String,
}

/// A retained campaign summary, wherever it is listed, must be a live, denied run of this rev,
/// environment, binding and entry.
// r[impl molten.fabric_consistency.production_evidence_binding]
pub(super) fn check_summary(input: &Input, run_id: &str, bytes: &[u8]) -> Result<(), Issue> {
    if !is_summary(bytes) {
        return Ok(());
    }
    let summary: Summary = serde_json::from_slice(bytes).map_err(|_| Issue::Summary)?;
    super::bundle::first_failed([
        (summary.mode == "live", Issue::SummaryMode),
        (summary.production_admission == super::DENIAL_MODE, Issue::SummaryAdmission),
        (summary.aspen_rev == input.aspen_rev, Issue::SummaryRev),
        (summary.environment == input.environment, Issue::SummaryEnvironment),
        (summary.run_id == run_id, Issue::SummaryRun),
        (summary.source_binding_ref == input.binding_ref, Issue::SummaryBinding),
    ])
}

/// Re-judges one run from its retained files and returns its kind, which `input.class` must admit.
/// The summary's own fields were already checked against the bundle by [`check_summary`].
// r[impl molten.fabric_consistency.production_evidence_content]
// r[impl molten.fabric_consistency.production_evidence_classes]
pub(super) fn check(input: &Input, run_id: &str, mut retained: Retained) -> Result<RunKind, Issue> {
    let summary = retained.remove(SUMMARY_FILE).filter(|bytes| is_summary(bytes)).ok_or(Issue::NoSummary)?;
    let summary: RunSummary = serde_json::from_slice(&summary).map_err(|_| Issue::Summary)?;
    if summary.classification != BOUNDED_LIVE_VALID {
        return Err(Issue::SummaryClassification);
    }
    let run = Run { input, run_id };
    let kind = match summary.scenario.as_deref() {
        Some("workload") => workload::check(&run, retained)?,
        Some("stale-epoch-replay") => transcripts::replay(&run, &retained)?,
        Some("membership-probes") => transcripts::membership(&run, &retained)?,
        Some("operator-recovery") => transcripts::runbook(&run, &retained)?,
        Some("resource-soak") => transcripts::soak(&run, &retained)?,
        _ => return Err(Issue::SummaryScenario),
    };
    if !super::classes::admissible(&input.class).contains(&kind) {
        return Err(Issue::RunKind);
    }
    Ok(kind)
}

/// The bundle header and the entry a run's content is judged for.
struct Run<'a> {
    input: &'a Input,
    run_id: &'a str,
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
}

fn is_summary(bytes: &[u8]) -> bool {
    serde_json::from_slice::<Probe>(bytes).is_ok_and(|probe| probe.schema.as_deref() == Some(super::SUMMARY_SCHEMA))
}

/// One retained JSON document: absent is missing content, unparsable is malformed content.
fn parsed<T: serde::de::DeserializeOwned>(retained: &Retained, name: &str) -> Result<T, Issue> {
    let bytes = retained.get(name).ok_or(Issue::RunContent)?;
    serde_json::from_slice(bytes).map_err(|_| Issue::RunMalformed)
}

#[path = "contenttranscripts.rs"]
mod transcripts;

#[path = "contentworkload.rs"]
mod workload;
