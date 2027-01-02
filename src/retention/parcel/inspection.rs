//! Candidate bundle verification: the sealed members, the manifest, and every artifact file.
// r[impl molten.resources.no_std_retention_and_resources_kernels]

const DIAGNOSTICS: &str = "retention bundle verify diagnostics";

#[derive(Debug, Clone, Copy)]
pub struct CandidateBundleVerifyInput<'a, Root: ?Sized = std::path::Path> {
    pub bundle_dir: &'a Root,
}

pub fn verify_candidate_bundle(
    input: CandidateBundleVerifyInput<'_>,
) -> crate::failures::Result<molten_retention_core::review::attest::CandidateBundleVerify> {
    let bundle_root = crate::local_store::ArtifactStoreRoot::open(input.bundle_dir)?;
    verify_candidate_bundle_with_root(CandidateBundleVerifyInput {
        bundle_dir: &bundle_root,
    })
}

pub fn verify_candidate_bundle_with_root(
    input: CandidateBundleVerifyInput<'_, crate::local_store::ArtifactStoreRoot>,
) -> crate::failures::Result<molten_retention_core::review::attest::CandidateBundleVerify> {
    let root = input.bundle_dir;
    let sealing = super::seal::verify(root)
        .err()
        .map(|error| format!("retention-bundle-materialization-receipt-invalid:{error}"));
    let bundle_value = super::layout::read_value(root, &super::layout::bundle_path("bundle.preserves")?)?;
    let bundle = molten_retention_core::review::manifest::parse_candidate_bundle(&bundle_value)?;
    let explain_value = super::layout::read_value(root, &super::layout::bundle_path("explain.preserves")?)?;
    let explain = molten_retention_core::review::survey::parse_candidate_explain(&explain_value)?;
    let mut diagnostics = Vec::new();
    if let Some(diagnostic) = sealing {
        note(&mut diagnostics, diagnostic)?;
    }
    molten_retention_core::review::attest::bundle_scope_diagnostics(&bundle, &explain, &mut diagnostics)?;
    let expected_refs = molten_retention_core::review::manifest::expected_refs(&bundle)?;
    let expected =
        molten_retention_core::review::attest::expected_ref_notes(&bundle, &expected_refs, &mut diagnostics)?;
    let mut file_refs = Vec::new();
    scan_artifact_files(root, &expected, &mut file_refs, &mut diagnostics)?;
    verify_artifact_groups(root, &bundle, &mut diagnostics)?;
    file_refs.sort();
    diagnostics.sort();
    diagnostics.dedup();
    molten_retention_core::review::attest::file_ref_notes(&bundle, &file_refs, &mut diagnostics)?;
    diagnostics.sort();
    diagnostics.dedup();
    let decision = molten_retention_core::vocab::GateVerdict::from_diagnostics(&diagnostics).as_str();
    debug_assert!(!decision.is_empty());
    debug_assert!(diagnostics.windows(2).all(|pair| pair[0] < pair[1]));
    Ok(molten_retention_core::review::attest::candidate_bundle_verify(
        &bundle,
        decision,
        &file_refs,
        &diagnostics,
    )?)
}

fn note(
    diagnostics: &mut impl crate::bounded::VecSink<String>,
    diagnostic: impl Into<String>,
) -> crate::failures::Result<()> {
    Ok(molten_retention_core::guard::push_note(diagnostics, diagnostic.into(), DIAGNOSTICS)?)
}

/// Every file under `artifacts/`, checked against the expected refs and for duplicates.
fn scan_artifact_files<S: crate::bounded::VecSink<String>>(
    root: &crate::local_store::ArtifactStoreRoot,
    expected: &std::collections::BTreeSet<String>,
    file_refs: &mut S,
    diagnostics: &mut S,
) -> crate::failures::Result<()> {
    let artifact_dir = super::layout::bundle_path("artifacts")?;
    if !root.root().try_exists(&artifact_dir)? {
        return note(diagnostics, "retention-bundle-artifacts-dir-missing");
    }
    let mut seen_files = std::collections::BTreeSet::new();
    for entry in root.root().list_entries(&artifact_dir)? {
        if entry.kind != crate::local_store::MemberKind::Directory {
            note(diagnostics, "retention-bundle-unexpected-artifact-root-entry")?;
            continue;
        }
        if !molten_retention_core::review::manifest::ARTIFACT_DIRS.contains(&entry.name.as_str()) {
            note(diagnostics, "retention-bundle-unexpected-artifact-dir")?;
            continue;
        }
        let mut scan = GroupScan {
            expected,
            file_refs: &mut *file_refs,
            diagnostics: &mut *diagnostics,
            seen_files: &mut seen_files,
        };
        scan.group(root, &entry.name)?;
    }
    debug_assert!(expected.iter().all(|reference| !reference.is_empty()));
    debug_assert!(seen_files.iter().all(|entry| !entry.is_empty()));
    Ok(())
}

/// The running state of one artifact directory scan.
struct GroupScan<'a, S> {
    expected: &'a std::collections::BTreeSet<String>,
    file_refs: &'a mut S,
    diagnostics: &'a mut S,
    seen_files: &'a mut std::collections::BTreeSet<String>,
}

impl<S> GroupScan<'_, S>
where S: crate::bounded::VecSink<String>
{
    fn group(&mut self, root: &crate::local_store::ArtifactStoreRoot, directory: &str) -> crate::failures::Result<()> {
        let group_dir = super::layout::bundle_path(&format!("artifacts/{directory}"))?;
        for entry in root.root().list_entries(&group_dir)? {
            if entry.kind != crate::local_store::MemberKind::File || !entry.name.ends_with(".preserves") {
                note(self.diagnostics, format!("retention-bundle-unexpected-artifact-entry:{directory}"))?;
                continue;
            }
            match super::layout::read_value(root, &entry.path) {
                Ok(value) => self.file(directory, molten_preserves_core::build::canonical_hash(&value))?,
                Err(_) => note(self.diagnostics, format!("retention-bundle-unreadable-file:{directory}"))?,
            }
        }
        Ok(())
    }

    fn file(&mut self, directory: &str, actual_ref: String) -> crate::failures::Result<()> {
        if !self.seen_files.insert(actual_ref.clone()) {
            note(self.diagnostics, format!("retention-bundle-duplicate-file-ref:{actual_ref}"))?;
        }
        if !self.expected.contains(&actual_ref) {
            note(self.diagnostics, format!("retention-bundle-unreferenced-file:{directory}:{actual_ref}"))?;
        }
        let maximum = molten_retention_core::vocab::MAX_REFS;
        Ok(molten_retention_core::guard::push_bounded(
            self.file_refs,
            actual_ref,
            maximum,
            "retention bundle file refs",
        )?)
    }
}

/// Every listed artifact exists, hashes to its ref, and parses as its directory's kind.
fn verify_artifact_groups(
    root: &crate::local_store::ArtifactStoreRoot,
    bundle: &molten_retention_core::review::manifest::CandidateBundle,
    diagnostics: &mut impl crate::bounded::VecSink<String>,
) -> crate::failures::Result<()> {
    let groups: [(&str, &[String]); 6] = [
        ("gc-plans", &bundle.gc_plan_refs),
        ("gc-applies", &bundle.gc_apply_refs),
        ("gc-executes", &bundle.gc_execution_refs),
        ("gc-audits", &bundle.gc_audit_refs),
        ("receipts", &bundle.retention_receipt_refs),
        ("tombstones", &bundle.tombstone_refs),
    ];
    for (directory, refs) in groups {
        for reference in refs {
            verify_listed_file(root, super::layout::ArtifactDir(directory), reference, diagnostics)?;
        }
    }
    Ok(())
}

fn verify_listed_file(
    root: &crate::local_store::ArtifactStoreRoot,
    directory: super::layout::ArtifactDir<'_>,
    reference: &str,
    diagnostics: &mut impl crate::bounded::VecSink<String>,
) -> crate::failures::Result<()> {
    let path = super::layout::artifact_path(directory, reference)?;
    let directory = directory.0;
    if !root.root().try_exists(&path)? {
        return note(diagnostics, format!("retention-bundle-missing-file:{directory}:{reference}"));
    }
    let Ok(value) = super::layout::read_value(root, &path) else {
        return note(diagnostics, format!("retention-bundle-unreadable-file:{directory}"));
    };
    let actual_ref = molten_preserves_core::build::canonical_hash(&value);
    if actual_ref != reference {
        return note(diagnostics, format!("retention-bundle-tampered-file:{directory}:{reference}:{actual_ref}"));
    }
    if !molten_retention_core::review::attest::artifact_kind_matches(directory, &value) {
        note(diagnostics, format!("retention-bundle-kind-mismatch:{directory}:{reference}"))?;
    }
    Ok(())
}
