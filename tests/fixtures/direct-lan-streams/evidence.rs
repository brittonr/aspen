fn reference(label: &str) -> molten::fabric::BoundaryResult<String> {
    molten::codec::canonical_hash(&molten::codec::record("direct-stream-test-input-v1", vec![
        molten::codec::string(label),
    ])).map_err(molten::fabric::BoundaryError::from)
}

fn canonical_output(path: &std::path::Path, evidence: &molten::fabric_transport::direct::Evidence) -> TestResult {
    let bytes = molten::codec::canonical_bytes(&evidence.value)?;
    let parsed = molten::codec::parse_canonical_bytes(&bytes)?;
    assert_eq!(parsed, evidence.value);
    assert_eq!(molten::codec::canonical_hash(&parsed)?, evidence.evidence_ref);
    std::fs::write(path, bytes)?;
    Ok(())
}

struct RetainSpec<'a> {
    root: &'a std::path::Path,
    case: &'a str,
    output: Option<&'a std::path::Path>,
    claim: &'a str,
}

/// `claim` names what the retained child output is: same-host fixture output, or one case of a
/// two-host run whose run manifest binds both hosts.
fn retain_evidence(spec: RetainSpec<'_>) -> TestResult {
    let RetainSpec { root, case, output, claim } = spec;
    let Some(output) = output else {
        return Ok(());
    };
    if output.exists() {
        let metadata = std::fs::symlink_metadata(output)?;
        if !metadata.is_dir() || metadata.file_type().is_symlink() {
            return Err("direct evidence root must be an explicit real directory".into());
        }
    } else {
        std::fs::create_dir_all(output)?;
    }
    let target = output.join(case);
    // Each run/case is create-only. Never overwrite or merge stale successful evidence.
    std::fs::create_dir(&target)?;
    std::fs::set_permissions(&target, std::fs::Permissions::from_mode(0o700))?;
    let names = ["listener-evidence.preserves", "client-evidence.preserves"];
    let mut artifacts = Vec::with_capacity(names.len());
    for name in names {
        let source = root.join(name);
        if !source.exists() {
            continue;
        }
        let bytes = std::fs::read(&source)?;
        if bytes.len() as u64 > MAX_ARTIFACT_BYTES {
            return Err("native stream evidence exceeded retention bound".into());
        }
        let value = molten::codec::parse_canonical_bytes(&bytes)?;
        std::fs::write(target.join(name), &bytes)?;
        std::fs::set_permissions(target.join(name), std::fs::Permissions::from_mode(0o600))?;
        artifacts.push(molten::codec::record("artifact", vec![
            molten::codec::string(name),
            molten::codec::string(molten::codec::canonical_hash(&value)?),
        ]));
    }
    let index = molten::codec::record("fabric-direct-stream-retained-index-v1", vec![
        molten::codec::string(case),
        molten::codec::sequence(artifacts),
        molten::codec::string(claim),
    ]);
    debug_assert!(target.is_dir());
    debug_assert!(index.is_record());
    std::fs::write(target.join("artifact-index.preserves"), molten::codec::canonical_bytes(&index)?)?;
    Ok(())
}
