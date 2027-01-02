const FLUX_REVISION: &str = "2a1916465ae6649aebef3758233cfea98e5d33db";
const PROFILER_TOKENS: &[&str] = &["flux_profiler", "flux-profiler", "#[timed", "enable_profiler"];
const MAX_CORE_SOURCE_FILES: usize = 4_096;

struct DependencySources<'a> {
    cargo_manifest: &'a str,
    flake: &'a str,
}

fn dependency_issues(sources: DependencySources<'_>) -> Vec<&'static str> {
    let DependencySources { cargo_manifest, flake } = sources;
    let required_cargo_fragments = [
        "git = \"https://github.com/gattaca-com/flux\"",
        "optional = true",
        "default-features = false",
        "cfg(not(all(target_arch = \"x86_64\", target_os = \"linux\")))",
        "features = [\"disable-profiling\"]",
        FLUX_REVISION,
    ];
    let mut issues = Vec::with_capacity(2);
    if required_cargo_fragments.iter().any(|fragment| !cargo_manifest.contains(fragment)) {
        issues.push("Cargo dependency is not pinned and optional");
    }
    if !flake.contains(&format!("github:gattaca-com/flux/{FLUX_REVISION}")) {
        issues.push("Nix source is not pinned to the Cargo revision");
    }
    issues
}

fn core_placement_issues(files: &[(&str, &str)]) -> Vec<String> {
    files
        .iter()
        .flat_map(|(path, source)| {
            PROFILER_TOKENS
                .iter()
                .filter(move |token| source.contains(**token))
                .map(move |token| format!("{path} contains forbidden profiler token {token}"))
        })
        .collect()
}

fn capture_command_issues(document: &str) -> Vec<String> {
    document
        .lines()
        .map(str::trim)
        .filter(|line| line.starts_with("flux-profiler "))
        .filter(|line| !line.contains("--duration") && !line.contains("--max-mem"))
        .map(|line| format!("unbounded capture command: {line}"))
        .collect()
}

fn collect_rust_files(root: &std::path::Path, files: &mut Vec<(String, String)>) -> std::io::Result<()> {
    let mut pending = vec![root.to_path_buf()];
    while let Some(dir) = pending.pop() {
        if !dir.exists() {
            continue;
        }
        for entry in std::fs::read_dir(&dir)? {
            let path = entry?.path();
            if path.is_dir() {
                pending.push(path);
            } else if path.extension().and_then(|extension| extension.to_str()) == Some("rs") {
                if files.len() >= MAX_CORE_SOURCE_FILES {
                    return Err(std::io::Error::other("core source file limit exceeded"));
                }
                files.push(read_rust_file(&path)?);
            }
        }
    }
    debug_assert!(pending.is_empty());
    debug_assert!(files.len() <= MAX_CORE_SOURCE_FILES);
    Ok(())
}

fn read_rust_file(path: &std::path::Path) -> std::io::Result<(String, String)> {
    Ok((path.display().to_string(), std::fs::read_to_string(path)?))
}

// r[verify dev_profiling.dependency]
// r[verify dev_profiling.platform]
// r[verify dev_profiling.verification]
#[test]
fn repository_uses_one_pinned_profiler_revision() -> std::io::Result<()> {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let cargo_manifest = std::fs::read_to_string(root.join("Cargo.toml"))?;
    let flake = std::fs::read_to_string(root.join("flake.nix"))?;
    assert_eq!(
        dependency_issues(DependencySources {
            cargo_manifest: &cargo_manifest,
            flake: &flake
        }),
        Vec::<&str>::new()
    );
    Ok(())
}

// r[verify dev_profiling.dependency]
// r[verify dev_profiling.verification]
#[test]
fn unpinned_or_mismatched_dependency_is_denied() {
    let unpinned = "flux-profiler = { git = \"https://github.com/gattaca-com/flux\", branch = \"main\" }";
    let mismatched_flake = "flux-src.url = \"github:gattaca-com/flux/other-revision\";";
    assert!(
        !dependency_issues(DependencySources {
            cargo_manifest: unpinned,
            flake: mismatched_flake
        })
        .is_empty()
    );
}

// r[verify dev_profiling.placement]
// r[verify dev_profiling.verification]
#[test]
fn pure_cores_have_no_profiler_side_effects() -> std::io::Result<()> {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut owned_files = Vec::with_capacity(MAX_CORE_SOURCE_FILES);
    collect_rust_files(&root.join("crates/molten-core"), &mut owned_files)?;
    collect_rust_files(&root.join("crates/aspen-core"), &mut owned_files)?;
    let borrowed_files: Vec<_> = owned_files.iter().map(|(path, source)| (path.as_str(), source.as_str())).collect();
    assert_eq!(core_placement_issues(&borrowed_files), Vec::<String>::new());
    Ok(())
}

// r[verify dev_profiling.placement]
// r[verify dev_profiling.verification]
#[test]
fn profiler_reference_in_a_pure_core_is_denied() {
    let fixture = [("crates/molten-core/src/bad.rs", "#[timed] fn transition() {}")];
    assert_eq!(core_placement_issues(&fixture).len(), 1);
}

// r[verify dev_profiling.capture]
// r[verify dev_profiling.verification]
#[test]
fn documented_capture_is_bounded() -> std::io::Result<()> {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let document = std::fs::read_to_string(root.join("docs/development-function-profiling.md"))?;
    assert_eq!(capture_command_issues(&document), Vec::<String>::new());
    Ok(())
}

// r[verify dev_profiling.capture]
// r[verify dev_profiling.verification]
#[test]
fn unbounded_capture_command_is_denied() {
    let fixture = "```sh\nflux-profiler --out target/unbounded.fxt\n```";
    assert_eq!(capture_command_issues(fixture).len(), 1);
}
