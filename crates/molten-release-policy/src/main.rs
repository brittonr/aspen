mod declared;
mod observe;

const DEFAULT_PROFILE: &str = "config/release-dependencies/profile.ncl";
const EVIDENCE_SOURCE_SEPARATOR: char = '=';

struct Arguments {
    root: std::path::PathBuf,
    profile: std::path::PathBuf,
    evidence_sources: std::collections::BTreeMap<String, std::path::PathBuf>,
}

fn main() {
    if let Err(error) = run(std::env::args_os) {
        eprintln!("release dependency validation failed:\n{error}");
        std::process::exit(1);
    }
}

/// Validates the repository named by the process arguments that `argument_source` captures at the
/// shell boundary.
fn run<I>(argument_source: impl FnOnce() -> I) -> Result<(), String>
where I: Iterator<Item = std::ffi::OsString> {
    let arguments = parse_arguments(argument_source().skip(1))?;
    let profile_path = resolve_path(&arguments.root, &arguments.profile);
    let profile = declared::load_profile(&profile_path)?;
    let observations = observe::repository_observation(&arguments.root, &profile, &arguments.evidence_sources)?;
    let input = molten_core::release_dependency::ReleaseDependencyInput {
        dependencies: profile.dependency_expectations()?,
        observations: observations.dependencies,
        registry_dependencies: profile.registry_dependency_expectations()?,
        registry_observations: observations.registry_dependencies,
        resolved_package_identities: observations.resolved_package_identities,
        unprofiled_git_dependencies: observations.unprofiled_git_dependencies,
        canonical_valence: profile.canonical_valence_authority(),
        archive_receipts: profile.archive_expectations(),
        archive_observations: observations.archive_receipts,
        distribution: profile.distribution_profile(),
        distribution_observation: observations.distribution,
    };
    let report = molten_core::release_dependency::validate_release_dependencies(&input);
    let report_blake3 = blake3::hash(report.canonical_material.as_bytes()).to_hex().to_string();
    debug_assert_eq!(report_blake3.len(), 64);
    if report.is_valid() {
        println!(
            "release-dependency-profile decision=pass rows={} archives={} report_blake3={report_blake3}",
            input.dependencies.len(),
            input.archive_receipts.len()
        );
        return Ok(());
    }
    debug_assert!(!report.is_valid());
    let diagnostics = report
        .diagnostics
        .iter()
        .map(|diagnostic| {
            format!(
                "{:?}: {}: {} [rule={} facts={}]",
                diagnostic.code,
                diagnostic.subject,
                diagnostic.message,
                diagnostic.rule_id,
                diagnostic.supporting_facts.join(",")
            )
        })
        .collect::<Vec<_>>()
        .join("\n");
    Err(format!("decision=deny report_blake3={report_blake3}\n{diagnostics}"))
}

fn parse_arguments(arguments: impl Iterator<Item = std::ffi::OsString>) -> Result<Arguments, String> {
    let mut root = std::path::PathBuf::from(".");
    let mut profile = std::path::PathBuf::from(DEFAULT_PROFILE);
    let mut evidence_sources = std::collections::BTreeMap::new();
    let mut arguments = arguments;
    while let Some(argument) = arguments.next() {
        let argument = decode_utf8_arg(argument)?;
        match argument.as_str() {
            "--root" => root = next_path(&mut arguments, "--root")?,
            "--profile" => profile = next_path(&mut arguments, "--profile")?,
            "--evidence-source" => {
                let value = next_string(&mut arguments, "--evidence-source")?;
                insert_evidence_source(&mut evidence_sources, &value)?;
            }
            "--help" | "-h" => {
                return Err(
                    "usage: molten-release-policy [--root PATH] [--profile PATH] --evidence-source ID=PATH ..."
                        .to_owned(),
                );
            }
            other => return Err(format!("unknown argument: {other}")),
        }
    }
    debug_assert!(arguments.next().is_none());
    debug_assert!(evidence_sources.keys().all(|key| !key.is_empty()));
    Ok(Arguments {
        root,
        profile,
        evidence_sources,
    })
}

fn decode_utf8_arg(argument: std::ffi::OsString) -> Result<String, String> {
    argument.into_string().map_err(|_| "arguments must be valid UTF-8".to_owned())
}

fn insert_evidence_source(
    evidence_sources: &mut std::collections::BTreeMap<String, std::path::PathBuf>,
    value: &str,
) -> Result<(), String> {
    let (id, path) = value
        .split_once(EVIDENCE_SOURCE_SEPARATOR)
        .ok_or_else(|| "--evidence-source must use ID=PATH".to_owned())?;
    if id.is_empty() || path.is_empty() {
        return Err("--evidence-source ID and PATH must not be empty".to_owned());
    }
    if evidence_sources.insert(id.to_owned(), std::path::PathBuf::from(path)).is_some() {
        return Err(format!("duplicate --evidence-source id: {id}"));
    }
    Ok(())
}

fn next_path(
    arguments: &mut impl Iterator<Item = std::ffi::OsString>,
    flag: &str,
) -> Result<std::path::PathBuf, String> {
    Ok(std::path::PathBuf::from(next_string(arguments, flag)?))
}

fn next_string(arguments: &mut impl Iterator<Item = std::ffi::OsString>, flag: &str) -> Result<String, String> {
    arguments
        .next()
        .ok_or_else(|| format!("{flag} requires a value"))?
        .into_string()
        .map_err(|_| format!("{flag} value must be valid UTF-8"))
}

fn resolve_path(root: &std::path::Path, path: &std::path::Path) -> std::path::PathBuf {
    if path.is_absolute() {
        path.to_path_buf()
    } else {
        root.join(path)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const EXPECTED_EVIDENCE_SOURCE_COUNT: usize = 2;

    #[test]
    fn argument_parser_accepts_distinct_evidence_sources() {
        let arguments = [
            "--root",
            "fixture",
            "--evidence-source",
            "valence-integrity=/nix/store/valence-src",
            "--evidence-source",
            "octet-cutover=/nix/store/octet-toolchain",
        ];
        let parsed = parse_arguments(arguments.into_iter().map(std::ffi::OsString::from)).expect("arguments parse");
        assert_eq!(parsed.root, std::path::Path::new("fixture"));
        assert_eq!(parsed.evidence_sources.len(), EXPECTED_EVIDENCE_SOURCE_COUNT);
    }

    #[test]
    fn argument_parser_rejects_duplicate_and_malformed_evidence_sources() {
        let duplicate = ["--evidence-source", "receipt=one", "--evidence-source", "receipt=two"];
        assert!(parse_arguments(duplicate.into_iter().map(std::ffi::OsString::from)).is_err());
        let malformed = ["--evidence-source", "missing-separator"];
        assert!(parse_arguments(malformed.into_iter().map(std::ffi::OsString::from)).is_err());
    }

    #[test]
    fn argument_parser_never_substitutes_sibling_checkouts_for_missing_evidence_sources() {
        let parsed =
            parse_arguments(["--root", "fixture"].into_iter().map(std::ffi::OsString::from)).expect("arguments parse");
        assert!(parsed.evidence_sources.is_empty());
    }
}
