#![forbid(unsafe_code)]
//! Integration smoke tests for the standalone `aspen-vault` binary target.

fn run_aspen_vault(args: &[&str]) -> core::result::Result<std::process::Output, String> {
    std::process::Command::new(env!("CARGO_BIN_EXE_aspen-vault"))
        .args(args)
        .output()
        .map_err(|err| format!("failed to spawn aspen-vault binary: {err}"))
}

#[test]
fn aspen_vault_root_help_lists_subcommands() -> core::result::Result<(), String> {
    let output = run_aspen_vault(&["--help"])?;
    if !output.status.success() {
        return Err(format!("aspen-vault --help failed with status {}", output.status));
    }
    let stdout = std::str::from_utf8(&output.stdout).map_err(|err| format!("invalid utf-8 stdout: {err}"))?;
    assert!(stdout.contains("aspen-vault"), "expected binary name in help: {stdout}");
    assert!(stdout.contains("serve"), "expected serve subcommand in help: {stdout}");
    assert!(stdout.contains("split-kek"), "expected split-kek subcommand in help: {stdout}");
    Ok(())
}

#[test]
fn aspen_vault_split_kek_and_serve_help_expose_threshold_and_uki_flags() -> core::result::Result<(), String> {
    let split = run_aspen_vault(&["split-kek", "--help"])?;
    if !split.status.success() {
        return Err(format!("aspen-vault split-kek --help failed with status {}", split.status));
    }
    let split_stdout = std::str::from_utf8(&split.stdout).map_err(|err| format!("invalid utf-8 stdout: {err}"))?;
    assert!(split_stdout.contains("--kek-file"), "missing --kek-file in split-kek help");
    assert!(split_stdout.contains("--threshold"), "missing --threshold in split-kek help");
    assert!(split_stdout.contains("--shares"), "missing --shares in split-kek help");
    assert!(split_stdout.contains("--out-dir"), "missing --out-dir in split-kek help");

    let serve = run_aspen_vault(&["serve", "--help"])?;
    if !serve.status.success() {
        return Err(format!("aspen-vault serve --help failed with status {}", serve.status));
    }
    let serve_stdout = std::str::from_utf8(&serve.stdout).map_err(|err| format!("invalid utf-8 stdout: {err}"))?;
    assert!(serve_stdout.contains("--listen"), "missing --listen in serve help");
    assert!(serve_stdout.contains("--kek-file"), "missing --kek-file in serve help");
    assert!(serve_stdout.contains("--kek-shares"), "missing --kek-shares in serve help");
    assert!(serve_stdout.contains("--state-dir"), "missing --state-dir in serve help");
    assert!(serve_stdout.contains("--uki-policy"), "missing --uki-policy in serve help");
    Ok(())
}

const NARROW_WAIST_STORE_FILES: [&str; 3] = [
    "crates/molten-vault-core/src/fsguard.rs",
    "crates/molten-core/src/nixpath.rs",
    "crates/molten-spacewasm/src/store_path.rs",
];

const FORBIDDEN_RAW_NIX_PATTERNS: [&str; 5] = [
    ".starts_with(\"/nix/store",
    ".strip_prefix(\"/nix/store",
    "Path::new(\"/nix/store",
    "must reside inside /nix/store",
    "immutable Nix store",
];

fn is_test_only_rust_file(rel: &str) -> bool {
    rel.contains("/tests/")
        || rel.ends_with("/tests.rs")
        || rel.ends_with("tests.rs")
        || rel.ends_with("/fixture.rs")
        || rel.ends_with("/contentselections.rs")
        || rel.ends_with("/test_support.rs")
}

const MAX_WALK_RUST_FILES: usize = 65_536;

fn collect_rust_files(dir: &std::path::Path) -> core::result::Result<Vec<std::path::PathBuf>, String> {
    const MAX_WALK_DIRS: usize = 8_192;
    let mut out = Vec::with_capacity(64);
    let mut pending = Vec::with_capacity(64);
    pending.push(dir.to_path_buf());
    while let Some(current) = pending.pop() {
        let entries =
            std::fs::read_dir(&current).map_err(|err| format!("cannot read dir {}: {err}", current.display()))?;
        for entry in entries {
            let path = entry.map_err(|err| format!("cannot read dir entry: {err}"))?.path();
            if path.is_dir() {
                if pending.len() >= MAX_WALK_DIRS {
                    return Err(format!("directory walk exceeded bound {MAX_WALK_DIRS}"));
                }
                pending.push(path);
            } else if path.extension().and_then(std::ffi::OsStr::to_str) == Some("rs") {
                if out.len() >= MAX_WALK_RUST_FILES {
                    return Err(format!("rust file walk exceeded bound {MAX_WALK_RUST_FILES}"));
                }
                out.push(path);
            }
        }
    }
    assert!(pending.is_empty());
    assert!(out.len() <= MAX_WALK_RUST_FILES);
    Ok(out)
}

#[test]
fn ratchet_no_ad_hoc_nix_store_admission_checks_outside_narrow_waist() -> core::result::Result<(), String> {
    let manifest_dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let workspace_root = manifest_dir
        .parent()
        .and_then(std::path::Path::parent)
        .ok_or_else(|| String::from("cannot locate workspace root from CARGO_MANIFEST_DIR"))?;

    // Ensure every declared narrow-waist module exists and admits both /mantle/store and /nix/store.
    for waist_rel in NARROW_WAIST_STORE_FILES {
        let waist_path = workspace_root.join(waist_rel);
        let content = std::fs::read_to_string(&waist_path)
            .map_err(|err| format!("cannot read narrow-waist file {}: {err}", waist_path.display()))?;
        assert!(content.contains("/mantle/store/"), "narrow-waist {waist_rel} must admit /mantle/store/");
        assert!(content.contains("/nix/store/"), "narrow-waist {waist_rel} must admit /nix/store/");
    }

    let mut files = Vec::with_capacity(256);
    let crates_dir = workspace_root.join("crates");
    let crates_entries =
        std::fs::read_dir(&crates_dir).map_err(|err| format!("cannot read {}: {err}", crates_dir.display()))?;
    for entry in crates_entries {
        let crate_src = entry.map_err(|err| format!("cannot read crates entry: {err}"))?.path().join("src");
        if crate_src.is_dir() {
            let found = collect_rust_files(&crate_src)?;
            if files.len().saturating_add(found.len()) > MAX_WALK_RUST_FILES {
                return Err(format!("workspace rust file walk exceeded bound {MAX_WALK_RUST_FILES}"));
            }
            files.extend(found);
        }
    }
    let root_src = workspace_root.join("src");
    if root_src.is_dir() {
        let found = collect_rust_files(&root_src)?;
        if files.len().saturating_add(found.len()) > MAX_WALK_RUST_FILES {
            return Err(format!("workspace rust file walk exceeded bound {MAX_WALK_RUST_FILES}"));
        }
        files.extend(found);
    }
    files.sort();

    const MAX_REPORTED_VIOLATIONS: usize = 1_024;
    let mut violations = Vec::new();
    for file in files {
        let rel = file
            .strip_prefix(workspace_root)
            .map_err(|err| format!("strip_prefix failed: {err}"))?
            .to_str()
            .ok_or_else(|| format!("non-utf8 path {}", file.display()))?
            .replace('\\', "/");
        if NARROW_WAIST_STORE_FILES.contains(&rel.as_str()) || is_test_only_rust_file(&rel) {
            continue;
        }
        let content = std::fs::read_to_string(&file).map_err(|err| format!("cannot read {}: {err}", file.display()))?;
        let prod_portion = content.split("#[cfg(test)]").next().unwrap_or(&content);
        for (idx, line) in prod_portion.lines().enumerate() {
            let trimmed = line.trim();
            if trimmed.starts_with("//") {
                continue;
            }
            for pattern in FORBIDDEN_RAW_NIX_PATTERNS {
                if trimmed.contains(pattern) && violations.len() < MAX_REPORTED_VIOLATIONS {
                    violations.push(format!("{rel}:{} matched `{pattern}`: {trimmed}", idx + 1));
                }
            }
        }
    }

    assert!(
        violations.is_empty(),
        "found ad-hoc hardcoded /nix/store admission checks outside narrow-waist store_path modules:\n{}",
        violations.join("\n")
    );
    Ok(())
}
