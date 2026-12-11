use super::*;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

const LIMIT_REF: &str = "blake3:bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";

// r[verify molten.fabric_boundary.evidence_granularity]
#[test]
fn production_profile_records_semantic_boundaries_and_aggregates_internal_operations() {
    let summary = validate_fabric_evidence_profile(&default_production_evidence_profile(LIMIT_REF))
        .expect("bounded production evidence profile");

    assert_eq!(summary.class, FabricProfileClass::Production);
    assert_eq!(summary.aggregate_limit_ref.as_deref(), Some(LIMIT_REF));
    for boundary in REQUIRED_SEMANTIC_EVIDENCE_BOUNDARIES {
        assert!(summary.rules.contains(&EvidenceRule {
            boundary,
            emission: EvidenceEmission::CanonicalBoundaryReceipt,
        }));
    }
    for boundary in INTERNAL_EVIDENCE_BOUNDARIES {
        assert!(summary.rules.contains(&EvidenceRule {
            boundary,
            emission: EvidenceEmission::BoundedAggregate,
        }));
    }
}

// r[verify molten.fabric_boundary.evidence_granularity]
#[test]
fn production_profile_rejects_omitted_commit_and_per_packet_receipts() {
    let mut profile = default_production_evidence_profile(LIMIT_REF);
    for rule in &mut profile.rules {
        if rule.boundary == EvidenceBoundary::Commit {
            rule.emission = EvidenceEmission::Omitted;
        }
        if rule.boundary == EvidenceBoundary::InternalPacket {
            rule.emission = EvidenceEmission::CanonicalBoundaryReceipt;
        }
    }

    let issues = validate_fabric_evidence_profile(&profile).expect_err("unsafe evidence granularity must deny");

    assert!(issues.contains(&FabricEvidenceIssue::SemanticBoundaryNotCanonical(EvidenceBoundary::Commit)));
    assert!(
        issues.contains(&FabricEvidenceIssue::ProductionPerOperationInternalReceipt(EvidenceBoundary::InternalPacket))
    );
}

// r[verify molten.fabric_boundary.evidence_granularity]
#[test]
fn aggregate_evidence_requires_a_canonical_bounded_profile_ref() {
    let mut profile = default_production_evidence_profile("sha256:not-canonical");

    let malformed = validate_fabric_evidence_profile(&profile).expect_err("malformed limit ref must deny");
    assert!(malformed.contains(&FabricEvidenceIssue::MalformedAggregateLimitRef("sha256:not-canonical".to_string())));

    profile.aggregate_limit_ref = None;
    let missing = validate_fabric_evidence_profile(&profile).expect_err("missing limit ref must deny");
    assert!(missing.contains(&FabricEvidenceIssue::MissingAggregateLimitRef));
}

// r[verify molten.fabric_boundary.evidence_granularity]
#[test]
fn evidence_issues_keep_identity_rules_then_non_claim_order() {
    let mut profile = default_production_evidence_profile(LIMIT_REF);
    profile.schema = "molten.fabric.evidence-profile.v0".to_string();
    profile.profile_id = String::new();
    for rule in &mut profile.rules {
        if rule.boundary == EvidenceBoundary::Commit {
            rule.emission = EvidenceEmission::Omitted;
        }
        if rule.boundary == EvidenceBoundary::InternalPacket {
            rule.emission = EvidenceEmission::CanonicalBoundaryReceipt;
        }
    }
    profile.rules.push(EvidenceRule {
        boundary: EvidenceBoundary::Trust,
        emission: EvidenceEmission::CanonicalBoundaryReceipt,
    });
    profile.non_claims.push(crate::fabric::FabricNonClaim::DatabaseCorrectness);

    assert_eq!(
        validate_fabric_evidence_profile(&profile),
        Err(vec![
            FabricEvidenceIssue::SchemaMismatch {
                actual: "molten.fabric.evidence-profile.v0".to_string(),
                expected: FABRIC_EVIDENCE_PROFILE_SCHEMA.to_string(),
            },
            FabricEvidenceIssue::MalformedProfileId(String::new()),
            FabricEvidenceIssue::DuplicateBoundary(EvidenceBoundary::Trust),
            FabricEvidenceIssue::SemanticBoundaryNotCanonical(EvidenceBoundary::Commit),
            FabricEvidenceIssue::ProductionPerOperationInternalReceipt(EvidenceBoundary::InternalPacket),
            FabricEvidenceIssue::DuplicateNonClaim,
        ])
    );
}
