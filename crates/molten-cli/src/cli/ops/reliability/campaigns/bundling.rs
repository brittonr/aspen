//! Assembles and verifies a `molten.production-evidence-bundle.v1` over retained run artifacts,
//! authenticated against the exported environment declaration's keys. The validation is pure; this
//! shell only reads bounded regular files beneath one root, never following a symlink, and writes
//! the bundle. A bundle is evidence, not production admission.

type Declaration = molten::live_reliability::campaign::bundle::Declaration;

pub(in super::super) struct AssemblePaths {
    pub(in super::super) input: std::path::PathBuf,
    pub(in super::super) declaration: std::path::PathBuf,
    pub(in super::super) root: std::path::PathBuf,
    pub(in super::super) out: std::path::PathBuf,
}

pub(in super::super) struct VerifyPaths {
    pub(in super::super) path: std::path::PathBuf,
    pub(in super::super) declaration: std::path::PathBuf,
    pub(in super::super) root: std::path::PathBuf,
}

pub(in super::super) struct PolicyEvidencePaths {
    pub(in super::super) policy: std::path::PathBuf,
    pub(in super::super) declaration: std::path::PathBuf,
    pub(in super::super) bundles: Vec<std::path::PathBuf>,
    pub(in super::super) root: std::path::PathBuf,
}

/// Digests the artifacts `input` lists beneath `root`, re-judges them against the environment
/// declaration at `declaration`, writes the bundle to `out`, and prints the `evidence.<class>` ref.
pub(in super::super) fn assemble(paths: AssemblePaths) -> molten::failures::Result<()> {
    let AssemblePaths {
        input,
        declaration,
        root,
        out,
    } = paths;
    let request: molten::live_reliability::campaign::bundle::Input = super::super::read(&input)?;
    let declaration = declared(&declaration)?;
    let root = open_root(&root)?;
    let mut failure = None;
    let outcome = molten::live_reliability::campaign::bundle::assemble(&request, &declaration, &mut |path: &str| {
        artifact(&root, path, &mut failure)
    });
    let assembled = outcome.map_err(|issue| denied(issue, failure.take()))?;
    super::super::write(&out, &assembled.bundle)?;
    println!("evidence.{} = {}", assembled.bundle.class, assembled.evidence_ref);
    Ok(())
}

/// Re-reads every artifact of the bundle at `path` beneath `root`, re-runs every validation
/// against the environment declaration at `declaration`, and prints the ref.
pub(in super::super) fn verify(paths: VerifyPaths) -> molten::failures::Result<()> {
    let VerifyPaths {
        path,
        declaration,
        root,
    } = paths;
    let document: molten::live_reliability::campaign::bundle::Digested = super::super::read(&path)?;
    let evidence_ref = reverify(&document, &declared(&declaration)?, &open_root(&root)?)?;
    println!("evidence.{} = {evidence_ref}", document.class);
    Ok(())
}

/// Re-verifies every bundle beneath `root` against the environment declaration at `declaration`,
/// re-judging each run's retained content, then checks that the declaration is the policy's failure
/// model and the bundles exactly the evidence the exported `policy` binds, each assembled for its
/// environment and startup source binding. Prints the outcome; any finding is an error.
// r[impl molten.fabric_consistency.production_evidence_binding]
// r[impl molten.fabric_consistency.production_evidence_content]
// r[impl molten.fabric_consistency.production_evidence_keys]
pub(in super::super) fn verify_policy_evidence(paths: PolicyEvidencePaths) -> molten::failures::Result<()> {
    let PolicyEvidencePaths {
        policy,
        declaration,
        bundles,
        root,
    } = paths;
    let value = molten::fabric_consistency::raft::source::canonical_value(
        &super::super::deploying::bounded_input(&policy)?,
        "environment policy",
    )?;
    let policy = molten_coordination_core::roster::parse_consensus_engine_production_policy(&value)
        .map_err(molten::failures::Failure::from_kernel)?;
    let declaration = declared(&declaration)?;
    // The keys every bundle is judged against must be the policy's own: a declaration that is not
    // its failure model is reported before any bundle is re-verified against it.
    if let Some(diagnostic) =
        molten::live_reliability::campaign::coverage::declaration_diagnostic(&policy, &declaration)
    {
        return report(&policy, &declaration, Vec::new(), vec![diagnostic]);
    }
    let root = open_root(&root)?;
    let documents = bundles
        .iter()
        .map(|path| super::super::read::<molten::live_reliability::campaign::bundle::Digested>(path))
        .collect::<molten::failures::Result<Vec<_>>>()?;
    let refs = documents
        .iter()
        .map(|document| reverify(document, &declaration, &root))
        .collect::<molten::failures::Result<Vec<_>>>()?;
    let verified = documents
        .iter()
        .zip(&refs)
        .map(|(bundle, evidence_ref)| molten::live_reliability::campaign::coverage::Verified {
            bundle,
            evidence_ref: evidence_ref.as_str(),
        })
        .collect::<Vec<_>>();
    let diagnostics = molten::live_reliability::campaign::coverage::diagnostics(&policy, &verified);
    debug_assert_eq!(documents.len(), refs.len());
    debug_assert_eq!(verified.len(), documents.len());
    let bundles = documents.iter().zip(&refs).map(|(bundle, evidence_ref)| {
        serde_json::json!({
            "class": bundle.class, "evidence_ref": evidence_ref, "binding_ref": bundle.binding_ref,
        })
    });
    report(&policy, &declaration, bundles.collect(), diagnostics)
}

/// Prints the evidence check's outcome; any diagnostic is an error.
fn report(
    policy: &molten_coordination_core::roster::ConsensusEngineProductionPolicy,
    declaration: &Declaration,
    bundles: Vec<serde_json::Value>,
    diagnostics: Vec<String>,
) -> molten::failures::Result<()> {
    super::super::deploying::print_json(&serde_json::json!({
        "policy_ref": policy.policy_ref,
        "environment": policy.environment,
        "source_binding_ref": policy.source_binding_ref,
        "declaration_ref": declaration.declaration_ref,
        "bundles": bundles,
        "diagnostics": diagnostics,
    }))?;
    if !diagnostics.is_empty() {
        return Err(molten::failures::Failure::invalid_harness("policy-evidence-denied"));
    }
    Ok(())
}

/// The exported environment declaration (`nickel export --format json`) and its ref.
fn declared(path: &std::path::Path) -> molten::failures::Result<Declaration> {
    let document: serde_json::Value = super::super::read(path)?;
    molten::fabric_consistency::raft::source::parse_declaration(&document)
}

/// Re-reads every artifact of `document` beneath `root` and re-runs every validation.
fn reverify(
    document: &molten::live_reliability::campaign::bundle::Digested,
    declaration: &Declaration,
    root: &cap_std::fs::Dir,
) -> molten::failures::Result<String> {
    let mut failure = None;
    let outcome =
        molten::live_reliability::campaign::bundle::verify(document, declaration, &mut |artifact_path: &str| {
            artifact(root, artifact_path, &mut failure)
        });
    outcome.map_err(|issue| denied(issue, failure.take()))
}

fn open_root(root: &std::path::Path) -> molten::failures::Result<cap_std::fs::Dir> {
    cap_std::fs::Dir::open_ambient_dir(root, cap_std::ambient_authority()).map_err(molten::failures::Failure::from)
}

/// Keeps the I/O failure behind a read denial so the operator sees which artifact failed and why.
fn artifact(
    root: &cap_std::fs::Dir,
    path: &str,
    failure: &mut Option<molten::failures::Failure>,
) -> Result<Vec<u8>, molten::live_reliability::campaign::bundle::Issue> {
    read_artifact(root, path).map_err(|error| {
        *failure = Some(molten::failures::Failure::invalid_harness(format!("bundle artifact {path}: {error}")));
        molten::live_reliability::campaign::bundle::Issue::Read
    })
}

fn denied(
    issue: molten::live_reliability::campaign::bundle::Issue,
    failure: Option<molten::failures::Failure>,
) -> molten::failures::Failure {
    let detail = failure.map(|failure| format!(" ({failure})")).unwrap_or_default();
    molten::failures::Failure::invalid_harness(format!("bundle-denied:{issue}{detail}"))
}

/// Walks the already validated relative `path` one directory at a time without following a
/// symlink, then reads the final regular file.
fn read_artifact(root: &cap_std::fs::Dir, path: &str) -> molten::failures::Result<Vec<u8>> {
    use cap_fs_ext::DirExt;

    let (parents, name) = path.rsplit_once('/').unwrap_or(("", path));
    let mut directory: Option<cap_std::fs::Dir> = None;
    for component in parents.split('/').filter(|component| !component.is_empty()) {
        let parent = directory.as_ref().unwrap_or(root);
        directory = Some(parent.open_dir_nofollow(component).map_err(molten::failures::Failure::from)?);
    }
    member(directory.as_ref().unwrap_or(root), name)
}

/// One regular file, opened without following a symlink or blocking on a FIFO. At most one byte
/// past the bound is read, so the pure bundle check refuses an oversized artifact.
fn member(directory: &cap_std::fs::Dir, name: &str) -> molten::failures::Result<Vec<u8>> {
    use std::io::Read;

    use cap_fs_ext::OpenOptionsFollowExt;
    #[cfg(unix)]
    use cap_std::fs::OpenOptionsExt;

    let mut options = cap_std::fs::OpenOptions::new();
    options.read(true).follow(cap_fs_ext::FollowSymlinks::No);
    #[cfg(unix)]
    options.custom_flags(rustix::fs::OFlags::NONBLOCK.bits() as i32);
    let file = directory.open_with(name, &options).map_err(molten::failures::Failure::from)?;
    if !file.metadata().map_err(molten::failures::Failure::from)?.is_file() {
        return Err(molten::failures::Failure::invalid_harness(format!("{name} is not a regular file")));
    }
    let mut bytes = Vec::new();
    file.take(molten::live_reliability::campaign::bundle::MAX_ARTIFACT_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(molten::failures::Failure::from)?;
    Ok(bytes)
}
