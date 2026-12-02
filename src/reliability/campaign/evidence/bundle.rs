//! Evidence bundle `molten.production-evidence-bundle.v1`: live cohort runs on one startup source
//! binding, bound to one class by BLAKE3 over canonical Preserves. Evidence, never admission.

use molten_coordination_core::registry::CONSENSUS_ENVIRONMENT_MODEL;
use molten_coordination_core::registry::CONSENSUS_ENVIRONMENT_PRODUCTION;
use molten_coordination_core::registry::PRODUCTION_EVIDENCE_CLASSES;

pub const SCHEMA: &str = "molten.production-evidence-bundle.v1";
pub const INPUT_SCHEMA: &str = "molten.production-evidence-bundle-input.v1";
pub const MAX_ENTRIES: usize = 64;
pub const MAX_ARTIFACTS: usize = 64;
pub const MAX_ARTIFACT_BYTES: u64 = 64 * 1024 * 1024;
pub const MAX_PATH_BYTES: usize = 256;
pub const MAX_NAME_BYTES: usize = 128;

/// One bundle document: the operator request lists [`Locator`]s, the bundle digested [`Artifact`]s.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Document<A> {
    pub schema: String,
    pub class: String,
    pub environment: String,
    pub aspen_rev: String,
    pub binding_ref: String,
    pub entries: Vec<Run<A>>,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Run<A> {
    pub run_id: String,
    pub artifacts: Vec<A>,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Locator {
    pub role: String,
    pub path: String,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Artifact {
    pub role: String,
    pub path: String,
    pub blake3: String,
}

/// Operator-authored request `molten.production-evidence-bundle-input.v1`.
pub type Input = Document<Locator>;
/// Digested bundle `molten.production-evidence-bundle.v1`.
pub type Digested = Document<Artifact>;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Assembled {
    pub bundle: Digested,
    pub evidence_ref: String,
}

/// Declares `Issue` and its stable kebab-case `as_str` names from one list.
macro_rules! issues {
    ($($variant:ident => $name:literal),* $(,)?) => {
        #[derive(Debug, Clone, Copy, PartialEq, Eq)]
        pub enum Issue {
            $($variant,)*
        }

        impl Issue {
            pub const fn as_str(self) -> &'static str {
                match self {
                    $(Self::$variant => $name,)*
                }
            }
        }
    };
}

issues! {
    Schema => "schema", Class => "class", Environment => "environment", AspenRev => "aspen-rev",
    BindingRef => "binding-ref", Entries => "entries", RunId => "run-id", DuplicateRun => "duplicate-run",
    Artifacts => "artifacts", Role => "role", Path => "path", DuplicateArtifact => "duplicate-artifact",
    Order => "order", ArtifactBytes => "artifact-bytes", Read => "read", Digest => "digest",
    Summary => "summary", SummaryMode => "summary-mode", SummaryAdmission => "summary-admission",
    SummaryRev => "summary-rev", SummaryEnvironment => "summary-environment", SummaryRun => "summary-run",
    SummaryBinding => "summary-binding", Encoding => "encoding",
}

impl core::fmt::Display for Issue {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        formatter.write_str(self.as_str())
    }
}

impl core::error::Error for Issue {}

/// Reads artifact bytes by validated relative path; the shell owns the root and the byte bound.
pub type Reader<'a> = dyn FnMut(&str) -> Result<Vec<u8>, Issue> + 'a;

/// Digests every listed artifact, sorts entries by run and artifacts by (role, path), and binds the
/// canonical evidence ref.
// r[impl molten.testing.live_reliability_campaign_non_claims]
pub fn assemble(input: &Input, read: &mut Reader<'_>) -> Result<Assembled, Issue> {
    validate_header(input)?;
    bounded_count(input.entries.len(), MAX_ENTRIES, Issue::Entries)?;
    let mut entries = Vec::with_capacity(input.entries.len());
    for entry in &input.entries {
        entries.push(digest_entry(input, entry, read)?);
    }
    entries.sort_by(|left, right| left.run_id.cmp(&right.run_id));
    strictly_ordered(entries.iter().map(|entry| &entry.run_id), Issue::DuplicateRun)?;
    let bundle = input.with(SCHEMA, entries);
    let evidence_ref = canonical(&bundle)?;
    Ok(Assembled { bundle, evidence_ref })
}

/// Requires canonical order, then re-assembles from the listed paths: every validation re-runs and
/// every digest is recomputed, so any byte or field drift is refused.
// r[impl molten.testing.live_reliability_campaign_non_claims]
pub fn verify(bundle: &Digested, read: &mut Reader<'_>) -> Result<String, Issue> {
    if bundle.schema != SCHEMA {
        return Err(Issue::Schema);
    }
    strictly_ordered(bundle.entries.iter().map(|entry| &entry.run_id), Issue::DuplicateRun)?;
    for entry in &bundle.entries {
        strictly_ordered(
            entry.artifacts.iter().map(|artifact| (&artifact.role, &artifact.path)),
            Issue::DuplicateArtifact,
        )?;
    }
    let assembled = assemble(&requested(bundle), read)?;
    if assembled.bundle != *bundle {
        return Err(Issue::Digest);
    }
    Ok(assembled.evidence_ref)
}

/// The input that lists exactly `bundle`'s header, runs and artifact locators.
fn requested(bundle: &Digested) -> Input {
    let locator = |artifact: &Artifact| Locator {
        role: artifact.role.clone(),
        path: artifact.path.clone(),
    };
    let entries = bundle.entries.iter().map(|entry| Run {
        run_id: entry.run_id.clone(),
        artifacts: entry.artifacts.iter().map(locator).collect(),
    });
    bundle.with(INPUT_SCHEMA, entries.collect())
}

impl<A> Document<A> {
    /// The same header under `schema` with other entries.
    fn with<B>(&self, schema: &str, entries: Vec<Run<B>>) -> Document<B> {
        Document {
            schema: schema.to_owned(),
            class: self.class.clone(),
            environment: self.environment.clone(),
            aspen_rev: self.aspen_rev.clone(),
            binding_ref: self.binding_ref.clone(),
            entries,
        }
    }
}

/// Whether an artifact of `len` bytes fits the per-artifact bound.
pub const fn artifact_len_admitted(len: u64) -> bool {
    len <= MAX_ARTIFACT_BYTES
}

/// Relative, normalized, separator-only-`/` paths, so no host-specific location enters evidence.
pub fn path_admitted(path: &str) -> bool {
    !path.is_empty()
        && path.len() <= MAX_PATH_BYTES
        && !path.contains('\\')
        && !path.chars().any(char::is_control)
        && path.split('/').all(|component| !matches!(component, "" | "." | ".."))
}

fn validate_header(input: &Input) -> Result<(), Issue> {
    let checks = [
        (input.schema == INPUT_SCHEMA, Issue::Schema),
        (PRODUCTION_EVIDENCE_CLASSES.contains(&input.class.as_str()), Issue::Class),
        (environment_admitted(&input.environment), Issue::Environment),
        (revision_admitted(&input.aspen_rev), Issue::AspenRev),
        (crate::live_reliability::profile::is_ref(&input.binding_ref), Issue::BindingRef),
    ];
    first_failed(checks)
}

fn first_failed<const N: usize>(checks: [(bool, Issue); N]) -> Result<(), Issue> {
    checks.into_iter().find(|(held, _)| !held).map_or(Ok(()), |(_, issue)| Err(issue))
}

fn environment_admitted(environment: &str) -> bool {
    let is_reserved = [CONSENSUS_ENVIRONMENT_PRODUCTION, CONSENSUS_ENVIRONMENT_MODEL].contains(&environment);
    let is_charset = environment.bytes().all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-');
    (1..=MAX_NAME_BYTES).contains(&environment.len()) && is_charset && !is_reserved
}

fn revision_admitted(revision: &str) -> bool {
    revision.len() == 40 && revision.bytes().all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
}

fn name_admitted(name: &str) -> bool {
    let is_charset = name.bytes().all(|byte| byte.is_ascii_alphanumeric() || b"-._:".contains(&byte));
    (1..=MAX_NAME_BYTES).contains(&name.len()) && is_charset
}

fn bounded_count(count: usize, max: usize, issue: Issue) -> Result<(), Issue> {
    if (1..=max).contains(&count) { Ok(()) } else { Err(issue) }
}

/// Strictly increasing keys: an equal neighbour is a duplicate, a decreasing one is out of order.
fn strictly_ordered<T: Ord>(keys: impl Iterator<Item = T>, duplicate: Issue) -> Result<(), Issue> {
    let mut previous: Option<T> = None;
    for key in keys {
        match previous.as_ref().map(|last| last.cmp(&key)) {
            Some(core::cmp::Ordering::Equal) => return Err(duplicate),
            Some(core::cmp::Ordering::Greater) => return Err(Issue::Order),
            _ => previous = Some(key),
        }
    }
    Ok(())
}

fn digest_entry(input: &Input, entry: &Run<Locator>, read: &mut Reader<'_>) -> Result<Run<Artifact>, Issue> {
    if !name_admitted(&entry.run_id) {
        return Err(Issue::RunId);
    }
    bounded_count(entry.artifacts.len(), MAX_ARTIFACTS, Issue::Artifacts)?;
    let mut artifacts = Vec::with_capacity(entry.artifacts.len());
    for locator in &entry.artifacts {
        artifacts.push(digest_artifact(input, &entry.run_id, locator, read)?);
    }
    artifacts.sort_by(|left, right| (&left.role, &left.path).cmp(&(&right.role, &right.path)));
    strictly_ordered(artifacts.iter().map(|artifact| (&artifact.role, &artifact.path)), Issue::DuplicateArtifact)?;
    Ok(Run {
        run_id: entry.run_id.clone(),
        artifacts,
    })
}

fn digest_artifact(input: &Input, run_id: &str, locator: &Locator, read: &mut Reader<'_>) -> Result<Artifact, Issue> {
    if !name_admitted(&locator.role) {
        return Err(Issue::Role);
    }
    if !path_admitted(&locator.path) {
        return Err(Issue::Path);
    }
    let bytes = read(&locator.path)?;
    if !artifact_len_admitted(bytes.len() as u64) {
        return Err(Issue::ArtifactBytes);
    }
    check_summary(input, run_id, &bytes)?;
    let blake3 = format!("blake3:{}", blake3::hash(&bytes).to_hex());
    Ok(Artifact {
        role: locator.role.clone(),
        path: locator.path.clone(),
        blake3,
    })
}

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

/// A retained campaign summary must be a live, denied run of this rev, environment, binding, entry.
// r[impl molten.fabric_consistency.production_evidence_binding]
fn check_summary(input: &Input, run_id: &str, bytes: &[u8]) -> Result<(), Issue> {
    let is_summary = serde_json::from_slice::<Probe>(bytes)
        .is_ok_and(|probe| probe.schema.as_deref() == Some(super::SUMMARY_SCHEMA));
    if !is_summary {
        return Ok(());
    }
    let summary: Summary = serde_json::from_slice(bytes).map_err(|_| Issue::Summary)?;
    first_failed([
        (summary.mode == "live", Issue::SummaryMode),
        (summary.production_admission == super::DENIAL_MODE, Issue::SummaryAdmission),
        (summary.aspen_rev == input.aspen_rev, Issue::SummaryRev),
        (summary.environment == input.environment, Issue::SummaryEnvironment),
        (summary.run_id == run_id, Issue::SummaryRun),
        (summary.source_binding_ref == input.binding_ref, Issue::SummaryBinding),
    ])
}

fn canonical(bundle: &Digested) -> Result<String, Issue> {
    crate::live_reliability::profile::canonical_ref(bundle).map_err(|_| Issue::Encoding)
}
