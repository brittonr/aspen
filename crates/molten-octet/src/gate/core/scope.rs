use super::super::*;

pub(in super::super) fn source_check_requirement_value(
    target: SourceCheckTarget<'_>,
    source_scope: &[String],
    expected: Option<&ExpectedMetadata>,
    checks: &[Check],
) -> IoValue {
    record("octet-source-gate-requirement-v1", vec![
        string(molten_preserves_shell::OCTET_SOURCE_GATE_REQUIREMENT_SCHEMA),
        record("consumer", vec![string(target.consumer)]),
        record("subject", vec![string(target.subject_ref)]),
        record("required-profile", vec![string(STRICT_PROFILE)]),
        record("source-scope", vec![sequence(source_scope.iter().map(string).collect())]),
        record("current-config", vec![optional_ref(expected.map(|metadata| metadata.config_hash.as_str()))]),
        record("current-profile", vec![optional_ref(expected.map(|metadata| metadata.profile_hash.as_str()))]),
        record("required-evidence", vec![sequence(vec![
            string("status"),
            string("summary"),
            string("structured-findings"),
            string("object-corpus"),
            string("fingerprint"),
        ])]),
        record("freshness", vec![string("same-workspace-metadata")]),
        checks_value(checks),
    ])
}

pub(in super::super) fn source_scope_in_configured_inventory(source_scope: &[String]) -> bool {
    source_scope
        .iter()
        .all(|required| SOURCE_GATE_SOURCE_SCOPE_PATHS.iter().any(|configured| configured == &required.as_str()))
}

pub fn default_source_scope(consumer: &str) -> Result<Vec<String>> {
    let scope = match consumer {
        "node-startup" => vec!["src/main.rs", "src/node/runtime.rs", "src/octet/gate.rs"],
        "job-remote-admission" => vec!["src/job/dag.rs", "src/main.rs", "src/octet/gate.rs"],
        "upgrade-plan" => vec!["src/main.rs", "src/octet/gate.rs", "src/upgrades/mod.rs"],
        "node-control-gate" => vec![
            "src/main.rs",
            "src/node/daemon.rs",
            "src/node/runtime.rs",
            "src/octet/gate.rs",
        ],
        // r[impl molten.evidence_gates.release_promote_requires_canonical_receipts]
        "release-promotion" => vec!["src/main.rs", "src/octet/gate.rs"],
        other => return Err(Failure::invalid_harness(format!("unsupported octet source-gate consumer {other}"))),
    };
    Ok(scope.into_iter().map(ToOwned::to_owned).collect())
}

/// Root `Cargo.toml` and `dylint.toml` of the workspace this executable was compiled from.
pub(in super::super) const BUILT_CARGO_MANIFEST: &str =
    include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../Cargo.toml"));
pub(in super::super) const BUILT_DYLINT_POLICY: &str =
    include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../dylint.toml"));

/// The Octet configuration of the workspace this executable was compiled from.
///
/// The node control gate and scan-mode startup, which run inside a node, and the rewrite, remote
/// job admission and upgrade-planning commands validate gate receipts against it, so none of them
/// reads workspace files from its working directory. Release promotion instead validates against
/// the candidate root it names (`verify_candidate_lint_check`).
// r[impl molten.octet_source_gate_receipt_validation.spec.built_workspace_identity]
pub(in super::super) fn built_workspace() -> WorkspaceSnapshot {
    pinned_workspace_snapshot().unwrap_or_else(|| {
        root_files_snapshot(RootManifestFiles {
            cargo: BUILT_CARGO_MANIFEST,
            dylint: BUILT_DYLINT_POLICY,
        })
    })
}

/// The hash entries `capture_workspace` derives from live root files, over the given bytes.
pub(in super::super) fn root_files_snapshot(files: RootManifestFiles<'_>) -> WorkspaceSnapshot {
    let entry = |path: &str, bytes: &str| LintFileHashEntry {
        hash: b3_ref_from_bytes(bytes.as_bytes()).ok(),
        path: path.to_string(),
    };
    WorkspaceSnapshot {
        manifest_path: PathBuf::from("Cargo.toml"),
        manifest: files.cargo.to_string(),
        files: vec![entry("Cargo.toml", files.cargo), entry("dylint.toml", files.dylint)],
    }
}

/// The pinned root files, which stand in for both the live and the built workspace.
#[cfg(any(test, feature = "test-fixtures"))]
pub(in super::super) fn pinned_workspace_snapshot() -> Option<WorkspaceSnapshot> {
    manifest_override::current().map(|pinned| {
        root_files_snapshot(RootManifestFiles {
            cargo: pinned.cargo,
            dylint: pinned.dylint,
        })
    })
}

#[cfg(not(any(test, feature = "test-fixtures")))]
pub(in super::super) fn pinned_workspace_snapshot() -> Option<WorkspaceSnapshot> {
    None
}

/// Test-only workspace for one thread. The clean Octet gate fixture and source-gate validation
/// hash the root `Cargo.toml` and `dylint.toml`, so a parity pin captured against an earlier
/// manifest installs that manifest's bytes here in place of both the working directory's files and
/// the files the executable was built from; every other test keeps observing those, and production
/// builds never compile this.
#[cfg(any(test, feature = "test-fixtures"))]
#[doc(hidden)]
pub mod manifest_override {
    /// Root `Cargo.toml` and `dylint.toml` bytes that stand in for the working directory's.
    #[derive(Debug, Clone, Copy)]
    pub struct RootFiles {
        pub cargo: &'static str,
        pub dylint: &'static str,
    }

    thread_local! {
        static PINNED: std::cell::Cell<Option<RootFiles>> = const { std::cell::Cell::new(None) };
    }

    /// Restores the live working directory for this thread on drop.
    #[must_use = "the pin lasts only while the guard is alive"]
    pub struct PinGuard(());

    impl Drop for PinGuard {
        fn drop(&mut self) {
            PINNED.with(|slot| slot.set(None));
        }
    }

    /// Pins the root files this thread's gate fixture and validation observe until the guard drops.
    pub fn pin(files: RootFiles) -> PinGuard {
        PINNED.with(|slot| slot.set(Some(files)));
        PinGuard(())
    }

    pub(super) fn current() -> Option<RootFiles> {
        PINNED.with(std::cell::Cell::get)
    }
}
