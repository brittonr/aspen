//! Evidence bundle `molten.production-evidence-bundle.v1`: live cohort runs on one startup source
//! binding, bound to one class by BLAKE3 over canonical Preserves, each run re-judged from its
//! retained content ([`super::content`]) and authenticated against the environment declaration's
//! keys. Evidence, never admission.

mod consts {
    /// The environment declaration whose member probe keys and controller client key a bundle's
    /// signed content is authenticated against; never a key the bundle carries.
    pub type Declaration = crate::fabric_consistency::raft::source::EnvironmentDeclaration;

    pub const SCHEMA: &str = "molten.production-evidence-bundle.v1";
    pub const INPUT_SCHEMA: &str = "molten.production-evidence-bundle-input.v1";
    pub const MAX_ENTRIES: usize = 64;
    pub const MAX_ARTIFACTS: usize = 64;
    pub const MAX_ARTIFACT_BYTES: u64 = 64 * 1024 * 1024;
    /// The most bytes of one run's judged files held at once; runs are judged one at a time.
    pub const MAX_JUDGED_BYTES: u64 = 128 * 1024 * 1024;
    pub const MAX_PATH_BYTES: usize = 256;
    pub const MAX_NAME_BYTES: usize = 128;
}

pub use self::consts::*;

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
    #[serde(rename = "blake3")]
    pub digest_ref: String,
}

mod model_types {
    /// Operator-authored request `molten.production-evidence-bundle-input.v1`.
    pub type Input = super::Document<super::Locator>;
    /// Digested bundle `molten.production-evidence-bundle.v1`.
    pub type Digested = super::Document<super::Artifact>;

    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct Assembled {
        pub bundle: Digested,
        pub evidence_ref: String,
    }
}

pub use self::model_types::*;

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
    SummaryBinding => "summary-binding", Encoding => "encoding", RunPath => "run-path",
    NoSummary => "run-summary-missing", SummaryClassification => "summary-classification",
    SummaryScenario => "summary-scenario", RunContent => "run-content-missing", RunMalformed => "run-content-malformed",
    RunIdentity => "run-identity", RunEnvironment => "run-environment", RunBinding => "run-binding",
    Intake => "run-intake", Import => "run-import", NotBoundedValid => "run-not-bounded-valid",
    Transcript => "run-transcript", Soak => "run-soak", RunKind => "run-kind-inadmissible",
    Declaration => "declaration", Selection => "run-selection", Cohort => "run-cohort",
    ScenarioConflict => "run-scenario-conflict", Readiness => "run-readiness",
    RequestSignature => "run-request-signature", JudgedBytes => "run-judged-bytes",
}

impl core::fmt::Display for Issue {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        formatter.write_str(self.as_str())
    }
}

impl core::error::Error for Issue {}

/// Reads artifact bytes by validated relative path; the shell owns the root and the byte bound.
pub type Reader<'a> = dyn FnMut(&str) -> Result<Vec<u8>, Issue> + 'a;

/// Digests every listed artifact, sorts entries by run and artifacts by (role, path), re-judges
/// every run's content for the class against `declaration`, and binds the canonical evidence ref.
// r[impl molten.testing.live_reliability_campaign_non_claims]
// r[impl molten.fabric_consistency.production_evidence_content]
pub fn assemble(input: &Input, declaration: &Declaration, read: &mut Reader<'_>) -> Result<Assembled, Issue> {
    assemble_within(input, declaration, read, MAX_JUDGED_BYTES)
}

/// [`assemble`] with `judged_bytes` as the bound on one run's judged files.
pub(in super::super) fn assemble_within(
    input: &Input,
    declaration: &Declaration,
    read: &mut Reader<'_>,
    judged_bytes: u64,
) -> Result<Assembled, Issue> {
    let bundle = digested(input, read)?;
    judged(input, declaration, &bundle, (read, judged_bytes))?;
    let evidence_ref = canonical(&bundle)?;
    Ok(Assembled { bundle, evidence_ref })
}

/// Requires canonical order, then re-digests the listed paths, so any byte or field drift is
/// refused, and re-judges every run's content against `declaration` exactly as assembly did.
// r[impl molten.testing.live_reliability_campaign_non_claims]
// r[impl molten.fabric_consistency.production_evidence_content]
pub fn verify(bundle: &Digested, declaration: &Declaration, read: &mut Reader<'_>) -> Result<String, Issue> {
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
    let request = requested(bundle);
    if digested(&request, read)? != *bundle {
        return Err(Issue::Digest);
    }
    judged(&request, declaration, bundle, (read, MAX_JUDGED_BYTES))?;
    canonical(bundle)
}

/// The validated, digested and canonically ordered bundle. No artifact's bytes outlive its digest.
fn digested(input: &Input, read: &mut Reader<'_>) -> Result<Digested, Issue> {
    validate_header(input)?;
    bounded_count(input.entries.len(), 1..=MAX_ENTRIES, Issue::Entries)?;
    let mut entries = Vec::with_capacity(input.entries.len());
    for entry in &input.entries {
        entries.push(digest::entry(input, entry, read)?);
    }
    entries.sort_by(|left, right| left.run_id.cmp(&right.run_id));
    strictly_ordered(entries.iter().map(|entry| &entry.run_id), Issue::DuplicateRun)?;
    Ok(input.with(SCHEMA, entries))
}

/// Every run re-judged in bundle order, one at a time, from only the files its judge needs, each
/// re-read and matched to its digest, at most `judged_bytes` of them at once.
// r[impl molten.fabric_consistency.production_evidence_keys]
fn judged(
    input: &Input,
    declaration: &Declaration,
    bundle: &Digested,
    (read, judged_bytes): (&mut Reader<'_>, u64),
) -> Result<(), Issue> {
    if declaration.environment != input.environment {
        return Err(Issue::Declaration);
    }
    for entry in &bundle.entries {
        let artifacts = artifacts::Listed::of(entry, read, judged_bytes);
        super::super::content::check(input, declaration, artifacts)?;
    }
    Ok(())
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
        (
            molten_coordination_core::roster::PRODUCTION_EVIDENCE_CLASSES.contains(&input.class.as_str()),
            Issue::Class,
        ),
        (environment_admitted(&input.environment), Issue::Environment),
        (molten_core::release_dependency::is_exact_revision(&input.aspen_rev), Issue::AspenRev),
        (crate::live_reliability::profile::is_ref(&input.binding_ref), Issue::BindingRef),
    ];
    first_failed(checks)
}

pub(in super::super) fn first_failed<const N: usize>(checks: [(bool, Issue); N]) -> Result<(), Issue> {
    checks.into_iter().find(|(held, _)| !held).map_or(Ok(()), |(_, issue)| Err(issue))
}

fn environment_admitted(environment: &str) -> bool {
    let is_reserved = [
        molten_coordination_core::roster::CONSENSUS_ENVIRONMENT_PRODUCTION,
        molten_coordination_core::roster::CONSENSUS_ENVIRONMENT_MODEL,
    ]
    .contains(&environment);
    let is_charset = environment.bytes().all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-');
    (1..=MAX_NAME_BYTES).contains(&environment.len()) && is_charset && !is_reserved
}

fn name_admitted(name: &str) -> bool {
    let is_charset = name.bytes().all(|byte| byte.is_ascii_alphanumeric() || b"-._:".contains(&byte));
    (1..=MAX_NAME_BYTES).contains(&name.len()) && is_charset
}

fn bounded_count(count: usize, bounds: core::ops::RangeInclusive<usize>, issue: Issue) -> Result<(), Issue> {
    if bounds.contains(&count) { Ok(()) } else { Err(issue) }
}

/// Strictly increasing keys: an equal neighbour is a duplicate, a decreasing one is out of order.
fn strictly_ordered<T: Ord>(keys: impl Iterator<Item = T>, duplicate: Issue) -> Result<(), Issue> {
    let mut previous: Option<T> = None;
    for key in keys {
        match previous.as_ref().map(|last| last.cmp(&key)) {
            Some(core::cmp::Ordering::Equal) => return Err(duplicate),
            Some(core::cmp::Ordering::Greater) => return Err(Issue::Order),
            Some(core::cmp::Ordering::Less) | None => previous = Some(key),
        }
    }
    Ok(())
}

fn canonical(bundle: &Digested) -> Result<String, Issue> {
    crate::live_reliability::profile::canonical_ref(bundle).map_err(|_| Issue::Encoding)
}

#[path = "bundle/artifacts.rs"]
pub(in super::super) mod artifacts;

#[path = "bundle/digest.rs"]
mod digest;
