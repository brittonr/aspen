#!/usr/bin/env -S cargo -q -Zscript
---
[dependencies]
molten = { path = ".." }
serde = { version = "=1.0.228", features = ["derive"] }
serde_json = "=1.0.149"
tempfile = "3"
---
//! Diagnostic readback, never an execution or release authority.
//!
//! Enforces exact-subject native artifact validation for local/simulation rows and dedicated
//! per-family provenance validation (`molten::testbed::dynamic_evidence`) for `nixos-vm` and
//! `cross-host` rows (`r[impl molten.capability_qualification.native_cross_host_producers]`).

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

#[path = "capability-report/model.rs"]
mod model;
#[path = "capability-report/artifacts.rs"]
mod artifacts;
#[path = "capability-report/report.rs"]
mod report;
#[path = "capability-report/controls.rs"]
mod controls;

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("capability report denied: {error}");
            ExitCode::FAILURE
        }
    }
}

fn run() -> Result<(), String> {
    let mut args = std::env::args().skip(1);
    let mut matrix = None;
    let mut input = None;
    let mut mapping = PathBuf::from("config/capability-report/capabilities.json");
    let mut dynamic_declaration = None;
    let mut dynamic_bundle_root = None;
    let mut markdown_out = None;
    let mut json_out = None;
    let mut canonical_out = None;
    while let Some(flag) = args.next() {
        if flag == "--self-test" {
            controls::run()?;
            return verify_dynamic_provenance_self_test();
        }
        let value = args.next().ok_or_else(|| format!("{flag} requires a path"))?;
        match flag.as_str() {
            "--matrix" => matrix = Some(PathBuf::from(value)),
            "--input" => input = Some(PathBuf::from(value)),
            "--mapping" => mapping = PathBuf::from(value),
            "--dynamic-declaration" => dynamic_declaration = Some(PathBuf::from(value)),
            "--dynamic-bundle-root" => dynamic_bundle_root = Some(PathBuf::from(value)),
            "--markdown-out" => markdown_out = Some(PathBuf::from(value)),
            "--json-out" => json_out = Some(PathBuf::from(value)),
            "--canonical-out" => canonical_out = Some(PathBuf::from(value)),
            _ => return Err(format!("unknown argument: {flag}")),
        }
    }
    let matrix = matrix.ok_or("missing --matrix")?;
    let input_path = input.ok_or("missing --input")?;
    let mut input: model::Input = read_json(&input_path)?;
    report::validate_subject(&input.subject)?;
    input.subject.feature_set.sort(); input.subject.adapter_refs.sort();
    for capability in &mut input.capabilities {
        for evidence in &mut capability.evidence {
            evidence.subject.feature_set.sort(); evidence.subject.adapter_refs.sort();
        }
    }
    let mapping: model::Mapping = read_json(&mapping)?;
    let matrix: model::Matrix = read_json(&matrix)?;
    let root = input_path.parent().unwrap_or(Path::new("."));
    let observations = if matches!(input.subject.environment, model::Environment::NixosVm | model::Environment::CrossHost) {
        read_dynamic_family_observations(&input, root, dynamic_declaration.as_deref(), dynamic_bundle_root.as_deref())?
    } else {
        artifacts::read_bundle(&input, root)
    };
    let result = report::build(&matrix, &mapping, &input, &observations)?;
    let json = serde_json::to_value(&result).map_err(|error| error.to_string())?;
    let canonical = molten::live_reliability::checker::canonical_value(&json)?;
    let report_ref = molten::codec::canonical_hash(&canonical).map_err(|error| error.to_string())?;
    let markdown = report::markdown(&result, &report_ref);
    if let Some(path) = markdown_out { write_file(&path, markdown.as_bytes())?; }
    if let Some(path) = json_out {
        let mut bytes = serde_json::to_vec_pretty(&json).map_err(|error| error.to_string())?;
        bytes.push(b'\n');
        write_file(&path, &bytes)?;
    }
    if let Some(path) = canonical_out {
        write_file(&path, &molten::codec::canonical_bytes(&canonical).map_err(|error| error.to_string())?)?;
    }
    print!("{markdown}");
    Ok(())
}

/// Validates every `nixos-vm` and `cross-host` family evidence entry through the dedicated
/// per-family native provenance verifier (`molten::testbed::dynamic_evidence`), enforcing exact
/// `binding_ref`, row-matched environment, independent physical placement readback for
/// `*-cross-host`, cross-family isolation, and leaving unexecuted rows `not-recorded`.
// r[impl molten.capability_qualification.native_cross_host_producers]
fn read_dynamic_family_observations(
    input: &model::Input,
    root: &Path,
    declaration_path: Option<&Path>,
    bundle_root: Option<&Path>,
) -> Result<BTreeMap<String, Vec<model::Observation>>, String> {
    if input.capabilities.iter().all(|capability| capability.evidence.is_empty()) {
        return Ok(input.capabilities.iter().map(|c| (c.id.clone(), Vec::new())).collect());
    }
    let decl_path = declaration_path.ok_or(
        "nixos-vm and cross-host capability evaluation requires --dynamic-declaration",
    )?;
    let decl_json: serde_json::Value = read_json(decl_path)?;
    let declaration = molten::testbed::dynamic_evidence::parse_dynamic_declaration(&decl_json)
        .map_err(|issue| format!("dynamic declaration denied: {issue}"))?;
    let artifacts_root = bundle_root.unwrap_or(root);
    let mut out = BTreeMap::new();
    for capability in &input.capabilities {
        let mut rows = Vec::new();
        for evidence in &capability.evidence {
            let family = molten::testbed::dynamic_evidence::CapabilityFamilyId::parse(&evidence.family)
                .ok_or_else(|| format!("unknown nixos-vm/cross-host family: {}", evidence.family))?;
            if family.capability_id() != capability.id {
                return Err(format!(
                    "cross-family substitution denied: family {} does not belong to capability {}",
                    evidence.family, capability.id
                ));
            }
            let doc: serde_json::Value = read_json(&root.join(&evidence.artifact_path))?;
            let mut reader = |rel: &str| {
                std::fs::read(artifacts_root.join(rel))
                    .map_err(|_| molten::testbed::dynamic_evidence::DynamicIssue::Read)
            };
            let verified = molten::testbed::dynamic_evidence::verify_family_evidence_json(
                family,
                &doc,
                &declaration,
                &input.subject.build_ref,
                &mut reader,
            );
            let mut obs = model::Observation {
                requirement_id: evidence.requirement_id.clone(),
                coverage_kind: evidence.coverage_kind.clone(),
                family: evidence.family.clone(),
                scenario: evidence.scenario.clone(),
                artifact_ref: evidence.artifact_ref.clone(),
                native_decision: "inconclusive".into(),
                canonical_decision: "inconclusive".into(),
                validated: false,
                exact_subject_bound: false,
                diagnostics: Vec::new(),
            };
            match verified {
                Ok(row) => {
                    let ref_matches = row.evidence_ref == evidence.artifact_ref && evidence.subject == input.subject;
                    obs.validated = ref_matches;
                    obs.exact_subject_bound = ref_matches;
                    obs.native_decision = if ref_matches { "pass".into() } else { "fail".into() };
                    obs.canonical_decision = obs.native_decision.clone();
                    if !ref_matches {
                        obs.diagnostics.push("family evidence digest or subject mismatch".into());
                    }
                }
                Err(issue) => {
                    obs.diagnostics.push(format!("per-family provenance denied: {issue}"));
                    return Err(format!("per-family provenance denied for {}: {issue}", evidence.family));
                }
            }
            rows.push(obs);
        }
        out.insert(capability.id.clone(), rows);
    }
    Ok(out)
}

/// Self-test verifying per-family capability inventory coverage against `capabilities.json` and
/// disjointness between static and dynamic evidence classes.
fn verify_dynamic_provenance_self_test() -> Result<(), String> {
    let mapping: model::Mapping = read_json(Path::new("config/capability-report/capabilities.json"))?;
    for cap in &mapping.capabilities {
        for family in &cap.families {
            if matches!(family.environment, model::Environment::NixosVm | model::Environment::CrossHost) {
                let parsed = molten::testbed::dynamic_evidence::CapabilityFamilyId::parse(&family.id)
                    .ok_or_else(|| format!("missing native producer mapping for {}", family.id))?;
                if parsed.capability_id() != cap.id || parsed.environment() != family.environment {
                    return Err(format!("mismatched producer metadata for {}", family.id));
                }
            }
        }
    }
    for class in molten::testbed::dynamic_evidence::DYNAMIC_EVIDENCE_CLASSES {
        if molten::testbed::dynamic_evidence::classes::is_static_production_class(class) {
            return Err(format!("dynamic class overlaps static allowlist: {class}"));
        }
    }
    Ok(())
}

fn read_json<T: for<'de> serde::Deserialize<'de>>(path: &Path) -> Result<T, String> {
    let bytes = std::fs::read(path).map_err(|error| format!("{}: {error}", path.display()))?;
    serde_json::from_slice(&bytes).map_err(|error| format!("{}: {error}", path.display()))
}

fn write_file(path: &Path, bytes: &[u8]) -> Result<(), String> {
    std::fs::write(path, bytes).map_err(|error| format!("{}: {error}", path.display()))
}
