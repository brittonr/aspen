use super::*;

const MATCHING_REVISION: &str = "89675cd4f585f837323c049e4a25f7b94c903038";
const DRIFT_REVISION: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";

struct FileSpec<'a> {
    path: &'a str,
    contents: &'a str,
    is_release_scoped: bool,
}

struct PinSpec<'a> {
    dependency: &'a str,
    cargo_revision: &'a str,
    nix_revision: &'a str,
}

fn file(spec: FileSpec<'_>) -> FileRecord {
    FileRecord {
        path: spec.path.to_string(),
        contents: spec.contents.to_string(),
        release_scoped: spec.is_release_scoped,
    }
}

fn pin(spec: PinSpec<'_>) -> SourcePinRecord {
    SourcePinRecord {
        dependency: spec.dependency.to_string(),
        cargo_revision: spec.cargo_revision.to_string(),
        nix_revision: spec.nix_revision.to_string(),
    }
}

// r[verify molten.project.config_portability.relocatable_paths]
// r[verify molten.project.config_portability.toolchain_pin]
// r[verify molten.project.config_portability.git_source_pin_drift]
// r[verify molten.project.config_portability.config_lint]
// r[verify molten.project.config_portability.named_config_constants]
#[test]
fn accepts_relocatable_pinned_inputs() {
    let report = build_report(&Input {
        files: vec![
            file(FileSpec {
                path: "flake.nix",
                contents: "url = \"path:../cairn\"\nprofile_block_context=16",
                is_release_scoped: true,
            }),
            file(FileSpec {
                path: "rust-toolchain.toml",
                contents: "channel = \"nightly-2026-05-26\"",
                is_release_scoped: true,
            }),
        ],
        source_pins: vec![pin(PinSpec {
            dependency: "basalt",
            cargo_revision: MATCHING_REVISION,
            nix_revision: MATCHING_REVISION,
        })],
    })
    .expect("config report");
    assert_eq!(report.decision, DECISION_PASS);
    assert_eq!(report.compared_source_pins, vec![format!("basalt@{MATCHING_REVISION}")]);
}

#[test]
fn denies_home_paths_floating_toolchain_and_pin_drift() {
    let report = build_report(&Input {
        files: vec![
            file(FileSpec {
                path: ".pre-commit-config.yaml",
                contents: "path:/home/brittonr/git/cairn",
                is_release_scoped: true,
            }),
            file(FileSpec {
                path: "rust-toolchain.toml",
                contents: "channel = \"nightly\"",
                is_release_scoped: true,
            }),
            file(FileSpec {
                path: "release-profile.ncl",
                contents: "release_ref = \"blake3:000000000000\"",
                is_release_scoped: true,
            }),
        ],
        source_pins: vec![pin(PinSpec {
            dependency: "basalt",
            cargo_revision: MATCHING_REVISION,
            nix_revision: DRIFT_REVISION,
        })],
    })
    .expect("config report");
    assert_eq!(report.decision, DECISION_DENY);
    assert!(
        report
            .diagnostics
            .iter()
            .any(|diagnostic| diagnostic.starts_with("user-home-path:.pre-commit-config.yaml"))
    );
    assert!(
        report
            .diagnostics
            .iter()
            .any(|diagnostic| diagnostic.starts_with("floating-release-toolchain:rust-toolchain.toml"))
    );
    assert!(
        report
            .diagnostics
            .iter()
            .any(|diagnostic| diagnostic.starts_with("placeholder-release-ref:release-profile.ncl"))
    );
    assert!(report.diagnostics.iter().any(|diagnostic| diagnostic.starts_with("source-pin-drift:basalt")));
}
