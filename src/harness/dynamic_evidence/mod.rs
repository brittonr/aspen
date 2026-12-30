//! Versioned dynamic evidence bundles (`live-raft-dynamic-v1`), dedicated per-family native
//! capability-qualification producers, and read-only network pre-flight / failover judges for
//! Cairn C7 (`qualify-golden-multihost-fabric-proof`).
//!
//! Strictly disjoint from static H1 (`live-raft-static-v1` / `PRODUCTION_EVIDENCE_CLASSES` /
//! `molten.production-evidence-bundle.v1`): static bundles offered here are denied fail-closed,
//! and dynamic bundles offered to the static verifier are denied fail-closed.

#[path = "bundle.rs"]
mod pack;
pub mod bundle {
    pub use super::pack::*;
}
pub mod classes;
pub mod content;
pub mod content_model;
#[path = "declaration.rs"]
mod envdecl;
pub mod declaration {
    pub use super::envdecl::*;
}
#[path = "family_model.rs"]
mod taxonomy;
pub mod family_model {
    pub use super::taxonomy::*;
}
pub mod issue;
#[path = "placement.rs"]
mod layout;
pub mod placement {
    pub use super::layout::*;
}
#[path = "preflight.rs"]
mod netcheck;
pub mod preflight {
    pub use super::netcheck::*;
}
pub mod producers;

#[cfg(test)]
mod tests;

pub use bundle::DynamicAssembled;
pub use bundle::DynamicBundleDocument;
pub use bundle::DynamicDigested;
pub use bundle::DynamicInput;
pub use bundle::DynamicReader;
pub use bundle::DynamicRun;
pub use bundle::assemble_dynamic_bundle;
pub use bundle::verify_dynamic_evidence_bundle;
pub use classes::ADMISSIBLE_DYNAMIC_RUN_KINDS;
pub use classes::CROSS_HOST_FAMILIES;
pub use classes::DYNAMIC_BUNDLE_INPUT_SCHEMA;
pub use classes::DYNAMIC_BUNDLE_SCHEMA;
pub use classes::DYNAMIC_CLASS_RUN_KINDS;
pub use classes::DYNAMIC_DECLARATION_SCHEMA;
pub use classes::DYNAMIC_EVIDENCE_CLASSES;
pub use classes::DYNAMIC_PROFILE_VERSION;
pub use classes::DynamicRunKind;
pub use classes::NIXOS_VM_FAMILIES;
pub use classes::admissible_dynamic_run_kinds;
pub use declaration::DynamicEnvironmentDeclaration;
pub use declaration::DynamicMember;
pub use declaration::ExecutionRail;
pub use declaration::parse_dynamic_declaration;
pub use family_model::CapabilityFamilyId;
pub use family_model::FamilyEvidenceArtifact;
pub use family_model::FamilyEvidenceHeader;
pub use family_model::FamilyEvidenceKind;
pub use family_model::FamilyEvidencePayload;
pub use family_model::FamilyRowStatus;
pub use family_model::VerifiedFamilyRow;
pub use issue::DynamicIssue;
pub use preflight::ActorFailoverRun;
pub use preflight::DirectPathStatus;
pub use preflight::LatticePromotionGateInput;
pub use preflight::LatticePromotionVerdict;
pub use preflight::NatClass;
pub use preflight::NetworkPreflightInput;
pub use preflight::NetworkPreflightReport;
pub use preflight::evaluate_lattice_promotion_gate;
pub use preflight::evaluate_network_preflight;
pub use preflight::judge_actor_failover;
pub use producers::evaluate_capability_rows;
pub use producers::verify_family_evidence;
pub use producers::verify_family_evidence_json;
