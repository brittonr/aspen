//! One bundle entry digested: every artifact validated, read, bounded, digested and kept with its
//! bytes under its path inside the run directory, for the content check that follows.

type Issue = super::Issue;
type Locator = super::Locator;
type Entry = (super::Run<super::Artifact>, super::Retained);

/// One digested run with its retained files keyed by their path inside the run directory.
pub(super) fn entry(
    input: &super::Input,
    entry: &super::Run<Locator>,
    read: &mut super::Reader<'_>,
) -> Result<Entry, Issue> {
    if !super::name_admitted(&entry.run_id) {
        return Err(Issue::RunId);
    }
    super::bounded_count(entry.artifacts.len(), super::MAX_ARTIFACTS, Issue::Artifacts)?;
    let digested = entry
        .artifacts
        .iter()
        .map(|item| artifact(input, &entry.run_id, item, read))
        .collect::<Result<Vec<_>, Issue>>()?;
    let inside = entry.run_id.len() + 1;
    let (mut artifacts, retained): (Vec<super::Artifact>, super::Retained) = digested
        .into_iter()
        .map(|(artifact, bytes)| {
            let relative = artifact.path[inside..].to_owned();
            (artifact, (relative, bytes))
        })
        .unzip();
    artifacts.sort_by(|left, right| (&left.role, &left.path).cmp(&(&right.role, &right.path)));
    let keys = artifacts.iter().map(|artifact| (&artifact.role, &artifact.path));
    super::strictly_ordered(keys, Issue::DuplicateArtifact)?;
    let run_id = entry.run_id.clone();
    Ok((super::Run { run_id, artifacts }, retained))
}

/// The digested artifact, which must lie inside the run directory `<run_id>/`, and its bytes.
fn artifact(
    input: &super::Input,
    run_id: &str,
    item: &Locator,
    read: &mut super::Reader<'_>,
) -> Result<(super::Artifact, Vec<u8>), Issue> {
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
    super::super::content::check_summary(input, run_id, &bytes)?;
    let blake3 = format!("blake3:{}", blake3::hash(&bytes).to_hex());
    let artifact = super::Artifact {
        role: item.role.clone(),
        path: item.path.clone(),
        blake3,
    };
    Ok((artifact, bytes))
}
