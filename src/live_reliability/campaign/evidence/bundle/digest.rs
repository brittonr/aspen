//! One bundle entry digested: every artifact validated, read, bounded and digested, then dropped.
//! The content check that follows re-reads only the files its judge needs.

type Issue = super::Issue;
type Locator = super::Locator;
type Entry = super::Run<super::Artifact>;

/// One digested run, its artifacts inside the run directory and canonically ordered.
pub(super) fn entry(
    input: &super::Input,
    entry: &super::Run<Locator>,
    read: &mut super::Reader<'_>,
) -> Result<Entry, Issue> {
    if !super::name_admitted(&entry.run_id) {
        return Err(Issue::RunId);
    }
    super::bounded_count(entry.artifacts.len(), 1..=super::MAX_ARTIFACTS, Issue::Artifacts)?;
    let mut artifacts = entry
        .artifacts
        .iter()
        .map(|item| artifact(input, &entry.run_id, item, read))
        .collect::<Result<Vec<_>, Issue>>()?;
    artifacts.sort_by(|left, right| (&left.role, &left.path).cmp(&(&right.role, &right.path)));
    let keys = artifacts.iter().map(|artifact| (&artifact.role, &artifact.path));
    super::strictly_ordered(keys, Issue::DuplicateArtifact)?;
    let run_id = entry.run_id.clone();
    Ok(super::Run { run_id, artifacts })
}

/// The digested artifact, which must lie inside the run directory `<run_id>/`.
fn artifact(
    input: &super::Input,
    run_id: &str,
    item: &Locator,
    read: &mut super::Reader<'_>,
) -> Result<super::Artifact, Issue> {
    if !super::name_admitted(&item.role) {
        return Err(Issue::Role);
    }
    if !super::path_admitted(&item.path) {
        return Err(Issue::Path);
    }
    if !item.path.strip_prefix(run_id).is_some_and(|rest| rest.starts_with('/')) {
        return Err(Issue::RunPath);
    }
    let bytes = read(&item.path)?;
    if !super::artifact_len_admitted(bytes.len() as u64) {
        return Err(Issue::ArtifactBytes);
    }
    super::super::super::content::check_summary(input, run_id, &bytes)?;
    let digest_ref = super::super::super::digest(&bytes);
    debug_assert!(!digest_ref.is_empty());
    debug_assert!(item.path.starts_with(run_id));
    Ok(super::Artifact {
        role: item.role.clone(),
        path: item.path.clone(),
        digest_ref,
    })
}
