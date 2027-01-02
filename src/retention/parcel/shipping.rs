//! Candidate bundle export: copy the explained artifacts, profile the disclosure, and seal the
//! members.
// r[impl molten.resources.no_std_retention_and_resources_kernels]

#[derive(Debug, Clone, Copy)]
pub struct CandidateBundleExportInput<'a, Root: ?Sized = std::path::Path> {
    pub root: &'a Root,
    pub explain_value: &'a dyn super::super::bridge::ArtifactValue,
    pub out: &'a std::path::Path,
    pub profile: molten_retention_core::review::disclosure::CandidateBundleExportProfile,
}

pub fn export_candidate_bundle(
    input: CandidateBundleExportInput<'_>,
) -> crate::failures::Result<molten_retention_core::review::manifest::CandidateBundle> {
    let retention_root = super::super::stockroom::open_capability_retention_root(input.root)?;
    let bundle_root = crate::local_store::ArtifactStoreRoot::open(input.out)?;
    export_candidate_bundle_with_roots(&retention_root, &bundle_root, input.explain_value, input.profile)
}

pub fn export_candidate_bundle_with_roots(
    retention_root: &super::super::CapabilityRetentionRoot,
    bundle_root: &crate::local_store::ArtifactStoreRoot,
    explain_value: &dyn super::super::bridge::ArtifactValue,
    profile: molten_retention_core::review::disclosure::CandidateBundleExportProfile,
) -> crate::failures::Result<molten_retention_core::review::manifest::CandidateBundle> {
    let explain = molten_retention_core::review::survey::parse_candidate_explain(&explain_value.packed()?)?;
    bundle_root.root().create_dir_all(&super::layout::bundle_path("artifacts")?)?;
    super::layout::write_value(bundle_root, &super::layout::bundle_path("explain.preserves")?, &explain.value)?;
    let store = super::super::stockroom::Shelf(retention_root);
    let (artifact_refs, diagnostics) = super::copying::export_groups(&store, bundle_root, &explain)?;
    let bundle = molten_retention_core::review::manifest::candidate_bundle(&explain, &artifact_refs, &diagnostics)?;
    super::layout::write_value(bundle_root, &super::layout::bundle_path("bundle.preserves")?, &bundle.value)?;
    let disclosure = profile_disclosure(bundle_root, profile, &bundle)?;
    super::layout::write_value(
        bundle_root,
        &super::layout::bundle_path(super::layout::PROFILE_FILE)?,
        &disclosure.value,
    )?;
    if profile == molten_retention_core::review::disclosure::CandidateBundleExportProfile::Diagnostic {
        write_redacted_view(bundle_root, &bundle)?;
    }
    super::seal::finalize(bundle_root)?;
    debug_assert!(!bundle.bundle_ref.is_empty());
    debug_assert!(u64::try_from(artifact_refs.len()).is_ok_and(|n| n <= molten_retention_core::vocab::MAX_REFS));
    Ok(bundle)
}

/// The disclosure profile of the export: the bundle, then the explanation and every artifact file
/// a non-internal profile scans, each scanned as soon as it is read, in listing order.
fn profile_disclosure(
    bundle_root: &crate::local_store::ArtifactStoreRoot,
    profile: molten_retention_core::review::disclosure::CandidateBundleExportProfile,
    bundle: &molten_retention_core::review::manifest::CandidateBundle,
) -> crate::failures::Result<molten_retention_core::review::disclosure::CandidateBundleProfile> {
    let mut scan = molten_retention_core::review::disclosure::ExportScan::start(profile, bundle)?;
    if !scan.scans_members() {
        return Ok(scan.finish()?);
    }
    let explain = super::layout::read_value(bundle_root, &super::layout::bundle_path("explain.preserves")?)?;
    scan.scan("/explain", &explain)?;
    if !bundle_root.root().try_exists(&super::layout::bundle_path("artifacts")?)? {
        return Ok(scan.finish()?);
    }
    for directory in molten_retention_core::review::manifest::ARTIFACT_DIRS {
        for (name, path) in super::layout::artifact_files(bundle_root, directory)? {
            let value = super::layout::read_value(bundle_root, &path)?;
            scan.scan(&format!("/artifacts/{directory}/{name}"), &value)?;
        }
    }
    Ok(scan.finish()?)
}

/// Writes the redacted copies a diagnostic export carries under `redacted/`.
fn write_redacted_view(
    bundle_root: &crate::local_store::ArtifactStoreRoot,
    bundle: &molten_retention_core::review::manifest::CandidateBundle,
) -> crate::failures::Result<()> {
    let mut markers = Vec::new();
    for (file, path) in [("bundle.preserves", "/bundle"), ("explain.preserves", "/explain")] {
        let value = super::layout::read_value(bundle_root, &super::layout::bundle_path(file)?)?;
        let redacted = molten_retention_core::review::scrub::redacted_value(
            &value,
            molten_retention_core::review::scrub::BundleScanTarget {
                path,
                bundle_ref: &bundle.bundle_ref,
            },
            &mut markers,
        )?;
        let target = super::layout::bundle_path(&format!("{}/{file}", super::layout::REDACTED_DIR))?;
        super::layout::write_value(bundle_root, &target, &redacted)?;
    }
    write_redacted_artifacts(bundle_root, bundle, &mut markers)
}

fn write_redacted_artifacts(
    bundle_root: &crate::local_store::ArtifactStoreRoot,
    bundle: &molten_retention_core::review::manifest::CandidateBundle,
    markers: &mut Vec<String>,
) -> crate::failures::Result<()> {
    for directory in molten_retention_core::review::manifest::ARTIFACT_DIRS {
        for (name, path) in super::layout::artifact_files(bundle_root, directory)? {
            let value = super::layout::read_value(bundle_root, &path)?;
            let scan_path = format!("/artifacts/{directory}/{name}");
            let redacted = molten_retention_core::review::scrub::redacted_value(
                &value,
                molten_retention_core::review::scrub::BundleScanTarget {
                    path: &scan_path,
                    bundle_ref: &bundle.bundle_ref,
                },
                markers,
            )?;
            let target = format!("{}/artifacts/{directory}/{name}", super::layout::REDACTED_DIR);
            super::layout::write_value(bundle_root, &super::layout::bundle_path(&target)?, &redacted)?;
        }
    }
    Ok(())
}
