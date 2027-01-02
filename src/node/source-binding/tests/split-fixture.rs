//! Test-only signed pair: a runtime output and its build attestation as real retained bytes, with
//! a recorded store standing in for signatures, closures and NAR identities.

pub(super) const RUNTIME: &str = "/nix/store/rrrrrrrrrrrrrrrrrrrrrrrrrrrrrrrr-molten-node-source-binding-v2";
pub(super) const ATTESTATION: &str =
    "/nix/store/rrrrrrrrrrrrrrrrrrrrrrrrrrrrrrrr-molten-node-source-binding-v2-attestation";
pub(super) const CANDIDATE: &str = "/nix/store/cccccccccccccccccccccccccccccccc-rust_molten-0.1.0";
pub(super) const GLIBC: &str = "/nix/store/gggggggggggggggggggggggggggggggg-glibc-2.42";
pub(super) const DERIVATION: &str = "/nix/store/dddddddddddddddddddddddddddddddd-rust_molten-0.1.0.drv";
pub(super) const LOADED: &str = "/nix/store/llllllllllllllllllllllllllllllll-libunlisted";

/// Recorded store facts: output directories, signed closures, NAR identities, rebuild outcome.
pub(super) struct RecordedStore {
    pub(super) outputs: std::collections::BTreeMap<std::path::PathBuf, std::path::PathBuf>,
    pub(super) closures: std::collections::BTreeMap<std::path::PathBuf, Vec<String>>,
    pub(super) nar: std::collections::BTreeMap<String, String>,
    pub(super) rebuild_matches: bool,
}

impl super::store::Store for RecordedStore {
    fn open(&self, output: &std::path::Path) -> crate::failures::Result<cap_std::fs::Dir> {
        let directory = self.outputs.get(output).ok_or_else(|| super::invalid("output is not in the store"))?;
        cap_std::fs::Dir::open_ambient_dir(directory, cap_std::ambient_authority())
            .map_err(crate::failures::Failure::from)
    }

    fn authenticate(&self, output: &std::path::Path) -> crate::failures::Result<Vec<String>> {
        self.closures
            .get(output)
            .cloned()
            .ok_or_else(|| super::invalid("output has no signature by the selected key"))
    }

    fn nar_refs(&self, paths: &[std::path::PathBuf]) -> crate::failures::Result<Vec<String>> {
        Ok(paths.iter().filter_map(|path| self.nar.get(path.to_string_lossy().as_ref()).cloned()).collect())
    }

    fn rebuild(&self, derivation: &str) -> crate::failures::Result<()> {
        if derivation != DERIVATION || !self.rebuild_matches {
            return Err(super::invalid("rebuilt output differs from the registered output"));
        }
        Ok(())
    }
}

pub(super) struct Pair {
    pub(super) root: std::path::PathBuf,
    pub(super) store: RecordedStore,
    _workspace: crate::test_support::ProcessWorkspace,
}

fn reference(bytes: &[u8]) -> String {
    crate::codec::content_ref_from_bytes(bytes)
}

fn write(directory: &std::path::Path, name: &str, bytes: &[u8]) -> String {
    std::fs::write(directory.join(name), bytes).expect("retained fixture file");
    reference(bytes)
}

fn nar(path: &str) -> String {
    reference(format!("nar:{path}").as_bytes())
}

/// Writes one measured closure (graphs plus the union with NAR identities) for `profile`.
pub(super) fn write_closure(
    directory: &std::path::Path,
    profile: &molten_core::startup_binding::closure::Profile,
    graphs: &[(&str, Vec<&str>)],
) -> String {
    let mut records = Vec::with_capacity(graphs.len());
    let mut union = std::collections::BTreeSet::new();
    for (role, paths) in graphs {
        let mut sorted = paths.iter().map(|path| (*path).to_string()).collect::<Vec<_>>();
        sorted.sort();
        let text = sorted.iter().map(|path| format!("{path}\n")).collect::<String>();
        let graph_ref = write(directory, &format!("{role}-closure"), text.as_bytes());
        union.extend(sorted.iter().cloned());
        records.push(serde_json::json!({ "role": role, "graph_ref": graph_ref, "paths": sorted }));
    }
    let paths = union
        .iter()
        .map(|path| serde_json::json!({ "path": path, "nar_ref": nar(path) }))
        .collect::<Vec<_>>();
    let value = serde_json::json!({ "schema": profile.schema, "graphs": records, "paths": paths });
    write(directory, profile.file, &serde_json::to_vec(&value).expect("closure JSON"))
}

fn build_graphs() -> Vec<(&'static str, Vec<&'static str>)> {
    molten_core::startup_binding::closure::ROLES
        .iter()
        .map(|role| match *role {
            "candidate-build" => (*role, vec![GLIBC, DERIVATION]),
            "candidate-runtime" => (*role, vec![CANDIDATE, GLIBC]),
            _ => (*role, vec![GLIBC]),
        })
        .collect()
}

fn directory(workspace: &std::path::Path, name: &str) -> std::path::PathBuf {
    let path = workspace.join(name);
    std::fs::create_dir_all(path.join("bin")).expect("fixture output directory");
    std::fs::write(path.join("bin/molten"), b"\x7fELF fixture candidate").expect("fixture executable");
    path
}

/// A signed runtime output and attestation whose every identity agrees.
pub(super) fn pair(label: &str) -> Pair {
    let workspace = crate::test_support::process_workspace(label).expect("isolated workspace");
    let (runtime, attestation, candidate) = (
        directory(&workspace, "runtime"),
        directory(&workspace, "attestation"),
        directory(&workspace, "candidate"),
    );
    let executable_ref = reference(b"\x7fELF fixture candidate");
    let dependencies_ref =
        write_closure(&runtime, &molten_core::startup_binding::closure::RUNTIME, &[("candidate-runtime", vec![
            CANDIDATE, GLIBC,
        ])]);
    let provenance_ref = write_closure(&attestation, &molten_core::startup_binding::closure::BUILD, &build_graphs());
    let derivation_ref = write(&attestation, "candidate.drv", b"Derive(fixture)");
    let (policy_ref, profile_ref) = (write(&runtime, "policy", b"policy"), write(&runtime, "profile", b"profile"));
    let attested = serde_json::json!({
        "schema": molten_core::startup_binding::attestation::SCHEMA, "executable_ref": executable_ref,
        "source_ref": reference(b"source"), "toolchain_ref": reference(b"toolchain"), "policy_ref": policy_ref,
        "profile_ref": profile_ref, "build_closure_ref": provenance_ref, "derivation_ref": derivation_ref,
        "derivation": DERIVATION, "candidate": CANDIDATE,
    });
    write(&attestation, "attestation.json", &serde_json::to_vec(&attested).expect("manifest"));
    let binding = serde_json::json!({
        "schema": molten_core::startup_binding::SCHEMA, "producer_profile": molten_core::startup_binding::PRODUCER_PROFILE,
        "executable_ref": executable_ref, "source_ref": reference(b"source"), "dependencies_ref": dependencies_ref,
        "toolchain_ref": reference(b"toolchain"), "policy_ref": policy_ref, "profile_ref": profile_ref,
        "provenance_ref": provenance_ref, "artifacts": [],
    });
    write(&runtime, "binding.json", &serde_json::to_vec(&binding).expect("binding"));
    let nar = [CANDIDATE, GLIBC, DERIVATION].into_iter().map(|path| (path.to_string(), nar(path))).collect();
    let store = RecordedStore {
        outputs: [(RUNTIME, runtime), (ATTESTATION, attestation), (CANDIDATE, candidate)]
            .into_iter()
            .map(|(path, directory)| (std::path::PathBuf::from(path), directory))
            .collect(),
        closures: [
            (RUNTIME, vec![RUNTIME, CANDIDATE, GLIBC]),
            (ATTESTATION, vec![ATTESTATION, GLIBC, DERIVATION]),
        ]
        .into_iter()
        .map(|(path, closure)| (std::path::PathBuf::from(path), closure.into_iter().map(String::from).collect()))
        .collect(),
        nar,
        rebuild_matches: true,
    };
    debug_assert_eq!(store.outputs.len(), 3);
    debug_assert_eq!(store.closures.len(), 2);
    Pair {
        root: workspace.to_path_buf(),
        store,
        _workspace: workspace,
    }
}

impl Pair {
    pub(super) fn runtime(&self) -> std::path::PathBuf {
        self.root.join("runtime")
    }

    pub(super) fn attestation(&self) -> std::path::PathBuf {
        self.root.join("attestation")
    }

    /// Rewrites one JSON file of an output through `edit`.
    pub(super) fn edit_json(&self, path: std::path::PathBuf, edit: impl FnOnce(&mut serde_json::Value)) {
        let mut value: serde_json::Value =
            serde_json::from_slice(&std::fs::read(&path).expect("fixture JSON")).expect("fixture JSON value");
        edit(&mut value);
        std::fs::write(path, serde_json::to_vec(&value).expect("fixture JSON bytes")).expect("rewritten fixture");
    }
}
