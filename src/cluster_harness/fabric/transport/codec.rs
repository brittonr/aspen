use super::*;

mod decode;

pub(super) use self::decode::*;

pub(super) fn write_preserves_atomic(
    path: &std::path::Path,
    value: &preserves::IOValue,
) -> crate::failures::Result<()> {
    let parent = path.parent().ok_or_else(|| {
        crate::failures::Failure::invalid_harness("endpoint handoff path requires a parent directory")
    })?;
    std::fs::create_dir_all(parent).map_err(crate::failures::Failure::from)?;
    let temporary = path.with_extension("preserves.tmp");
    let bytes = crate::codec::canonical_bytes(value)?;
    let mut file = std::fs::File::create(&temporary).map_err(crate::failures::Failure::from)?;
    file.write_all(&bytes).map_err(crate::failures::Failure::from)?;
    file.sync_all().map_err(crate::failures::Failure::from)?;
    std::fs::rename(&temporary, path).map_err(crate::failures::Failure::from)
}

pub(super) fn write_index(run_directory: &std::path::Path) -> crate::failures::Result<()> {
    let entries = collect_indexed_artifacts(run_directory)?;
    std::fs::write(run_directory.join(INDEX_FILE), render_index(&entries)).map_err(crate::failures::Failure::from)
}

pub(super) fn collect_indexed_artifacts(
    run_directory: &std::path::Path,
) -> crate::failures::Result<Vec<IndexedArtifact>> {
    let definitions = [
        (CLIENT_START_FILE, "parent-client-start", "preserves"),
        (CLIENT_TERMINAL_FILE, "client-terminal", "preserves"),
        (CLEANUP_FILE, "distinct-process-cleanup", "preserves"),
        (HANDOFF_FILE, "endpoint-handoff", "preserves"),
        (LISTENER_START_FILE, "parent-listener-start", "preserves"),
        (LISTENER_TERMINAL_FILE, "listener-terminal", "preserves"),
        (PARENT_RUN_FILE, "distinct-process-run", "preserves"),
        (PAYLOAD_INPUT_FILE, "transport-payload", "binary"),
        (REQUEST_INPUT_FILE, "transport-request-ref", "text"),
        (CLIENT_LOG_FILE, "diagnostic-log", "text"),
        (LISTENER_LOG_FILE, "diagnostic-log", "text"),
    ];
    let mut entries = Vec::with_capacity(definitions.len());
    for (relative_path, artifact_kind, format) in definitions {
        entries.push(index_artifact(run_directory, IndexedArtifactSpec {
            relative_path,
            artifact_kind,
            format,
        })?);
    }
    entries.sort_by(|left, right| left.relative_path.cmp(&right.relative_path));
    debug_assert_eq!(entries.len(), definitions.len());
    debug_assert!(!entries.is_empty());
    Ok(entries)
}

struct IndexedArtifactSpec<'a> {
    relative_path: &'a str,
    artifact_kind: &'a str,
    format: &'a str,
}

fn index_artifact(
    run_directory: &std::path::Path,
    spec: IndexedArtifactSpec<'_>,
) -> crate::failures::Result<IndexedArtifact> {
    let path = run_directory.join(spec.relative_path);
    ensure_regular_file(&path)?;
    let bytes = std::fs::read(&path).map_err(crate::failures::Failure::from)?;
    let expected_ref = if spec.format == "preserves" {
        let value = crate::codec::parse_canonical_bytes(&bytes)?;
        crate::codec::canonical_hash(&value)?
    } else if spec.format == "binary" {
        crate::codec::content_ref_from_bytes(&bytes)
    } else if spec.relative_path == REQUEST_INPUT_FILE {
        text_ref(
            HashDomain("molten.fabric.transport.distinct-process-request-input.v1"),
            &String::from_utf8_lossy(&bytes),
        )
    } else {
        text_ref(HashDomain("molten.fabric.transport.distinct-process-log.v1"), &String::from_utf8_lossy(&bytes))
    };
    debug_assert!(!expected_ref.is_empty());
    debug_assert!(!spec.relative_path.is_empty());
    Ok(IndexedArtifact {
        relative_path: spec.relative_path.to_string(),
        artifact_kind: spec.artifact_kind.to_string(),
        expected_ref,
        format: spec.format.to_string(),
    })
}

pub(super) fn render_index(entries: &[IndexedArtifact]) -> String {
    let mut output = String::from(INDEX_HEADER);
    output.push('\n');
    for entry in entries {
        output.push_str(&entry.relative_path);
        output.push('\t');
        output.push_str(&entry.artifact_kind);
        output.push('\t');
        output.push_str(&entry.expected_ref);
        output.push('\t');
        output.push_str(&entry.format);
        output.push('\n');
    }
    output
}

pub(super) fn validate_run_membership(
    run_directory: &std::path::Path,
    require_companion: bool,
) -> crate::failures::Result<Vec<String>> {
    let mut expected = expected_members();
    if !require_companion {
        expected.remove(VERIFICATION_FILE);
    }
    let mut observed = std::collections::BTreeSet::new();
    collect_relative_files(run_directory, run_directory, &mut observed)?;
    let mut diagnostics = expected
        .difference(&observed)
        .map(|missing| format!("missing-run-member:{missing}"))
        .chain(observed.difference(&expected).map(|extra| format!("unexpected-run-member:{extra}")))
        .collect::<Vec<_>>();
    for path in &expected {
        let absolute = run_directory.join(path);
        if absolute.exists() {
            ensure_regular_file(&absolute)?;
        }
    }
    diagnostics.sort();
    debug_assert!(!expected.is_empty());
    debug_assert!(require_companion || !expected.contains(VERIFICATION_FILE));
    Ok(diagnostics)
}

pub(super) fn expected_members() -> std::collections::BTreeSet<String> {
    let members = [
        HANDOFF_FILE,
        LISTENER_START_FILE,
        CLIENT_START_FILE,
        LISTENER_TERMINAL_FILE,
        CLIENT_TERMINAL_FILE,
        CLEANUP_FILE,
        PARENT_RUN_FILE,
        VERIFICATION_FILE,
        INDEX_FILE,
        PAYLOAD_INPUT_FILE,
        REQUEST_INPUT_FILE,
        LISTENER_LOG_FILE,
        CLIENT_LOG_FILE,
    ];
    debug_assert_eq!(members.len(), EXPECTED_MEMBER_COUNT);
    members.into_iter().map(str::to_string).collect()
}

pub(super) fn collect_relative_files(
    root: &std::path::Path,
    current: &std::path::Path,
    output: &mut std::collections::BTreeSet<String>,
) -> crate::failures::Result<()> {
    let mut pending = vec![current.to_path_buf()];
    while let Some(directory) = pending.pop() {
        if output.len() > MAX_RUN_FILES {
            return Err(crate::failures::Failure::invalid_harness(
                "distinct-process run directory file count exceeds bound",
            ));
        }
        for entry in std::fs::read_dir(&directory).map_err(crate::failures::Failure::from)? {
            let entry = entry.map_err(crate::failures::Failure::from)?;
            let file_type = entry.file_type().map_err(crate::failures::Failure::from)?;
            if file_type.is_symlink() {
                return Err(crate::failures::Failure::invalid_harness(
                    "distinct-process run directory must not contain symlinks",
                ));
            }
            if file_type.is_dir() {
                pending.push(entry.path());
            } else if file_type.is_file() {
                let relative = entry
                    .path()
                    .strip_prefix(root)
                    .map_err(|error| {
                        crate::failures::Failure::invalid_harness(format!("run path strip failed: {error}"))
                    })?
                    .to_string_lossy()
                    .into_owned();
                output.insert(relative);
            } else {
                return Err(crate::failures::Failure::invalid_harness(
                    "distinct-process run directory contains a non-regular entry",
                ));
            }
        }
    }
    debug_assert!(pending.is_empty());
    debug_assert!(output.len() <= MAX_RUN_FILES);
    Ok(())
}

pub(super) fn ensure_regular_file(path: &std::path::Path) -> crate::failures::Result<()> {
    let metadata = std::fs::symlink_metadata(path).map_err(crate::failures::Failure::from)?;
    if !metadata.file_type().is_file() {
        return Err(crate::failures::Failure::invalid_harness(format!(
            "distinct-process artifact is not a regular file: {}",
            path.display()
        )));
    }
    if metadata.len() > MAX_ARTIFACT_BYTES {
        return Err(crate::failures::Failure::invalid_harness(format!(
            "distinct-process artifact exceeds {MAX_ARTIFACT_BYTES} bytes: {}",
            path.display()
        )));
    }
    Ok(())
}

pub(super) struct HashDomain<'a>(pub(super) &'a str);

pub(super) fn invocation_ref(role: &str) -> String {
    text_ref(HashDomain(INVOCATION_DOMAIN), role)
}

pub(super) fn command_profile_ref(role: &str) -> String {
    text_ref(HashDomain(COMMAND_PROFILE_DOMAIN), role)
}

pub(super) fn text_ref(domain: HashDomain<'_>, text: &str) -> String {
    let mut hasher = blake3::Hasher::new();
    hasher.update(domain.0.as_bytes());
    hasher.update(text.as_bytes());
    format!("blake3:{}", hasher.finalize().to_hex())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    pub(super) fn fixed_membership_remains_bounded() {
        assert_eq!(expected_members().len(), EXPECTED_MEMBER_COUNT);
    }
}
