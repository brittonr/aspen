use crate::accumulate::VecSink;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

mod model;
pub use model::*;

pub fn default_production_evidence_profile(aggregate_limit_ref: impl Into<String>) -> FabricEvidenceProfile {
    let mut rules = REQUIRED_SEMANTIC_EVIDENCE_BOUNDARIES
        .iter()
        .map(|boundary| EvidenceRule {
            boundary: *boundary,
            emission: EvidenceEmission::CanonicalBoundaryReceipt,
        })
        .collect::<Vec<_>>();
    rules.extend(INTERNAL_EVIDENCE_BOUNDARIES.iter().map(|boundary| EvidenceRule {
        boundary: *boundary,
        emission: EvidenceEmission::BoundedAggregate,
    }));
    debug_assert_eq!(
        rules.len(),
        REQUIRED_SEMANTIC_EVIDENCE_BOUNDARIES.len().saturating_add(INTERNAL_EVIDENCE_BOUNDARIES.len())
    );
    debug_assert!(!rules.is_empty());
    FabricEvidenceProfile {
        schema: FABRIC_EVIDENCE_PROFILE_SCHEMA.to_string(),
        profile_id: "molten.fabric.production-evidence.v1".to_string(),
        class: FabricProfileClass::Production,
        rules,
        aggregate_limit_ref: Some(aggregate_limit_ref.into()),
        non_claims: super::REQUIRED_FABRIC_NON_CLAIMS.to_vec(),
    }
}

// r[impl molten.fabric_boundary.evidence_granularity]
// r[impl molten.fabric_boundary.non_claims]
pub fn validate_fabric_evidence_profile(
    profile: &FabricEvidenceProfile,
) -> Result<FabricEvidenceProfileSummary, Vec<FabricEvidenceIssue>> {
    let mut issues = Vec::new();
    validate_evidence_identity(profile, &mut issues);
    validate_evidence_rules(profile, &mut issues);
    validate_aggregate_limit(profile, &mut issues);
    validate_evidence_non_claims(profile, &mut issues);
    if !issues.is_empty() {
        return Err(issues);
    }

    let mut rules = profile.rules.clone();
    rules.sort();
    let mut non_claims = profile.non_claims.clone();
    non_claims.sort();
    debug_assert_eq!(rules.len(), profile.rules.len());
    debug_assert_eq!(non_claims.len(), profile.non_claims.len());
    Ok(FabricEvidenceProfileSummary {
        profile_id: profile.profile_id.clone(),
        class: profile.class,
        rules,
        aggregate_limit_ref: profile.aggregate_limit_ref.clone(),
        non_claims,
    })
}

fn validate_evidence_identity(profile: &FabricEvidenceProfile, issues: &mut impl VecSink<FabricEvidenceIssue>) {
    if profile.schema != FABRIC_EVIDENCE_PROFILE_SCHEMA {
        issues.push_item(FabricEvidenceIssue::SchemaMismatch {
            actual: profile.schema.clone(),
            expected: FABRIC_EVIDENCE_PROFILE_SCHEMA.to_string(),
        });
    }
    if !super::valid_fabric_token(&profile.profile_id) {
        issues.push_item(FabricEvidenceIssue::MalformedProfileId(profile.profile_id.clone()));
    }
}

fn validate_evidence_rules(profile: &FabricEvidenceProfile, issues: &mut impl VecSink<FabricEvidenceIssue>) {
    if profile.rules.len() > super::MAX_FABRIC_COLLECTION_ITEMS {
        issues.push_item(FabricEvidenceIssue::TooManyRules {
            actual: profile.rules.len(),
            maximum: super::MAX_FABRIC_COLLECTION_ITEMS,
        });
    }
    let boundaries = profile.rules.iter().map(|rule| rule.boundary).collect::<Vec<_>>();
    if super::has_duplicates(&boundaries) {
        for boundary in ALL_EVIDENCE_BOUNDARIES {
            if boundaries.iter().filter(|candidate| **candidate == boundary).count() > 1 {
                issues.push_item(FabricEvidenceIssue::DuplicateBoundary(boundary));
            }
        }
    }
    for boundary in ALL_EVIDENCE_BOUNDARIES {
        if !boundaries.contains(&boundary) {
            issues.push_item(FabricEvidenceIssue::MissingBoundary(boundary));
        }
    }
    for required in REQUIRED_SEMANTIC_EVIDENCE_BOUNDARIES {
        let emission = profile.rules.iter().find(|rule| rule.boundary == required).map(|rule| rule.emission);
        if emission.is_some() && emission != Some(EvidenceEmission::CanonicalBoundaryReceipt) {
            issues.push_item(FabricEvidenceIssue::SemanticBoundaryNotCanonical(required));
        }
    }
    if profile.class == FabricProfileClass::Production {
        for rule in &profile.rules {
            if rule.boundary.is_internal() && rule.emission == EvidenceEmission::CanonicalBoundaryReceipt {
                issues.push_item(FabricEvidenceIssue::ProductionPerOperationInternalReceipt(rule.boundary));
            }
        }
    }
    debug_assert_eq!(boundaries.len(), profile.rules.len());
    debug_assert!(!ALL_EVIDENCE_BOUNDARIES.is_empty());
}

fn validate_aggregate_limit(profile: &FabricEvidenceProfile, issues: &mut impl VecSink<FabricEvidenceIssue>) {
    let has_aggregate_rule = profile.rules.iter().any(|rule| rule.emission == EvidenceEmission::BoundedAggregate);
    if !has_aggregate_rule {
        return;
    }
    let Some(reference) = profile.aggregate_limit_ref.as_deref() else {
        issues.push_item(FabricEvidenceIssue::MissingAggregateLimitRef);
        return;
    };
    if !super::valid_blake3_ref(reference) {
        issues.push_item(FabricEvidenceIssue::MalformedAggregateLimitRef(reference.to_string()));
    }
}

fn validate_evidence_non_claims(profile: &FabricEvidenceProfile, issues: &mut impl VecSink<FabricEvidenceIssue>) {
    if profile.non_claims.len() > super::MAX_FABRIC_COLLECTION_ITEMS {
        issues.push_item(FabricEvidenceIssue::TooManyNonClaims {
            actual: profile.non_claims.len(),
            maximum: super::MAX_FABRIC_COLLECTION_ITEMS,
        });
    }
    if super::has_duplicates(&profile.non_claims) {
        issues.push_item(FabricEvidenceIssue::DuplicateNonClaim);
    }
    super::validate_required_non_claims(&profile.non_claims, |missing| {
        issues.push_item(FabricEvidenceIssue::MissingNonClaim(missing));
    });
}

#[cfg(test)]
mod tests;
