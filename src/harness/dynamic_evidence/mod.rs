//! Versioned dynamic evidence bundles (`live-raft-dynamic-v1`), dedicated per-family native
//! capability-qualification producers, and read-only network pre-flight / failover judges for
//! Cairn C7 (`qualify-golden-multihost-fabric-proof`).
//!
//! Strictly disjoint from static H1 (`live-raft-static-v1` / `PRODUCTION_EVIDENCE_CLASSES` /
//! `molten.production-evidence-bundle.v1`): static bundles offered here are denied fail-closed,
//! and dynamic bundles offered to the static verifier are denied fail-closed.

mod audit;
pub mod classes;
mod envdecl;
pub mod issue;
mod pack;
pub mod producers;
mod spec;

pub mod bundle {
    pub use super::pack::*;
}
pub mod content {
    pub use super::audit::content::*;
}
pub mod content_model {
    pub use super::spec::wire::*;
}
pub mod declaration {
    pub use super::envdecl::*;
}
pub mod family_model {
    pub use super::spec::taxonomy::*;
}
pub mod placement {
    pub use super::audit::layout::*;
}
pub mod preflight {
    pub use super::audit::netcheck::*;
}

#[cfg(test)]
mod tests;

mod facade {
    mod bundle_exports {
        pub use super::super::bundle::DynamicAssembled;
        pub use super::super::bundle::DynamicBundleDocument;
        pub use super::super::bundle::DynamicDigested;
        pub use super::super::bundle::DynamicInput;
        pub use super::super::bundle::DynamicReader;
        pub use super::super::bundle::DynamicRun;
        pub use super::super::bundle::assemble_dynamic_bundle;
        pub use super::super::bundle::verify_dynamic_evidence_bundle;
    }

    mod classes_exports {
        pub use super::super::classes::ADMISSIBLE_DYNAMIC_RUN_KINDS;
        pub use super::super::classes::CROSS_HOST_FAMILIES;
        pub use super::super::classes::DYNAMIC_BUNDLE_INPUT_SCHEMA;
        pub use super::super::classes::DYNAMIC_BUNDLE_SCHEMA;
        pub use super::super::classes::DYNAMIC_CLASS_RUN_KINDS;
        pub use super::super::classes::DYNAMIC_DECLARATION_SCHEMA;
        pub use super::super::classes::DYNAMIC_EVIDENCE_CLASSES;
        pub use super::super::classes::DYNAMIC_PROFILE_VERSION;
        pub use super::super::classes::DynamicRunKind;
        pub use super::super::classes::NIXOS_VM_FAMILIES;
        pub use super::super::classes::admissible_dynamic_run_kinds;
    }

    mod model_exports {
        pub use super::super::declaration::DynamicEnvironmentDeclaration;
        pub use super::super::declaration::DynamicMember;
        pub use super::super::declaration::ExecutionRail;
        pub use super::super::declaration::parse_dynamic_declaration;
        pub use super::super::family_model::CapabilityFamilyId;
        pub use super::super::family_model::FamilyEvidenceArtifact;
        pub use super::super::family_model::FamilyEvidenceHeader;
        pub use super::super::family_model::FamilyEvidenceKind;
        pub use super::super::family_model::FamilyEvidencePayload;
        pub use super::super::family_model::FamilyRowStatus;
        pub use super::super::family_model::VerifiedFamilyRow;
        pub use super::super::issue::DynamicIssue;
    }

    mod preflight_exports {
        pub use super::super::preflight::ActorFailoverRun;
        pub use super::super::preflight::DirectPathStatus;
        pub use super::super::preflight::LatticePromotionGateInput;
        pub use super::super::preflight::LatticePromotionVerdict;
        pub use super::super::preflight::NatClass;
        pub use super::super::preflight::NetworkPreflightInput;
        pub use super::super::preflight::NetworkPreflightReport;
        pub use super::super::preflight::evaluate_lattice_promotion_gate;
        pub use super::super::preflight::evaluate_network_preflight;
        pub use super::super::preflight::judge_actor_failover;
    }

    mod producers_exports {
        pub use super::super::producers::evaluate_capability_rows;
        pub use super::super::producers::verify_family_evidence;
        pub use super::super::producers::verify_family_evidence_json;
    }

    pub use self::bundle_exports::*;
    pub use self::classes_exports::*;
    pub use self::model_exports::*;
    pub use self::preflight_exports::*;
    pub use self::producers_exports::*;
}

pub use self::facade::*;
