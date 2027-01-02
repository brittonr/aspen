use super::*;

pub(super) type IoValue = preserves::IOValue;
pub(super) type Result<T> = molten_node_host::error::Result<T>;
pub(super) type OrderedSet<T> = std::collections::BTreeSet<T>;

pub(super) const RELEASE_PROFILE_SCHEMA: &str = "molten.prod-ops.release-profile-validation.v1";
pub(super) const STACK_PROVENANCE_SCHEMA: &str = "molten.evidence.stack-provenance-release-gate.v1";
pub(super) const DECISION_PASS: &str = "pass";
pub(super) const DECISION_DENY: &str = "deny";
pub(super) const MAX_REFS: usize = 128;
pub(super) const MAX_HASHES: usize = 64;
pub(super) const MAX_CAVEATS: usize = 128;
pub(super) const MAX_DIAGNOSTICS: usize = 4096;
const BLAKE3_PREFIX: &str = "blake3:";
const BLAKE3_DIGEST_HEX_LEN: usize = 64;
const ZERO_DIGIT: char = '0';
const DUMMY_A_DIGIT: char = 'a';
const DUMMY_F_DIGIT: char = 'f';
const FIXTURE_MARKER: &str = "fixture";
const PLACEHOLDER_MARKER: &str = "placeholder";
const EVIDENCE_ONLY_CAVEAT: &str = "release profile validation is release-review evidence only and does not grant runtime authority, policy admission, provenance trust, source-gate acceptance, resource rights, transport trust, retention clearance, destructive-operation permission, deployment trust, or release eligibility by itself";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EvidenceRefs {
    pub source_gate_ref: Option<String>,
    pub policy_ref: Option<String>,
    pub octet_ref: Option<String>,
    pub cairn_ref: Option<String>,
    pub stack_provenance_ref: Option<String>,
    pub production_profile_ref: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Freshness {
    pub expected_generated_export_ref: Option<String>,
    pub actual_generated_export_ref: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Input {
    pub profile_id: String,
    pub tier: String,
    pub candidate_ref: Option<String>,
    pub evidence_refs: EvidenceRefs,
    pub freshness: Freshness,
    pub stack_provenance_required: bool,
    pub accepted_valence_policy_hashes: Vec<String>,
    pub caveats: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Validation {
    pub decision: String,
    pub diagnostics: Vec<String>,
    pub validation_ref: String,
    pub value: IoValue,
}

// r[impl molten.prod_ops.release_profile.tiers]
// r[impl molten.prod_ops.release_profile.no_placeholder_refs]
// r[impl molten.prod_ops.release_profile.freshness]
// r[impl molten.prod_ops.release_profile.fixtures]
// r[impl molten.prod_ops.release_profile.candidate_binding]
// r[impl molten.evidence.stack_provenance.release_required]
// r[impl molten.evidence.stack_provenance.non_placeholder_hashes]
pub fn validate(input: &Input) -> Result<Validation> {
    validate_text(lbl("release profile id"), &input.profile_id)?;
    crate::bounded::ensure_within::<MAX_REFS>(optional_ref_count(&input.evidence_refs), "release evidence refs")?;
    crate::bounded::ensure_within::<MAX_HASHES>(
        input.accepted_valence_policy_hashes.len(),
        "accepted valence policy hashes",
    )?;
    crate::bounded::ensure_within::<MAX_CAVEATS>(input.caveats.len(), "release profile caveats")?;
    let mut diagnostics = Vec::new();
    diagnostics.extend(validate_tier(&input.tier));
    validate_caveats(&input.caveats)?;
    diagnostics.extend(validate_candidate_ref(input));
    diagnostics.extend(validate_refs(input));
    diagnostics.extend(validate_stack_provenance(input));
    diagnostics.extend(validate_freshness(input));
    diagnostics.extend(validate_valence_policy_hashes(input)?);
    diagnostics.sort();
    diagnostics.dedup();
    crate::bounded::ensure_within::<MAX_DIAGNOSTICS>(diagnostics.len(), "release profile diagnostics")?;
    let decision = if diagnostics.is_empty() {
        DECISION_PASS
    } else {
        DECISION_DENY
    };
    let value = value(input, decision, &diagnostics)?;
    let validation_ref = molten_preserves_shell::canonical_hash(&value)?;
    debug_assert!(!validation_ref.is_empty());
    debug_assert_eq!(decision == DECISION_PASS, diagnostics.is_empty());
    Ok(Validation {
        decision: decision.to_string(),
        diagnostics,
        validation_ref,
        value,
    })
}

fn validate_tier(tier: &str) -> Option<String> {
    match tier {
        "development" | "pilot" | "release" => None,
        other => Some(format!("unsupported-release-profile-tier:{other}")),
    }
}

fn validate_candidate_ref(input: &Input) -> Vec<String> {
    if input.tier != "release" {
        return Vec::new();
    }
    let mut diagnostics = Vec::new();
    match input.candidate_ref.as_ref() {
        Some(candidate_ref) => {
            diagnostics.extend(stale_ref_diagnostic(lbl("candidate"), candidate_ref));
            if is_placeholder_ref(candidate_ref) {
                diagnostics.push("placeholder-release-candidate-ref".to_string());
            }
        }
        None => diagnostics.push("missing-release-candidate-ref".to_string()),
    }
    diagnostics
}

fn validate_refs(input: &Input) -> Vec<String> {
    let is_release = input.tier == "release";
    let pairs = evidence_ref_pairs(&input.evidence_refs);
    let mut diagnostics = Vec::with_capacity(pairs.len().saturating_mul(2));
    for (field, reference) in pairs {
        match reference {
            Some(reference) => {
                diagnostics.extend(stale_ref_diagnostic(lbl(field), reference));
                if is_release && is_placeholder_ref(reference) {
                    diagnostics.push(format!("placeholder-release-ref:{field}"));
                }
            }
            None if is_release => diagnostics.push(format!("missing-release-ref:{field}")),
            None => {}
        }
    }
    diagnostics
}

fn validate_stack_provenance(input: &Input) -> Vec<String> {
    if input.tier != "release" {
        return Vec::new();
    }
    let mut diagnostics = Vec::new();
    if !input.stack_provenance_required {
        diagnostics.push("release-stack-provenance-optional".to_string());
    }
    if input.evidence_refs.stack_provenance_ref.is_none() {
        diagnostics.push("missing-release-stack-provenance".to_string());
    }
    diagnostics
}

fn validate_freshness(input: &Input) -> Vec<String> {
    if input.tier != "release" {
        return Vec::new();
    }
    debug_assert_eq!(input.tier, "release");
    let mut diagnostics = Vec::new();
    match (
        input.freshness.expected_generated_export_ref.as_ref(),
        input.freshness.actual_generated_export_ref.as_ref(),
    ) {
        (Some(expected), Some(actual)) => {
            diagnostics.extend(stale_ref_diagnostic(lbl("expected-generated-export"), expected));
            diagnostics.extend(stale_ref_diagnostic(lbl("actual-generated-export"), actual));
            if expected != actual {
                diagnostics.push(format!("stale-generated-profile:expected={expected}:actual={actual}"));
            }
            if is_placeholder_ref(expected) || is_placeholder_ref(actual) {
                diagnostics.push("placeholder-generated-profile-ref".to_string());
            }
        }
        (None, _) => diagnostics.push("missing-expected-generated-export-ref".to_string()),
        (_, None) => diagnostics.push("missing-actual-generated-export-ref".to_string()),
    }
    debug_assert!(!diagnostics.is_empty() || input.freshness.actual_generated_export_ref.is_some());
    diagnostics
}

fn validate_valence_policy_hashes(input: &Input) -> Result<Vec<String>> {
    let mut seen = OrderedSet::new();
    let mut diagnostics =
        Vec::with_capacity(input.accepted_valence_policy_hashes.len().saturating_mul(2).saturating_add(1));
    if input.tier == "release" && input.accepted_valence_policy_hashes.is_empty() {
        diagnostics.push("missing-valence-policy-hash".to_string());
    }
    for hash in &input.accepted_valence_policy_hashes {
        validate_text(lbl("valence policy hash"), hash)?;
        if !seen.insert(hash.clone()) {
            diagnostics.push(format!("duplicate-valence-policy-hash:{hash}"));
        }
        if is_placeholder_hash(hash) {
            diagnostics.push(format!("placeholder-valence-policy-hash:{hash}"));
        }
    }
    Ok(diagnostics)
}

fn validate_caveats(caveats: &[String]) -> Result<()> {
    for caveat in caveats {
        validate_text(lbl("release profile caveat"), caveat)?;
    }
    Ok(())
}

fn evidence_ref_pairs(refs: &EvidenceRefs) -> [(&'static str, Option<&String>); 6] {
    [
        ("source-gate", refs.source_gate_ref.as_ref()),
        ("policy", refs.policy_ref.as_ref()),
        ("octet", refs.octet_ref.as_ref()),
        ("cairn", refs.cairn_ref.as_ref()),
        ("stack-provenance", refs.stack_provenance_ref.as_ref()),
        ("production-profile", refs.production_profile_ref.as_ref()),
    ]
}

fn optional_ref_count(refs: &EvidenceRefs) -> usize {
    evidence_ref_pairs(refs).iter().filter(|(_, reference)| reference.is_some()).count()
}

fn is_placeholder_ref(reference: &str) -> bool {
    if !reference.starts_with(BLAKE3_PREFIX) {
        return true;
    }
    let digest = &reference[BLAKE3_PREFIX.len()..];
    is_placeholder_hash(digest) || contains_placeholder_marker(reference)
}

fn is_placeholder_hash(hash: &str) -> bool {
    hash.len() != BLAKE3_DIGEST_HEX_LEN
        || all_same(hash, ZERO_DIGIT)
        || all_same(hash, DUMMY_A_DIGIT)
        || all_same(hash, DUMMY_F_DIGIT)
        || contains_placeholder_marker(hash)
}

fn all_same(value: &str, needle: char) -> bool {
    value.chars().all(|character| character == needle)
}

fn contains_placeholder_marker(value: &str) -> bool {
    let lower = value.to_ascii_lowercase();
    lower.contains(FIXTURE_MARKER) || lower.contains(PLACEHOLDER_MARKER)
}

fn stale_ref_diagnostic(label: molten_preserves_shell::FieldLabel<'_>, reference: &str) -> Option<String> {
    validate_ref(reference, label)
        .err()
        .map(|error| format!("stale-release-ref:{}:{reference}:{error}", label.0))
}

fn value(input: &Input, decision: &str, diagnostics: &[String]) -> Result<IoValue> {
    Ok(record("release-profile-validation-v1", vec![
        string(RELEASE_PROFILE_SCHEMA),
        string(STACK_PROVENANCE_SCHEMA),
        field_string(lbl("decision"), decision),
        field_string(lbl("profile-id"), &input.profile_id),
        field_string(lbl("tier"), &input.tier),
        field_string(lbl("candidate-ref"), input.candidate_ref.as_deref().unwrap_or("none")),
        evidence_refs_value(&input.evidence_refs),
        freshness_value(&input.freshness),
        record("stack-provenance-required", vec![bool_value(input.stack_provenance_required)]),
        field_sequence("accepted-valence-policy-hashes", string_values(&input.accepted_valence_policy_hashes)?),
        field_sequence("diagnostics", string_values(diagnostics)?),
        field_sequence("caveats", string_values(&caveats(&input.caveats))?),
    ]))
}

fn evidence_refs_value(refs: &EvidenceRefs) -> IoValue {
    record(
        "evidence-refs",
        evidence_ref_pairs(refs)
            .iter()
            .map(|(field, reference)| field_string(lbl(field), reference.map(String::as_str).unwrap_or("none")))
            .collect(),
    )
}

fn freshness_value(freshness: &Freshness) -> IoValue {
    let expected = freshness.expected_generated_export_ref.as_deref().unwrap_or("none");
    let actual = freshness.actual_generated_export_ref.as_deref().unwrap_or("none");
    record("freshness", vec![
        field_string(lbl("expected-generated-export-ref"), expected),
        field_string(lbl("actual-generated-export-ref"), actual),
    ])
}

fn caveats(caveats: &[String]) -> Vec<String> {
    let mut output = caveats.to_vec();
    output.push(EVIDENCE_ONLY_CAVEAT.to_string());
    output
}
