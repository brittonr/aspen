//! Boundary coverage gates and evidence matrix manifests.

use super::model::*;
use super::vocabulary::*;
use crate::denial::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

type Requirements = alloc::collections::BTreeMap<String, crate::conformance::RequirementInput>;
type Covered = alloc::collections::BTreeSet<String>;

/// Every required boundary class and polarity is observed with canonical evidence or explicitly
/// exempted as diagnostic-only.
// r[impl molten.testing.boundary_coverage.gate]
// r[impl molten.testing.boundary_coverage.positive_negative]
// r[impl molten.testing.boundary_coverage.exemptions]
pub fn build_boundary_coverage_gate(input: &BoundaryCoverageGateInput) -> Result<BoundaryCoverageGate> {
    validate_ref(&input.report_ref, molten_preserves_core::view::FieldLabel("boundary report"))?;
    validate_ref(&input.suite_ref, molten_preserves_core::view::FieldLabel("boundary suite"))?;
    ensure_bound(input.required.len(), "boundary requirements")?;
    ensure_bound(input.observed.len(), "boundary observations")?;
    ensure_bound(input.exemptions.len(), "boundary exemptions")?;
    let mut diagnostics = Vec::with_capacity(input.required.len());
    let mut observed = Covered::new();
    for item in &input.observed {
        diagnostics.extend(validate_boundary_observation(item)?);
        observed.insert(boundary_key(BoundaryKey {
            class: &item.class,
            polarity: &item.polarity,
        }));
    }
    let mut exemptions = Covered::new();
    for item in &input.exemptions {
        diagnostics.extend(validate_boundary_exemption(item)?);
        exemptions.insert(item.class.clone());
    }
    let mut missing = Vec::with_capacity(input.required.len());
    for requirement in &input.required {
        validate_boundary_requirement(requirement)?;
        let key = boundary_key(BoundaryKey {
            class: &requirement.class,
            polarity: &requirement.polarity,
        });
        if observed.contains(&key) || exemptions.contains(&requirement.class) {
            continue;
        }
        diagnostics.push(format!("missing-boundary:{key}:{}", requirement.requirement_id));
        missing.push(key);
    }
    diagnostics.sort();
    diagnostics.dedup();
    let observed_classes = observed.into_iter().collect::<Vec<_>>();
    let decision = decision_for(&diagnostics);
    let value = super::encode::boundary_gate_value(input, decision, &observed_classes, &missing, &diagnostics)?;
    debug_assert_eq!(decision == DECISION_PASS, diagnostics.is_empty());
    debug_assert!(missing.len() <= input.required.len());
    Ok(BoundaryCoverageGate {
        decision: decision.to_owned(),
        observed_classes,
        missing_classes: missing,
        diagnostics,
        gate_ref: molten_preserves_core::build::canonical_hash(&value),
        value,
    })
}

/// Every changed or evidence requirement has one positive and one negative row with canonical,
/// non-placeholder evidence, or a reviewed exemption.
// r[impl molten.testing.evidence_matrix.checked_in_manifest]
// r[impl molten.testing.evidence_matrix.changed_requirement_gate]
// r[impl molten.testing.evidence_matrix.receipt_backed_entries]
// r[impl molten.testing.evidence_matrix.exemptions]
pub fn build_matrix_manifest(input: &MatrixInput) -> Result<MatrixManifest> {
    ensure_bound(input.requirements.len(), "matrix requirements")?;
    ensure_bound(input.entries.len(), "matrix entries")?;
    ensure_bound(input.exemptions.len(), "matrix exemptions")?;
    let requirements = requirement_map(&input.requirements)?;
    let mut diagnostics = Vec::with_capacity(input.entries.len());
    let mut duplicate_keys = Covered::new();
    let mut commands = Covered::new();
    let (mut positive, mut negative) = (Covered::new(), Covered::new());
    for entry in &input.entries {
        diagnostics.extend(validate_matrix_entry(entry, &requirements)?);
        let key = format!("{}|{}|{}|{}", entry.requirement_id, entry.coverage_kind, entry.evidence_scope, entry.target);
        if !duplicate_keys.insert(key.clone()) {
            diagnostics.push(format!("duplicate-entry:{key}"));
        }
        // One executed command is evidence for one row; reusing it across
        // rows (or across positive and negative) aliases unrelated claims.
        if !commands.insert(entry.command.clone()) {
            diagnostics.push(format!("aliased-command:{}", entry.command));
        }
        match entry.coverage_kind.as_str() {
            "positive" => positive.insert(entry.requirement_id.clone()),
            "negative" => negative.insert(entry.requirement_id.clone()),
            _ => false,
        };
    }
    let mut exempt = Covered::new();
    for exemption in &input.exemptions {
        diagnostics.extend(validate_matrix_exemption(exemption, &requirements)?);
        exempt.insert(exemption.requirement_id.clone());
    }
    let (missing_positive, missing_negative) = missing_coverage(&requirements, &exempt, &positive, &negative);
    diagnostics.extend(missing_positive.iter().map(|id| format!("missing-positive:{id}")));
    diagnostics.extend(missing_negative.iter().map(|id| format!("missing-negative:{id}")));
    diagnostics.sort();
    diagnostics.dedup();
    let decision = decision_for(&diagnostics);
    let value = super::encode::matrix_value(input, decision, &missing_positive, &missing_negative, &diagnostics)?;
    debug_assert_eq!(decision == DECISION_PASS, diagnostics.is_empty());
    debug_assert!(missing_positive.len() <= requirements.len());
    Ok(MatrixManifest {
        decision: decision.to_owned(),
        diagnostics,
        missing_positive,
        missing_negative,
        manifest_ref: molten_preserves_core::build::canonical_hash(&value),
        value,
    })
}

/// The changed or evidence requirements, not exempted, that lack a positive and a negative row.
fn missing_coverage(
    requirements: &Requirements,
    exempt: &Covered,
    positive: &Covered,
    negative: &Covered,
) -> (Vec<String>, Vec<String>) {
    let needing = requirements
        .values()
        .filter(|requirement| requirement.changed || requirement.kind == "evidence")
        .filter(|requirement| !exempt.contains(&requirement.id));
    let missing = |covered: &Covered| -> Vec<String> {
        needing
            .clone()
            .filter(|requirement| !covered.contains(&requirement.id))
            .map(|requirement| requirement.id.clone())
            .collect()
    };
    (missing(positive), missing(negative))
}

fn validate_boundary_observation(item: &BoundaryObservationInput) -> Result<Vec<String>> {
    validate_boundary_polarity(&item.polarity)?;
    validate_text(molten_preserves_core::view::FieldLabel("boundary requirement id"), &item.requirement_id)?;
    let stale = validate_ref(&item.evidence_ref, molten_preserves_core::view::FieldLabel("boundary evidence"))
        .err()
        .map(|error| format!("stale-evidence-ref:{}:{}", item.class, error.nested()));
    Ok(boundary_class_issue(&item.class).into_iter().chain(stale).collect())
}

fn validate_boundary_requirement(item: &BoundaryRequirementInput) -> Result<()> {
    if let Some(issue) = boundary_class_issue(&item.class) {
        return Err(KernelError::invalid(issue));
    }
    validate_boundary_polarity(&item.polarity)?;
    validate_text(molten_preserves_core::view::FieldLabel("boundary requirement id"), &item.requirement_id)
}

fn validate_boundary_exemption(item: &BoundaryCoverageExemptionInput) -> Result<Vec<String>> {
    validate_text(molten_preserves_core::view::FieldLabel("boundary exemption reason"), &item.reason)?;
    validate_text(molten_preserves_core::view::FieldLabel("boundary exemption scope"), &item.scope)?;
    validate_text(molten_preserves_core::view::FieldLabel("boundary exemption caveat"), &item.caveat)?;
    let caveat_issue =
        (item.caveat != "diagnostic-only").then(|| format!("exemption-caveat-not-diagnostic-only:{}", item.class));
    let evidence_issue =
        validate_ref(&item.evidence_ref, molten_preserves_core::view::FieldLabel("boundary exemption evidence"))
            .err()
            .map(|error| format!("exemption-without-evidence:{}:{}", item.class, error.nested()));
    Ok([boundary_class_issue(&item.class), caveat_issue, evidence_issue].into_iter().flatten().collect())
}

fn boundary_class_issue(class: &str) -> Option<String> {
    (!ALLOWED_BOUNDARY_CLASSES.contains(&class)).then(|| format!("unsupported-boundary-class:{class}"))
}

fn validate_boundary_polarity(polarity: &str) -> Result<()> {
    match polarity {
        "positive" | "negative" | "diagnostic" => Ok(()),
        other => Err(KernelError::invalid(format!("unsupported boundary polarity {other}"))),
    }
}

struct BoundaryKey<'a> {
    class: &'a str,
    polarity: &'a str,
}

fn boundary_key(key: BoundaryKey<'_>) -> String {
    format!("{}:{}", key.polarity, key.class)
}

fn requirement_map(requirements: &[crate::conformance::RequirementInput]) -> Result<Requirements> {
    let mut output = Requirements::new();
    for requirement in requirements {
        validate_text(molten_preserves_core::view::FieldLabel("requirement id"), &requirement.id)?;
        if output.insert(requirement.id.clone(), requirement.clone()).is_some() {
            return Err(KernelError::invalid(format!("duplicate requirement {}", requirement.id)));
        }
    }
    Ok(output)
}

/// The fallible field checks run first, in field order; every other finding is a diagnostic.
fn validate_matrix_entry(entry: &MatrixEntryInput, requirements: &Requirements) -> Result<Vec<String>> {
    validate_text(molten_preserves_core::view::FieldLabel("matrix requirement id"), &entry.requirement_id)?;
    validate_text(molten_preserves_core::view::FieldLabel("matrix target"), &entry.target)?;
    validate_text(molten_preserves_core::view::FieldLabel("matrix command"), &entry.command)?;
    ensure_ref_bound(entry.artifact_refs.len(), "matrix artifact")?;
    entry
        .caveats
        .iter()
        .try_for_each(|caveat| validate_text(molten_preserves_core::view::FieldLabel("matrix caveat"), caveat))?;
    let id = &entry.requirement_id;
    let kind = &entry.coverage_kind;
    let findings = [
        (!requirements.contains_key(id)).then(|| format!("stale-requirement-id:{id}")),
        (!matches!(kind.as_str(), "positive" | "negative")).then(|| format!("unsupported-coverage-kind:{kind}")),
        super::profiles::scope_issue(&entry.evidence_scope),
        entry.artifact_refs.is_empty().then(|| format!("missing-artifact-ref:{id}")),
        entry.receipt_ref.as_ref().and_then(|reference| {
            stale_ref_diagnostic(reference, molten_preserves_core::view::FieldLabel("matrix receipt"))
        }),
    ];
    let stale = entry.artifact_refs.iter().filter_map(|reference| {
        stale_ref_diagnostic(reference, molten_preserves_core::view::FieldLabel("matrix artifact"))
    });
    let placeholders = entry
        .artifact_refs
        .iter()
        .chain(entry.receipt_ref.as_ref())
        .filter(|reference| is_placeholder_ref(reference))
        .map(|reference| format!("placeholder-ref:{id}:{reference}"));
    debug_assert!(!entry.requirement_id.trim().is_empty());
    debug_assert!(!entry.target.trim().is_empty());
    Ok(findings.into_iter().flatten().chain(stale).chain(placeholders).collect())
}

fn validate_matrix_exemption(exemption: &MatrixExemptionInput, requirements: &Requirements) -> Result<Vec<String>> {
    validate_text(molten_preserves_core::view::FieldLabel("matrix exemption requirement"), &exemption.requirement_id)?;
    validate_text(molten_preserves_core::view::FieldLabel("matrix exemption reason"), &exemption.reason)?;
    validate_text(molten_preserves_core::view::FieldLabel("matrix exemption scope"), &exemption.scope)?;
    validate_text(molten_preserves_core::view::FieldLabel("matrix exemption review note"), &exemption.review_note)?;
    let id = &exemption.requirement_id;
    let reference = &exemption.evidence_ref;
    let findings = [
        (!requirements.contains_key(id)).then(|| format!("stale-exemption-requirement:{id}")),
        stale_ref_diagnostic(reference, molten_preserves_core::view::FieldLabel("matrix exemption evidence")),
        is_placeholder_ref(reference).then(|| format!("placeholder-ref:{id}:{reference}")),
    ];
    Ok(findings.into_iter().flatten().collect())
}
