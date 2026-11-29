fn octet_source_gate_requirement_value(
    consumer: &str,
    subject_ref: &str,
    source_scope: &[String],
    expected: Option<&ExpectedMetadata>,
    checks: &[Check],
) -> IoValue {
    record("octet-source-gate-requirement-v1", vec![
        string(crate::preserves_rail::OCTET_SOURCE_GATE_REQUIREMENT_SCHEMA),
        record("consumer", vec![string(consumer)]),
        record("subject", vec![string(subject_ref)]),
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

fn source_scope_in_configured_inventory(source_scope: &[String]) -> bool {
    source_scope.iter().all(|required| {
        SOURCE_GATE_SOURCE_SCOPE_PATHS
            .iter()
            .any(|configured| configured == &required.as_str())
    })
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
        other => return Err(MoltenError::invalid_harness(format!("unsupported octet source-gate consumer {other}"))),
    };
    Ok(scope.into_iter().map(ToOwned::to_owned).collect())
}

#[cfg(test)]
mod tests {
    include!(concat!(env!("CARGO_MANIFEST_DIR"), "/src/octet/parts/gate/tests/m000/p000/body.rs"));
    include!(concat!(env!("CARGO_MANIFEST_DIR"), "/src/octet/parts/gate/tests/m000/p003/body.rs"));
    include!(concat!(env!("CARGO_MANIFEST_DIR"), "/src/octet/parts/gate/tests/m000/p001/body.rs"));
    include!(concat!(env!("CARGO_MANIFEST_DIR"), "/src/octet/parts/gate/tests/m000/p002/body.rs"));
}

/// Test-only workspace for one thread. The clean Octet gate fixture and source-gate validation
/// hash the root `Cargo.toml` and `dylint.toml`, so a parity pin captured against an earlier
/// manifest installs that manifest's bytes here instead of reading the working directory; every
/// other test keeps observing the live files, and production builds never compile this.
#[cfg(test)]
pub(crate) mod manifest_override {
    /// Root `Cargo.toml` and `dylint.toml` bytes that stand in for the working directory's.
    #[derive(Debug, Clone, Copy)]
    pub(crate) struct RootFiles {
        pub(crate) cargo: &'static str,
        pub(crate) dylint: &'static str,
    }

    thread_local! {
        static PINNED: std::cell::Cell<Option<RootFiles>> = const { std::cell::Cell::new(None) };
    }

    /// Restores the live working directory for this thread on drop.
    #[must_use = "the pin lasts only while the guard is alive"]
    pub(crate) struct PinGuard(());

    impl Drop for PinGuard {
        fn drop(&mut self) {
            PINNED.with(|slot| slot.set(None));
        }
    }

    /// Pins the root files this thread's gate fixture and validation observe until the guard drops.
    pub(crate) fn pin(files: RootFiles) -> PinGuard {
        PINNED.with(|slot| slot.set(Some(files)));
        PinGuard(())
    }

    pub(super) fn current() -> Option<RootFiles> {
        PINNED.with(std::cell::Cell::get)
    }
}

/// The pinned root files, with the hash entries `capture_workspace` derives from the live files.
#[cfg(test)]
fn pinned_workspace_snapshot() -> Option<WorkspaceSnapshot> {
    let pinned = manifest_override::current()?;
    let entry = |path: &str, bytes: &str| OctetFileHashEntry {
        hash: b3_ref_from_bytes(bytes.as_bytes()).ok(),
        path: path.to_string(),
    };
    Some(WorkspaceSnapshot {
        manifest_path: PathBuf::from("Cargo.toml"),
        manifest: pinned.cargo.to_string(),
        files: vec![entry("Cargo.toml", pinned.cargo), entry("dylint.toml", pinned.dylint)],
    })
}

#[cfg(not(test))]
fn pinned_workspace_snapshot() -> Option<WorkspaceSnapshot> {
    None
}
