#!/usr/bin/env -S CARGO_TARGET_DIR=/tmp/onix-license-boundary-script-target nix shell "github:nix-community/fenix?rev=092bd452904e749efa39907aa4a20a42678ac31e#minimal.toolchain" nixpkgs#gcc nixpkgs#clang -c cargo -q -Zscript

use std::env;
use std::fs;
use std::path::{Path, PathBuf};

const POLICY_FILE: &str = "license-policy.tsv";
const POLICY_FIELD_COUNT: usize = 3;
const PACKAGE_RULE: &str = "package";
const ARTIFACT_RULE: &str = "artifact";
const CONTAINS_RULE: &str = "contains";
const FORBID_RULE: &str = "forbid";
const FORBID_ANY_RULE: &str = "forbid-any";
const WORKSPACE_PACKAGE_SET_RULE: &str = "workspace-package-set";
const NOTICE_REVISION_RULE: &str = "notice-revision";
const PACKAGE_SECTION: &str = "[package]";
const WORKSPACE_PACKAGE_SECTION: &str = "[workspace.package]";
const LICENSE_KEY: &str = "license";
const MEMBER_GLOB_MARKS: &[char] = &['*', '?', '['];

#[derive(Clone, Debug, Eq, PartialEq)]
enum RuleKind {
    Package,
    Artifact,
    Contains,
    Forbid,
    ForbidAny,
    WorkspacePackageSet,
    NoticeRevision,
}

#[derive(Clone, Debug, Eq, PartialEq)]
struct Rule {
    kind: RuleKind,
    path: PathBuf,
    value: String,
}

fn parse_rule_kind(value: &str) -> Result<RuleKind, String> {
    match value {
        PACKAGE_RULE => Ok(RuleKind::Package),
        ARTIFACT_RULE => Ok(RuleKind::Artifact),
        CONTAINS_RULE => Ok(RuleKind::Contains),
        FORBID_RULE => Ok(RuleKind::Forbid),
        FORBID_ANY_RULE => Ok(RuleKind::ForbidAny),
        WORKSPACE_PACKAGE_SET_RULE => Ok(RuleKind::WorkspacePackageSet),
        NOTICE_REVISION_RULE => Ok(RuleKind::NoticeRevision),
        _ => Err(format!("unknown rule kind: {value}")),
    }
}

fn parse_policy(contents: &str) -> Result<Vec<Rule>, String> {
    let mut rules = Vec::new();
    for (line_index, raw_line) in contents.lines().enumerate() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let fields: Vec<&str> = line.split('\t').collect();
        if fields.len() != POLICY_FIELD_COUNT {
            let display_line = line_index + 1;
            return Err(format!(
                "policy line {display_line} must contain {POLICY_FIELD_COUNT} tab-separated fields"
            ));
        }
        let kind = parse_rule_kind(fields[0])?;
        let path = PathBuf::from(fields[1]);
        let value = fields[2].to_owned();
        if path.as_os_str().is_empty() || value.is_empty() {
            let display_line = line_index + 1;
            return Err(format!("policy line {display_line} contains an empty field"));
        }
        rules.push(Rule { kind, path, value });
    }
    if rules.is_empty() {
        return Err("license policy contains no rules".to_owned());
    }
    Ok(rules)
}

fn quoted_value(line: &str, key: &str) -> Option<String> {
    let trimmed = line.trim();
    let prefix = format!("{key} = \"");
    if !trimmed.starts_with(&prefix) || !trimmed.ends_with('"') {
        return None;
    }
    let value = &trimmed[prefix.len()..trimmed.len() - 1];
    Some(value.to_owned())
}

fn section_assignment(contents: &str, section: &str, key: &str) -> Option<String> {
    let mut in_section = false;
    for raw_line in contents.lines() {
        let line = raw_line.trim();
        if line.starts_with('[') {
            in_section = line == section;
            continue;
        }
        if in_section {
            if let Some(value) = quoted_value(line, key) {
                return Some(value);
            }
        }
    }
    None
}

fn package_uses_workspace_license(contents: &str) -> bool {
    let mut in_package = false;
    for raw_line in contents.lines() {
        let line = raw_line.trim();
        if line.starts_with('[') {
            in_package = line == PACKAGE_SECTION;
            continue;
        }
        if in_package && line == "license.workspace = true" {
            return true;
        }
    }
    false
}

fn declared_package_license(manifest: &str, workspace_manifest: &str) -> Result<String, String> {
    if let Some(value) = section_assignment(manifest, PACKAGE_SECTION, LICENSE_KEY) {
        return Ok(value);
    }
    if package_uses_workspace_license(manifest) {
        if let Some(value) =
            section_assignment(workspace_manifest, WORKSPACE_PACKAGE_SECTION, LICENSE_KEY)
        {
            return Ok(value);
        }
        return Err("package inherits a missing workspace license".to_owned());
    }
    Err("package has no explicit or inherited license".to_owned())
}

fn validate_package_license(
    manifest: &str,
    workspace_manifest: &str,
    expected: &str,
) -> Result<(), String> {
    let actual = declared_package_license(manifest, workspace_manifest)?;
    if actual != expected {
        return Err(format!("expected {expected}, found {actual}"));
    }
    Ok(())
}

fn validate_artifact(contents: Option<&str>, marker: &str) -> Result<(), String> {
    let Some(contents) = contents else {
        return Err("required license artifact is missing".to_owned());
    };
    if !contents.contains(marker) {
        return Err(format!("license artifact does not contain marker: {marker}"));
    }
    Ok(())
}

fn validate_contains(contents: &str, marker: &str) -> Result<(), String> {
    if !contents.contains(marker) {
        return Err(format!("required marker is missing: {marker}"));
    }
    Ok(())
}

/// Returns the one revision that the workspace manifest selects for `dependency`.
/// Every declaration of the dependency (normal, development or target-specific) must agree.
fn dependency_revision(manifest: &str, dependency: &str) -> Result<String, String> {
    let prefix = format!("{dependency} =");
    let mut selected: Option<String> = None;
    for raw_line in manifest.lines() {
        let line = raw_line.trim();
        let Some(rest) = line.strip_prefix(&prefix) else {
            continue;
        };
        let Some((_, after_rev)) = rest.split_once("rev = \"") else {
            continue;
        };
        let Some((revision, _)) = after_rev.split_once('"') else {
            return Err(format!("dependency {dependency} has an unterminated rev"));
        };
        if revision.is_empty() {
            return Err(format!("dependency {dependency} has an empty rev"));
        }
        match &selected {
            Some(previous) if previous != revision => {
                return Err(format!(
                    "dependency {dependency} selects conflicting revisions {previous} and {revision}"
                ));
            }
            Some(_) => {}
            None => selected = Some(revision.to_owned()),
        }
    }
    selected.ok_or_else(|| format!("dependency {dependency} is missing from the workspace manifest"))
}

/// First cell of a Markdown table row, or `None` for any other line.
fn notice_row_subject(line: &str) -> Option<&str> {
    let rest = line.trim().strip_prefix('|')?;
    let (subject, _) = rest.split_once('|')?;
    Some(subject.trim())
}

/// Binds a selected dependency revision to its own current-dependency notice row.
///
/// The row is the single table row whose subject classifies it as `Cargo packages` and names
/// the dependency as an exact backticked package. Revisions recorded by other rows (copied
/// historical fixtures, vendored snapshots, external references) neither satisfy nor fail it.
// r[impl molten.project.license_boundary.notice_revisions]
fn validate_notice_revision(notice: &str, dependency: &str, revision: &str) -> Result<(), String> {
    let package = format!("`{dependency}`");
    let rows: Vec<&str> = notice
        .lines()
        .filter(|line| {
            notice_row_subject(line)
                .is_some_and(|subject| subject.contains("Cargo packages") && subject.contains(&package))
        })
        .collect();
    let row = match rows.as_slice() {
        [row] => row,
        [] => return Err(format!("no current-dependency notice row names {package}")),
        _ => return Err(format!("{} current-dependency notice rows name {package}", rows.len())),
    };
    let recorded = format!("revision `{revision}`");
    if !row.contains(&recorded) {
        return Err(format!(
            "notice row for {package} does not record the selected revision {revision}"
        ));
    }
    Ok(())
}

fn validate_forbid(contents: &str, marker: &str) -> Result<(), String> {
    if contents.contains(marker) {
        return Err(format!("forbidden dependency or marker is present: {marker}"));
    }
    Ok(())
}

fn validate_forbid_any(contents: &str, markers: &str) -> Result<(), String> {
    for marker in markers.split(',') {
        let marker = marker.trim();
        if marker.is_empty() {
            return Err("forbid-any contains an empty marker".to_owned());
        }
        validate_forbid(contents, marker)?;
    }
    Ok(())
}

fn run_self_tests() {
    let policy = "package\tCargo.toml\tMPL-2.0\nartifact\tLICENSE\tMozilla Public License";
    let rules = parse_policy(policy).expect("positive policy fixture must parse");
    assert_eq!(rules.len(), 2);
    assert!(parse_policy("package\tCargo.toml").is_err());
    assert!(parse_policy("unknown\tCargo.toml\tMPL-2.0").is_err());

    let direct_manifest = "[package]\nname = \"core\"\nlicense = \"MPL-2.0\"\n";
    assert!(validate_package_license(direct_manifest, "", "MPL-2.0").is_ok());
    assert!(validate_package_license(direct_manifest, "", "AGPL-3.0-or-later").is_err());

    let inherited_manifest = "[package]\nname = \"shell\"\nlicense.workspace = true\n";
    let workspace_manifest = "[workspace.package]\nlicense = \"AGPL-3.0-or-later\"\n";
    assert!(
        validate_package_license(inherited_manifest, workspace_manifest, "AGPL-3.0-or-later")
            .is_ok()
    );
    assert!(validate_package_license(inherited_manifest, "", "AGPL-3.0-or-later").is_err());

    assert!(validate_artifact(Some("Mozilla Public License Version 2.0"), "Mozilla").is_ok());
    assert!(validate_artifact(None, "Mozilla").is_err());
    assert!(validate_contains("package = MPL-2.0", "MPL-2.0").is_ok());
    assert!(validate_contains("package = MPL-2.0", "AGPL-3.0-or-later").is_err());
    let manifest = "hardened = { git = \"https://example.invalid/hardened.git\", rev = \"abc123\" }\n";
    assert_eq!(dependency_revision(manifest, "hardened").expect("revision"), "abc123");
    assert!(dependency_revision(manifest, "missing").is_err());
    assert!(dependency_revision("hardened = { rev = \"unterminated }\n", "hardened").is_err());
    let repeated = "hardened = { rev = \"abc123\" }\n[dev-dependencies]\nhardened = { rev = \"abc123\" }\n";
    assert_eq!(dependency_revision(repeated, "hardened").expect("agreeing revisions"), "abc123");
    let conflicting = "hardened = { rev = \"abc123\" }\n[dev-dependencies]\nhardened = { rev = \"def456\" }\n";
    assert!(dependency_revision(conflicting, "hardened").is_err());
    run_notice_revision_self_tests();
    assert!(validate_forbid("dependencies = []", "host-controller").is_ok());
    assert!(validate_forbid("host-controller = true", "host-controller").is_err());
    assert!(validate_forbid_any("dependencies = []", "host-a,host-b").is_ok());
    assert!(validate_forbid_any("host-b = true", "host-a,host-b").is_err());
    assert!(validate_forbid_any("dependencies = []", "host-a,").is_err());

    let workspace = "[workspace]\nmembers = [\"crates/core\", \"crates/shell\"]\n";
    let complete_rules = vec![
        Rule {
            kind: RuleKind::Package,
            path: PathBuf::from("crates/core/Cargo.toml"),
            value: "MPL-2.0".to_owned(),
        },
        Rule {
            kind: RuleKind::Package,
            path: PathBuf::from("crates/shell/Cargo.toml"),
            value: "AGPL-3.0-or-later".to_owned(),
        },
    ];
    let no_globs = |parent: &str| -> Result<Vec<String>, String> { Err(format!("unexpected glob {parent}")) };
    assert!(validate_workspace_coverage(workspace, &no_globs, &complete_rules).is_ok());
    assert!(validate_workspace_coverage(workspace, &no_globs, &complete_rules[..1]).is_err());

    // A `crates/*` member covers exactly the directories under `crates/`: a new crate without its rule
    // denies, and an unreadable glob parent fails closed.
    let globbed = "[workspace]\nmembers = [\"crates/*\"]\n";
    let two_crates = |_: &str| -> Result<Vec<String>, String> { Ok(vec!["core".to_owned(), "shell".to_owned()]) };
    let three_crates = |_: &str| -> Result<Vec<String>, String> {
        Ok(vec!["core".to_owned(), "extra".to_owned(), "shell".to_owned()])
    };
    assert!(validate_workspace_coverage(globbed, &two_crates, &complete_rules).is_ok());
    assert!(validate_workspace_coverage(globbed, &three_crates, &complete_rules).is_err());
    assert!(validate_workspace_coverage(globbed, &no_globs, &complete_rules).is_err());

    // A `crates/molten-*` member covers only the matching directories: a leftover non-package
    // directory such as `crates/aspen-stray` is not a member and needs no rule, a new `molten-*`
    // crate without its rule still denies, an unreadable parent fails closed, and a glob form the
    // reader does not model fails closed.
    let prefixed = "[workspace]\nmembers = [\"crates/molten-*\"]\n";
    let prefixed_rules = vec![
        Rule {
            kind: RuleKind::Package,
            path: PathBuf::from("crates/molten-core/Cargo.toml"),
            value: "MPL-2.0".to_owned(),
        },
        Rule {
            kind: RuleKind::Package,
            path: PathBuf::from("crates/molten-shell/Cargo.toml"),
            value: "AGPL-3.0-or-later".to_owned(),
        },
    ];
    let with_stray = |_: &str| -> Result<Vec<String>, String> {
        Ok(vec![
            "aspen-stray".to_owned(),
            "molten-core".to_owned(),
            "molten-shell".to_owned(),
        ])
    };
    let with_new_kernel = |_: &str| -> Result<Vec<String>, String> {
        Ok(vec![
            "aspen-stray".to_owned(),
            "molten-core".to_owned(),
            "molten-extra".to_owned(),
            "molten-shell".to_owned(),
        ])
    };
    let manifests = workspace_member_manifests(prefixed, &with_stray).expect("prefixed members");
    assert_eq!(manifests, vec![
        PathBuf::from("crates/molten-core/Cargo.toml"),
        PathBuf::from("crates/molten-shell/Cargo.toml")
    ]);
    assert!(validate_workspace_coverage(prefixed, &with_stray, &prefixed_rules).is_ok());
    assert!(validate_workspace_coverage(prefixed, &with_new_kernel, &prefixed_rules).is_err());
    assert!(validate_workspace_coverage(prefixed, &no_globs, &prefixed_rules).is_err());
    let unmodelled = "[workspace]\nmembers = [\"crates/*-core\"]\n";
    assert!(validate_workspace_coverage(unmodelled, &with_stray, &prefixed_rules).is_err());

    let mut strict_rules = complete_rules.clone();
    strict_rules.push(Rule {
        kind: RuleKind::WorkspacePackageSet,
        path: PathBuf::from("Cargo.toml"),
        value: "strict".to_owned(),
    });
    assert!(validate_workspace_coverage(workspace, &no_globs, &strict_rules).is_ok());
    strict_rules.push(Rule {
        kind: RuleKind::Package,
        path: PathBuf::from("crates/unknown/Cargo.toml"),
        value: "MPL-2.0".to_owned(),
    });
    assert!(validate_workspace_coverage(workspace, &no_globs, &strict_rules).is_err());
}

/// Notice-row binding fixtures for brittonr/aspen#27.
// r[verify molten.project.license_boundary.notice_revisions]
fn run_notice_revision_self_tests() {
    const WASMTIME_SELECTED: &str = "57c834dfd0da2f092e2cbbd0e48bb60b61e2d06e";
    const WASMTIME_STALE: &str = "cf4a1913f7f2ca7eb7f655663e87b8b72d0c506c";
    const MANTLE_SELECTED: &str = "dd2bebab894688d07e7a29c75c1437f4ecc120df";
    const MANTLE_STALE: &str = "cf7623b81a63e3df9b5d69ad812c4a63ab78c1e0";
    let historical_row = format!(
        "| `evidence/immutable-producer-snapshot.zip`, unchanged actual publication from Mantle's fixture \
         and pipeline at revision `{MANTLE_STALE}` | AGPL-3.0-or-later |"
    );
    let note = format!("Manifests elsewhere select `{WASMTIME_SELECTED}` and `{MANTLE_SELECTED}`.");
    let notice = |wasmtime: &str, mantle: &str| {
        format!(
            "| Paths | Terms |\n|---|---|\n\
             | Cargo packages `hardened-wasmtime-runtime` and `hardened-wasmtime-shell` from `seed` \
             revision `{wasmtime}` | MIT |\n\
             | Cargo packages `mantle-wasm-consumer-verifier` and `crunch-wasm-component-core` from \
             `OnixResearch/mantle` revision `{mantle}` | AGPL-3.0-or-later |\n\
             {historical_row}\n\n{note}\n"
        )
    };

    // The two mismatches observed at 7a068c2a: stale current rows while the selected revisions
    // still appear elsewhere in the file, which a whole-file search accepts.
    let observed = notice(WASMTIME_STALE, MANTLE_STALE);
    assert!(validate_contains(&observed, WASMTIME_SELECTED).is_ok());
    assert!(validate_contains(&observed, MANTLE_SELECTED).is_ok());
    assert!(validate_notice_revision(&observed, "hardened-wasmtime-runtime", WASMTIME_SELECTED).is_err());
    assert!(validate_notice_revision(&observed, "hardened-wasmtime-shell", WASMTIME_SELECTED).is_err());
    assert!(validate_notice_revision(&observed, "mantle-wasm-consumer-verifier", MANTLE_SELECTED).is_err());

    // Reviewed rows bind the selected revisions while the unchanged historical fixture row keeps
    // its older Mantle revision.
    let reviewed = notice(WASMTIME_SELECTED, MANTLE_SELECTED);
    assert!(reviewed.contains(&historical_row));
    assert!(validate_notice_revision(&reviewed, "hardened-wasmtime-runtime", WASMTIME_SELECTED).is_ok());
    assert!(validate_notice_revision(&reviewed, "hardened-wasmtime-shell", WASMTIME_SELECTED).is_ok());
    assert!(validate_notice_revision(&reviewed, "mantle-wasm-consumer-verifier", MANTLE_SELECTED).is_ok());
    // A historical fixture row is not a current-dependency row, so its older revision cannot
    // stand in for a selected one.
    assert!(validate_notice_revision(&historical_row, "mantle-wasm-consumer-verifier", MANTLE_STALE).is_err());

    let duplicated = format!("{reviewed}{}\n", reviewed.lines().nth(2).expect("wasmtime row"));
    assert!(validate_notice_revision(&duplicated, "hardened-wasmtime-runtime", WASMTIME_SELECTED).is_err());
    assert!(validate_notice_revision(&reviewed, "hardened-wasmtime", WASMTIME_SELECTED).is_err());
}

fn read_required(path: &Path) -> Result<String, String> {
    fs::read_to_string(path).map_err(|error| format!("{}: {error}", path.display()))
}

fn check_rule(root: &Path, workspace_manifest: &str, rule: &Rule) -> Result<(), String> {
    let path = root.join(&rule.path);
    match rule.kind {
        RuleKind::Package => {
            let manifest = read_required(&path)?;
            validate_package_license(&manifest, workspace_manifest, &rule.value)
                .map_err(|error| format!("{}: {error}", rule.path.display()))
        }
        RuleKind::Artifact => {
            let contents = fs::read_to_string(&path).ok();
            validate_artifact(contents.as_deref(), &rule.value)
                .map_err(|error| format!("{}: {error}", rule.path.display()))
        }
        RuleKind::Contains => {
            let contents = read_required(&path)?;
            validate_contains(&contents, &rule.value)
                .map_err(|error| format!("{}: {error}", rule.path.display()))
        }
        RuleKind::Forbid => {
            let contents = read_required(&path)?;
            validate_forbid(&contents, &rule.value)
                .map_err(|error| format!("{}: {error}", rule.path.display()))
        }
        RuleKind::ForbidAny => {
            let contents = read_required(&path)?;
            validate_forbid_any(&contents, &rule.value)
                .map_err(|error| format!("{}: {error}", rule.path.display()))
        }
        RuleKind::WorkspacePackageSet => Ok(()),
        RuleKind::NoticeRevision => {
            let contents = read_required(&path)?;
            let revision = dependency_revision(workspace_manifest, &rule.value)?;
            validate_notice_revision(&contents, &rule.value, &revision)
                .map_err(|error| format!("{}: {error}", rule.path.display()))
        }
    }
}

fn repository_root() -> Result<PathBuf, String> {
    let mut arguments = env::args_os();
    let _program = arguments.next();
    if let Some(root) = arguments.next() {
        if arguments.next().is_some() {
            return Err("usage: check-license-boundary.rs [repository-root]".to_owned());
        }
        return Ok(PathBuf::from(root));
    }
    env::current_dir().map_err(|error| format!("cannot read current directory: {error}"))
}

fn quoted_strings(line: &str) -> Vec<String> {
    let mut values = Vec::new();
    let mut remainder = line;
    loop {
        let Some(start) = remainder.find('"') else {
            break;
        };
        let after_start = &remainder[start + 1..];
        let Some(end) = after_start.find('"') else {
            break;
        };
        values.push(after_start[..end].to_owned());
        remainder = &after_start[end + 1..];
    }
    values
}

/// Names the directories directly under a `<dir>/<prefix>*` member glob's parent directory.
type ListDirectories<'a> = &'a dyn Fn(&str) -> Result<Vec<String>, String>;

/// Splits a `<dir>/<prefix>*` member glob into its parent directory and literal name prefix, or
/// `None` for a literal member path. Any other glob form fails closed rather than being misread.
fn member_glob(member: &str) -> Result<Option<(&str, &str)>, String> {
    if !member.contains(MEMBER_GLOB_MARKS) {
        return Ok(None);
    }
    let split = member.rsplit_once('/').and_then(|(parent, name)| Some((parent, name.strip_suffix('*')?)));
    match split {
        Some((parent, prefix)) if !parent.contains(MEMBER_GLOB_MARKS) && !prefix.contains(MEMBER_GLOB_MARKS) => {
            Ok(Some((parent, prefix)))
        }
        _ => Err(format!("unsupported workspace member glob {member}: expected <dir>/<prefix>*")),
    }
}

/// Member manifests of `[workspace] members`; a `<dir>/<prefix>*` member expands to the manifest of
/// every directory `list_directories` names under `<dir>` whose name starts with `<prefix>`, as
/// Cargo's member glob does.
fn workspace_member_manifests(contents: &str, list_directories: ListDirectories) -> Result<Vec<PathBuf>, String> {
    let mut manifests = Vec::new();
    let mut in_workspace = false;
    let mut in_members = false;
    for raw_line in contents.lines() {
        let line = raw_line.trim();
        if line.starts_with('[') && !in_members {
            in_workspace = line == "[workspace]";
            continue;
        }
        if in_workspace && line.starts_with("members = [") {
            in_members = true;
        }
        if in_members {
            for member in quoted_strings(line) {
                if let Some((parent, prefix)) = member_glob(&member)? {
                    let directories = list_directories(parent)?;
                    let matching = directories.iter().filter(|name| name.starts_with(prefix));
                    manifests.extend(matching.map(|name| Path::new(parent).join(name).join("Cargo.toml")));
                } else if member == "." {
                    manifests.push(PathBuf::from("Cargo.toml"));
                } else {
                    manifests.push(PathBuf::from(member).join("Cargo.toml"));
                }
            }
            if line.contains(']') {
                in_members = false;
            }
        }
    }
    if contents.lines().any(|line| line.trim() == PACKAGE_SECTION)
        && !manifests.iter().any(|path| path == Path::new("Cargo.toml"))
    {
        manifests.push(PathBuf::from("Cargo.toml"));
    }
    Ok(manifests)
}

/// Sorted names of the directories directly under `parent`.
fn subdirectories(parent: &Path) -> Result<Vec<String>, String> {
    let entries = fs::read_dir(parent).map_err(|error| format!("{}: {error}", parent.display()))?;
    let mut names = Vec::new();
    for entry in entries {
        let entry = entry.map_err(|error| format!("{}: {error}", parent.display()))?;
        if entry.path().is_dir() {
            names.push(entry.file_name().to_string_lossy().into_owned());
        }
    }
    names.sort();
    Ok(names)
}

fn validate_workspace_coverage(
    workspace_manifest: &str,
    list_directories: ListDirectories,
    rules: &[Rule],
) -> Result<(), String> {
    let manifests = workspace_member_manifests(workspace_manifest, list_directories)?;
    for manifest in &manifests {
        let count = rules
            .iter()
            .filter(|rule| rule.kind == RuleKind::Package && rule.path == *manifest)
            .count();
        if count != 1 {
            return Err(format!(
                "workspace package {} must have exactly one package rule; found {count}",
                manifest.display()
            ));
        }
    }

    let strict = rules.iter().any(|rule| rule.kind == RuleKind::WorkspacePackageSet);
    if strict {
        for rule in rules.iter().filter(|rule| rule.kind == RuleKind::Package) {
            if !manifests.contains(&rule.path) {
                return Err(format!(
                    "unknown package rule outside the workspace set: {}",
                    rule.path.display()
                ));
            }
        }
    }
    Ok(())
}

fn run() -> Result<(), String> {
    run_self_tests();
    let root = repository_root()?;
    let policy_path = root.join(POLICY_FILE);
    let policy = read_required(&policy_path)?;
    let rules = parse_policy(&policy)?;
    let workspace_manifest = fs::read_to_string(root.join("Cargo.toml")).unwrap_or_default();
    let list_directories = |parent: &str| subdirectories(&root.join(parent));
    validate_workspace_coverage(&workspace_manifest, &list_directories, &rules)?;

    let mut failures = Vec::new();
    for rule in &rules {
        if let Err(error) = check_rule(&root, &workspace_manifest, rule) {
            failures.push(error);
        }
    }
    if !failures.is_empty() {
        return Err(failures.join("\n"));
    }
    println!("license boundary valid: {} rules", rules.len());
    Ok(())
}

fn main() {
    if let Err(error) = run() {
        eprintln!("license boundary invalid:\n{error}");
        std::process::exit(1);
    }
}
