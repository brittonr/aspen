//! Ordered admission phases and the DTOs a resource admission chain reads and produces.

/// The type of resource operation being admitted.
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
#[octet::sealed_enum]
pub enum ResourceOperation {
    Create,
    Update,
    Status,
    Delete,
    ReconcileApply,
}

impl ResourceOperation {
    pub fn as_str(self) -> &'static str {
        match self {
            ResourceOperation::Create => "create",
            ResourceOperation::Update => "update",
            ResourceOperation::Status => "status",
            ResourceOperation::Delete => "delete",
            ResourceOperation::ReconcileApply => "reconcile-apply",
        }
    }
}

/// Ordered admission phases. Each phase result binds evidence and diagnostics.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
#[octet::sealed_enum]
pub enum AdmissionPhase {
    EnvelopeDecode,
    SchemaValidation,
    AuthorityPreflight,
    Defaulting,
    ReviewedMutation,
    FinalValidation,
    PolicyEvidenceGates,
    CommitPlan,
}

impl AdmissionPhase {
    pub fn all() -> &'static [AdmissionPhase] {
        &[
            AdmissionPhase::EnvelopeDecode,
            AdmissionPhase::SchemaValidation,
            AdmissionPhase::AuthorityPreflight,
            AdmissionPhase::Defaulting,
            AdmissionPhase::ReviewedMutation,
            AdmissionPhase::FinalValidation,
            AdmissionPhase::PolicyEvidenceGates,
            AdmissionPhase::CommitPlan,
        ]
    }

    pub fn as_str(self) -> &'static str {
        match self {
            AdmissionPhase::EnvelopeDecode => "envelope-decode",
            AdmissionPhase::SchemaValidation => "schema-validation",
            AdmissionPhase::AuthorityPreflight => "authority-preflight",
            AdmissionPhase::Defaulting => "defaulting",
            AdmissionPhase::ReviewedMutation => "reviewed-mutation",
            AdmissionPhase::FinalValidation => "final-validation",
            AdmissionPhase::PolicyEvidenceGates => "policy-evidence-gates",
            AdmissionPhase::CommitPlan => "commit-plan",
        }
    }

    pub fn index(self) -> u32 {
        match self {
            AdmissionPhase::EnvelopeDecode => 0,
            AdmissionPhase::SchemaValidation => 1,
            AdmissionPhase::AuthorityPreflight => 2,
            AdmissionPhase::Defaulting => 3,
            AdmissionPhase::ReviewedMutation => 4,
            AdmissionPhase::FinalValidation => 5,
            AdmissionPhase::PolicyEvidenceGates => 6,
            AdmissionPhase::CommitPlan => 7,
        }
    }
}

/// Result of a single admission phase evaluation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PhaseResult {
    pub phase: AdmissionPhase,
    pub decision: PhaseDecision,
    pub evidence_refs: Vec<String>,
    pub diagnostics: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum PhaseDecision {
    Pass,
    Deny,
    Skip,
}

impl PhaseDecision {
    pub fn as_str(&self) -> &'static str {
        match self {
            PhaseDecision::Pass => "pass",
            PhaseDecision::Deny => "deny",
            PhaseDecision::Skip => "skip",
        }
    }

    pub fn is_pass(&self) -> bool {
        matches!(self, PhaseDecision::Pass | PhaseDecision::Skip)
    }
}

/// Ordered admission chain input for resource operations.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AdmissionChainInput {
    pub operation: ResourceOperation,
    pub resource_ref: String,
    pub candidate_ref: String,
    pub envelope_decode_passed: Option<PhaseEvidence>,
    pub schema_validation_passed: Option<PhaseEvidence>,
    pub authority_preflight_passed: Option<PhaseEvidence>,
    pub defaulting_evidence: Option<MutationEvidence>,
    pub mutation_evidence: Option<MutationEvidence>,
    pub final_validation_passed: Option<PhaseEvidence>,
    pub policy_evidence_gates: Vec<String>,
}

/// Summary evidence for a phase that passed at the imperative shell level.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PhaseEvidence {
    pub evidence_refs: Vec<String>,
}

/// Mutation evidence binding rule ref and pre/post candidate refs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MutationEvidence {
    pub rule_ref: String,
    pub pre_mutation_ref: String,
    pub post_mutation_ref: String,
}

/// The ordered admission chain result.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AdmissionChainResult {
    pub operation: ResourceOperation,
    pub pass: bool,
    pub phase_results: Vec<PhaseResult>,
    pub commit_plan_ref: Option<String>,
    pub diagnostics: Vec<String>,
}
