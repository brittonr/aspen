//! Dynamic evidence bundle `molten.dynamic-evidence-bundle.v1`: versioned assembly and
//! verification for `live-raft-dynamic-v1`, strictly separate from static H1
//! (`molten.production-evidence-bundle.v1` / `live-raft-static-v1`).
//!
//! Reuses the bounded per-artifact (`<=64 MiB`), per-run judged reread (`<=128 MiB`), relative
//! path normalization, BLAKE3 digest, and canonical Preserves hashing machinery.

pub use super::issue::DynamicIssue;

/// One dynamic evidence bundle document (`molten.dynamic-evidence-bundle[-input].v1`).
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DynamicBundleDocument<A> {
    pub schema: String,
    pub profile_version: String,
    pub class: String,
    pub environment: String,
    pub aspen_rev: String,
    pub binding_ref: String,
    pub declaration_ref: String,
    pub entries: Vec<DynamicRun<A>>,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DynamicRun<A> {
    pub run_id: String,
    pub artifacts: Vec<A>,
}

pub type DynamicInput = DynamicBundleDocument<crate::live_reliability::campaign::bundle::Locator>;
pub type DynamicDigested = DynamicBundleDocument<crate::live_reliability::campaign::bundle::Artifact>;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DynamicAssembled {
    pub bundle: DynamicDigested,
    pub evidence_ref: String,
}

/// Reads artifact bytes by validated relative path; the shell owns the root and byte bound.
pub type DynamicReader<'a> = dyn FnMut(&str) -> Result<Vec<u8>, DynamicIssue> + 'a;

/// Assembles, sorts, digests, and re-judges a `live-raft-dynamic-v1` bundle against `declaration`.
// r[impl molten.consensus.multihost_dynamic_raft_qualification]
pub fn assemble_dynamic_bundle(
    input: &DynamicInput,
    declaration: &super::declaration::DynamicEnvironmentDeclaration,
    read: &mut DynamicReader<'_>,
) -> Result<DynamicAssembled, DynamicIssue> {
    assemble_dynamic_bundle_within(
        input,
        declaration,
        read,
        crate::live_reliability::campaign::bundle::MAX_JUDGED_BYTES,
    )
}

/// [`assemble_dynamic_bundle`] with an explicit per-run judged re-read byte bound (`<=128 MiB`).
pub fn assemble_dynamic_bundle_within(
    input: &DynamicInput,
    declaration: &super::declaration::DynamicEnvironmentDeclaration,
    read: &mut DynamicReader<'_>,
    judged_bytes: u64,
) -> Result<DynamicAssembled, DynamicIssue> {
    let bundle = digest_input(input, read)?;
    judge_entries(input, declaration, &bundle, read, judged_bytes)?;
    let evidence_ref = canonical_bundle_ref(&bundle)?;
    Ok(DynamicAssembled { bundle, evidence_ref })
}

/// Verifies canonical order, recomputes every artifact BLAKE3 digest, and re-judges every run's
/// content against `declaration` within the `<=128 MiB` per-run re-read bound.
// r[impl molten.consensus.multihost_dynamic_raft_qualification]
pub fn verify_dynamic_evidence_bundle(
    bundle: &DynamicDigested,
    declaration: &super::declaration::DynamicEnvironmentDeclaration,
    read: &mut DynamicReader<'_>,
) -> Result<String, DynamicIssue> {
    verify_dynamic_evidence_bundle_within(
        bundle,
        declaration,
        read,
        crate::live_reliability::campaign::bundle::MAX_JUDGED_BYTES,
    )
}

/// [`verify_dynamic_evidence_bundle`] with an explicit per-run judged re-read byte bound.
pub fn verify_dynamic_evidence_bundle_within(
    bundle: &DynamicDigested,
    declaration: &super::declaration::DynamicEnvironmentDeclaration,
    read: &mut DynamicReader<'_>,
    judged_bytes: u64,
) -> Result<String, DynamicIssue> {
    if bundle.schema == crate::live_reliability::campaign::bundle::SCHEMA
        || bundle.schema == crate::live_reliability::campaign::bundle::INPUT_SCHEMA
    {
        return Err(DynamicIssue::StaticBundleRejected);
    }
    if bundle.schema != super::classes::DYNAMIC_BUNDLE_SCHEMA {
        return Err(DynamicIssue::Schema);
    }
    if super::classes::is_forbidden_static_profile(&bundle.profile_version) {
        return Err(DynamicIssue::StaticProfileRejected);
    }
    strictly_ordered(bundle.entries.iter().map(|entry| &entry.run_id), DynamicIssue::DuplicateRun)?;
    for entry in &bundle.entries {
        strictly_ordered(
            entry.artifacts.iter().map(|artifact| (&artifact.role, &artifact.path)),
            DynamicIssue::DuplicateArtifact,
        )?;
    }
    let request = to_input(bundle);
    if digest_input(&request, read)? != *bundle {
        return Err(DynamicIssue::Digest);
    }
    judge_entries(&request, declaration, bundle, read, judged_bytes)?;
    canonical_bundle_ref(bundle)
}

/// Rejects raw JSON documents whose schema or profile belongs to static H1 before typed parsing,
/// then parses and verifies as a dynamic evidence bundle.
// r[impl molten.consensus.multihost_dynamic_raft_qualification]
pub fn verify_dynamic_bundle_json(
    document: &serde_json::Value,
    declaration: &super::declaration::DynamicEnvironmentDeclaration,
    read: &mut DynamicReader<'_>,
) -> Result<String, DynamicIssue> {
    if let Some(schema) = document.get("schema").and_then(serde_json::Value::as_str)
        && (schema == crate::live_reliability::campaign::bundle::SCHEMA
            || schema == crate::live_reliability::campaign::bundle::INPUT_SCHEMA)
    {
        return Err(DynamicIssue::StaticBundleRejected);
    }
    if document
        .get("profile_version")
        .and_then(serde_json::Value::as_str)
        .is_some_and(super::classes::is_forbidden_static_profile)
    {
        return Err(DynamicIssue::StaticProfileRejected);
    }
    let bundle: DynamicDigested = serde_json::from_value(document.clone()).map_err(|_| DynamicIssue::Schema)?;
    verify_dynamic_evidence_bundle(&bundle, declaration, read)
}

fn digest_input(input: &DynamicInput, read: &mut DynamicReader<'_>) -> Result<DynamicDigested, DynamicIssue> {
    validate_header(input)?;
    bounded_count(input.entries.len(), crate::live_reliability::campaign::bundle::MAX_ENTRIES, DynamicIssue::Entries)?;
    let mut entries = Vec::with_capacity(input.entries.len());
    for entry in &input.entries {
        entries.push(digest_entry(input, entry, read)?);
    }
    entries.sort_by(|left, right| left.run_id.cmp(&right.run_id));
    strictly_ordered(entries.iter().map(|entry| &entry.run_id), DynamicIssue::DuplicateRun)?;
    Ok(input.with_schema(super::classes::DYNAMIC_BUNDLE_SCHEMA, entries))
}

fn digest_entry(
    input: &DynamicInput,
    entry: &DynamicRun<crate::live_reliability::campaign::bundle::Locator>,
    read: &mut DynamicReader<'_>,
) -> Result<DynamicRun<crate::live_reliability::campaign::bundle::Artifact>, DynamicIssue> {
    if !name_admitted(&entry.run_id) {
        return Err(DynamicIssue::RunId);
    }
    bounded_count(
        entry.artifacts.len(),
        crate::live_reliability::campaign::bundle::MAX_ARTIFACTS,
        DynamicIssue::Artifacts,
    )?;
    let mut artifacts = Vec::with_capacity(entry.artifacts.len());
    for item in &entry.artifacts {
        if !name_admitted(&item.role) {
            return Err(DynamicIssue::Role);
        }
        if !crate::live_reliability::campaign::bundle::path_admitted(&item.path) {
            return Err(DynamicIssue::Path);
        }
        if !item.path.strip_prefix(entry.run_id.as_str()).is_some_and(|rest| rest.starts_with('/')) {
            return Err(DynamicIssue::RunPath);
        }
        let bytes = read(&item.path)?;
        if !crate::live_reliability::campaign::bundle::artifact_len_admitted(bytes.len() as u64) {
            return Err(DynamicIssue::ArtifactBytes);
        }
        super::content::check_summary_bytes(input, &entry.run_id, &bytes)?;
        artifacts.push(crate::live_reliability::campaign::bundle::Artifact {
            role: item.role.clone(),
            path: item.path.clone(),
            blake3: crate::live_reliability::campaign::digest(&bytes),
        });
    }
    artifacts.sort_by(|left, right| (&left.role, &left.path).cmp(&(&right.role, &right.path)));
    strictly_ordered(
        artifacts.iter().map(|artifact| (&artifact.role, &artifact.path)),
        DynamicIssue::DuplicateArtifact,
    )?;
    Ok(DynamicRun {
        run_id: entry.run_id.clone(),
        artifacts,
    })
}

fn judge_entries(
    input: &DynamicInput,
    declaration: &super::declaration::DynamicEnvironmentDeclaration,
    bundle: &DynamicDigested,
    read: &mut DynamicReader<'_>,
    judged_bytes: u64,
) -> Result<(), DynamicIssue> {
    if declaration.environment != input.environment {
        return Err(DynamicIssue::Declaration);
    }
    if declaration.declaration_ref != input.declaration_ref {
        return Err(DynamicIssue::DeclarationRef);
    }
    for entry in &bundle.entries {
        let artifacts = super::content::ListedArtifacts::of(entry, read, judged_bytes);
        super::content::check_dynamic_run(input, declaration, artifacts)?;
    }
    Ok(())
}

fn validate_header(input: &DynamicInput) -> Result<(), DynamicIssue> {
    if input.schema == crate::live_reliability::campaign::bundle::SCHEMA
        || input.schema == crate::live_reliability::campaign::bundle::INPUT_SCHEMA
    {
        return Err(DynamicIssue::StaticBundleRejected);
    }
    if input.schema != super::classes::DYNAMIC_BUNDLE_INPUT_SCHEMA {
        return Err(DynamicIssue::Schema);
    }
    if super::classes::is_forbidden_static_profile(&input.profile_version) {
        return Err(DynamicIssue::StaticProfileRejected);
    }
    if input.profile_version != super::classes::DYNAMIC_PROFILE_VERSION {
        return Err(DynamicIssue::SummaryProfile);
    }
    if super::classes::is_static_production_class(&input.class) {
        return Err(DynamicIssue::StaticBundleRejected);
    }
    if !super::classes::DYNAMIC_EVIDENCE_CLASSES.contains(&input.class.as_str()) {
        return Err(DynamicIssue::Class);
    }
    if !environment_admitted(&input.environment) {
        return Err(DynamicIssue::Environment);
    }
    if !revision_admitted(&input.aspen_rev) {
        return Err(DynamicIssue::AspenRev);
    }
    if !crate::live_reliability::profile::is_ref(&input.binding_ref) {
        return Err(DynamicIssue::BindingRef);
    }
    if !crate::live_reliability::profile::is_ref(&input.declaration_ref) {
        return Err(DynamicIssue::DeclarationRef);
    }
    Ok(())
}

fn to_input(bundle: &DynamicDigested) -> DynamicInput {
    let entries = bundle
        .entries
        .iter()
        .map(|entry| DynamicRun {
            run_id: entry.run_id.clone(),
            artifacts: entry
                .artifacts
                .iter()
                .map(|artifact| crate::live_reliability::campaign::bundle::Locator {
                    role: artifact.role.clone(),
                    path: artifact.path.clone(),
                })
                .collect(),
        })
        .collect();
    bundle.with_schema(super::classes::DYNAMIC_BUNDLE_INPUT_SCHEMA, entries)
}

impl<A> DynamicBundleDocument<A> {
    fn with_schema<B>(&self, schema: &str, entries: Vec<DynamicRun<B>>) -> DynamicBundleDocument<B> {
        DynamicBundleDocument {
            schema: schema.to_owned(),
            profile_version: self.profile_version.clone(),
            class: self.class.clone(),
            environment: self.environment.clone(),
            aspen_rev: self.aspen_rev.clone(),
            binding_ref: self.binding_ref.clone(),
            declaration_ref: self.declaration_ref.clone(),
            entries,
        }
    }
}

fn environment_admitted(environment: &str) -> bool {
    let is_reserved = [
        molten_coordination_core::roster::CONSENSUS_ENVIRONMENT_PRODUCTION,
        molten_coordination_core::roster::CONSENSUS_ENVIRONMENT_MODEL,
    ]
    .contains(&environment);
    let is_charset = environment.bytes().all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-');
    (1..=crate::live_reliability::campaign::bundle::MAX_NAME_BYTES).contains(&environment.len())
        && is_charset
        && !is_reserved
}

fn revision_admitted(revision: &str) -> bool {
    revision.len() == 40 && revision.bytes().all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
}

fn name_admitted(name: &str) -> bool {
    let is_charset = name.bytes().all(|byte| byte.is_ascii_alphanumeric() || b"-._:".contains(&byte));
    (1..=crate::live_reliability::campaign::bundle::MAX_NAME_BYTES).contains(&name.len()) && is_charset
}

fn bounded_count(count: usize, max: usize, issue: DynamicIssue) -> Result<(), DynamicIssue> {
    if (1..=max).contains(&count) { Ok(()) } else { Err(issue) }
}

fn strictly_ordered<T: Ord>(keys: impl Iterator<Item = T>, duplicate: DynamicIssue) -> Result<(), DynamicIssue> {
    let mut previous: Option<T> = None;
    for key in keys {
        match previous.as_ref().map(|last| last.cmp(&key)) {
            Some(core::cmp::Ordering::Equal) => return Err(duplicate),
            Some(core::cmp::Ordering::Greater) => return Err(DynamicIssue::Order),
            _ => previous = Some(key),
        }
    }
    Ok(())
}

fn canonical_bundle_ref(bundle: &DynamicDigested) -> Result<String, DynamicIssue> {
    crate::live_reliability::profile::canonical_ref(bundle).map_err(|_| DynamicIssue::Encoding)
}
