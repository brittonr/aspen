//! Dynamic evidence bundle `molten.dynamic-evidence-bundle.v1`: versioned assembly and
//! verification for `live-raft-dynamic-v1`, strictly separate from static H1
//! (`molten.production-evidence-bundle.v1` / `live-raft-static-v1`).
//!
//! Reuses the bounded per-artifact (`<=64 MiB`), per-run judged reread (`<=128 MiB`), relative
//! path normalization, BLAKE3 digest, and canonical Preserves hashing machinery.

mod intake;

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
    let bundle = self::intake::digest_input(input, read)?;
    self::intake::judge_entries(input, declaration, &bundle, read, judged_bytes)?;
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
    self::intake::strictly_ordered(bundle.entries.iter().map(|entry| &entry.run_id), DynamicIssue::DuplicateRun)?;
    for entry in &bundle.entries {
        self::intake::strictly_ordered(
            entry.artifacts.iter().map(|artifact| (&artifact.role, &artifact.path)),
            DynamicIssue::DuplicateArtifact,
        )?;
    }
    let request = to_input(bundle);
    if self::intake::digest_input(&request, read)? != *bundle {
        return Err(DynamicIssue::Digest);
    }
    self::intake::judge_entries(&request, declaration, bundle, read, judged_bytes)?;
    debug_assert_eq!(bundle.schema, super::classes::DYNAMIC_BUNDLE_SCHEMA);
    debug_assert_eq!(request.entries.len(), bundle.entries.len());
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

fn canonical_bundle_ref(bundle: &DynamicDigested) -> Result<String, DynamicIssue> {
    crate::live_reliability::profile::canonical_ref(bundle).map_err(|_| DynamicIssue::Encoding)
}
