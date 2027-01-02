pub(super) fn digest_input(
    input: &super::DynamicInput,
    read: &mut super::DynamicReader<'_>,
) -> Result<super::DynamicDigested, super::DynamicIssue> {
    validate_header(input)?;
    bounded_count(
        input.entries.len(),
        1..=crate::live_reliability::campaign::bundle::MAX_ENTRIES,
        super::DynamicIssue::Entries,
    )?;
    let mut entries = Vec::with_capacity(input.entries.len());
    for entry in &input.entries {
        entries.push(digest_entry(input, entry, read)?);
    }
    entries.sort_by(|left, right| left.run_id.cmp(&right.run_id));
    strictly_ordered(entries.iter().map(|entry| &entry.run_id), super::DynamicIssue::DuplicateRun)?;
    Ok(input.with_schema(super::super::classes::DYNAMIC_BUNDLE_SCHEMA, entries))
}

fn digest_entry(
    input: &super::DynamicInput,
    entry: &super::DynamicRun<crate::live_reliability::campaign::bundle::Locator>,
    read: &mut super::DynamicReader<'_>,
) -> Result<super::DynamicRun<crate::live_reliability::campaign::bundle::Artifact>, super::DynamicIssue> {
    if !name_admitted(&entry.run_id) {
        return Err(super::DynamicIssue::RunId);
    }
    bounded_count(
        entry.artifacts.len(),
        1..=crate::live_reliability::campaign::bundle::MAX_ARTIFACTS,
        super::DynamicIssue::Artifacts,
    )?;
    let mut artifacts = Vec::with_capacity(entry.artifacts.len());
    for item in &entry.artifacts {
        if !name_admitted(&item.role) {
            return Err(super::DynamicIssue::Role);
        }
        if !crate::live_reliability::campaign::bundle::path_admitted(&item.path) {
            return Err(super::DynamicIssue::Path);
        }
        if !item.path.strip_prefix(entry.run_id.as_str()).is_some_and(|rest| rest.starts_with('/')) {
            return Err(super::DynamicIssue::RunPath);
        }
        let bytes = read(&item.path)?;
        if !crate::live_reliability::campaign::bundle::artifact_len_admitted(bytes.len() as u64) {
            return Err(super::DynamicIssue::ArtifactBytes);
        }
        super::super::content::check_summary_bytes(input, &entry.run_id, &bytes)?;
        artifacts.push(crate::live_reliability::campaign::bundle::Artifact {
            role: item.role.clone(),
            path: item.path.clone(),
            digest_ref: crate::live_reliability::campaign::digest(&bytes),
        });
    }
    artifacts.sort_by(|left, right| (&left.role, &left.path).cmp(&(&right.role, &right.path)));
    strictly_ordered(
        artifacts.iter().map(|artifact| (&artifact.role, &artifact.path)),
        super::DynamicIssue::DuplicateArtifact,
    )?;
    debug_assert_eq!(artifacts.len(), entry.artifacts.len());
    debug_assert!(!artifacts.is_empty());
    Ok(super::DynamicRun {
        run_id: entry.run_id.clone(),
        artifacts,
    })
}

pub(super) fn judge_entries(
    input: &super::DynamicInput,
    declaration: &super::super::declaration::DynamicEnvironmentDeclaration,
    bundle: &super::DynamicDigested,
    read: &mut super::DynamicReader<'_>,
    judged_bytes: u64,
) -> Result<(), super::DynamicIssue> {
    if declaration.environment != input.environment {
        return Err(super::DynamicIssue::Declaration);
    }
    if declaration.declaration_ref != input.declaration_ref {
        return Err(super::DynamicIssue::DeclarationRef);
    }
    for entry in &bundle.entries {
        let artifacts = super::super::content::ListedArtifacts::of(entry, read, judged_bytes);
        super::super::content::check_dynamic_run(input, declaration, artifacts)?;
    }
    Ok(())
}

fn validate_header(input: &super::DynamicInput) -> Result<(), super::DynamicIssue> {
    if input.schema == crate::live_reliability::campaign::bundle::SCHEMA
        || input.schema == crate::live_reliability::campaign::bundle::INPUT_SCHEMA
    {
        return Err(super::DynamicIssue::StaticBundleRejected);
    }
    if input.schema != super::super::classes::DYNAMIC_BUNDLE_INPUT_SCHEMA {
        return Err(super::DynamicIssue::Schema);
    }
    if super::super::classes::is_forbidden_static_profile(&input.profile_version) {
        return Err(super::DynamicIssue::StaticProfileRejected);
    }
    if input.profile_version != super::super::classes::DYNAMIC_PROFILE_VERSION {
        return Err(super::DynamicIssue::SummaryProfile);
    }
    if super::super::classes::is_static_production_class(&input.class) {
        return Err(super::DynamicIssue::StaticBundleRejected);
    }
    if !super::super::classes::DYNAMIC_EVIDENCE_CLASSES.contains(&input.class.as_str()) {
        return Err(super::DynamicIssue::Class);
    }
    if !environment_admitted(&input.environment) {
        return Err(super::DynamicIssue::Environment);
    }
    if !molten_core::release_dependency::is_exact_revision(&input.aspen_rev) {
        return Err(super::DynamicIssue::AspenRev);
    }
    if !crate::live_reliability::profile::is_ref(&input.binding_ref) {
        return Err(super::DynamicIssue::BindingRef);
    }
    if !crate::live_reliability::profile::is_ref(&input.declaration_ref) {
        return Err(super::DynamicIssue::DeclarationRef);
    }
    debug_assert_eq!(input.schema, super::super::classes::DYNAMIC_BUNDLE_INPUT_SCHEMA);
    debug_assert_eq!(input.profile_version, super::super::classes::DYNAMIC_PROFILE_VERSION);
    Ok(())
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

fn name_admitted(name: &str) -> bool {
    let is_charset = name.bytes().all(|byte| byte.is_ascii_alphanumeric() || b"-._:".contains(&byte));
    (1..=crate::live_reliability::campaign::bundle::MAX_NAME_BYTES).contains(&name.len()) && is_charset
}

fn bounded_count(
    count: usize,
    bounds: core::ops::RangeInclusive<usize>,
    issue: super::DynamicIssue,
) -> Result<(), super::DynamicIssue> {
    if bounds.contains(&count) { Ok(()) } else { Err(issue) }
}

pub(super) fn strictly_ordered<T: Ord>(
    keys: impl Iterator<Item = T>,
    duplicate: super::DynamicIssue,
) -> Result<(), super::DynamicIssue> {
    let mut previous: Option<T> = None;
    for key in keys {
        match previous.as_ref().map(|last| last.cmp(&key)) {
            Some(core::cmp::Ordering::Equal) => return Err(duplicate),
            Some(core::cmp::Ordering::Greater) => return Err(super::DynamicIssue::Order),
            Some(core::cmp::Ordering::Less) | None => previous = Some(key),
        }
    }
    Ok(())
}
