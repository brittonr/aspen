//! Exact-candidate admission. Authentication and byte measurement belong to the shell.

#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;
pub mod attestation;
mod lineage;
// Facade for the internal `lineage` module.
pub mod closure {
    pub use super::lineage::*;
}

pub const SCHEMA: &str = "molten-node-source-binding-v2";
/// The one admitted producer: a hermetic derivation whose runtime output ships to nodes and whose
/// build attestation stays with the approval host. Every other producer, including the retired
/// `molten-nix-source-binding-v1` and `molten-nix-guest-runtime-binding-v1`, is unsupported.
// r[impl molten.startup_binding.guest_profile]
pub const PRODUCER_PROFILE: &str = "molten-nix-source-binding-v2";
pub const REQUIRED_ROLES: [&str; 4] = [
    "primary-cohort",
    "library-cohort",
    "gate-receipt",
    "remediation-receipt",
];

#[derive(Clone, Debug, Eq, PartialEq, serde::Deserialize, serde::Serialize)]
#[serde(deny_unknown_fields)]
pub struct Artifact {
    pub role: alloc::string::String,
    pub content_ref: alloc::string::String,
}

#[derive(Clone, Debug, Eq, PartialEq, serde::Deserialize, serde::Serialize)]
#[serde(deny_unknown_fields)]
pub struct Binding {
    pub schema: alloc::string::String,
    pub producer_profile: alloc::string::String,
    pub executable_ref: alloc::string::String,
    pub source_ref: alloc::string::String,
    pub dependencies_ref: alloc::string::String,
    pub toolchain_ref: alloc::string::String,
    pub policy_ref: alloc::string::String,
    pub profile_ref: alloc::string::String,
    /// BLAKE3 content ref of the attestation's `build-closure` bytes; never its store path.
    pub provenance_ref: alloc::string::String,
    pub artifacts: alloc::vec::Vec<Artifact>,
}

/// Selected independently of the untrusted evidence carrier.
#[derive(Clone, Debug, Eq, PartialEq, serde::Deserialize, serde::Serialize)]
#[serde(deny_unknown_fields)]
pub struct Selection {
    pub binding_ref: alloc::string::String,
    pub policy_ref: alloc::string::String,
    pub profile_ref: alloc::string::String,
}

/// Facts supplied only after the shell verifies signatures and measures bytes.
pub struct Observation<'a> {
    pub binding_ref: &'a str,
    pub executing_ref: &'a str,
    pub authenticated_output: bool,
    pub artifacts: &'a [Artifact],
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Issue {
    UnsupportedSchema,
    UnsupportedProducer,
    InvalidIdentity,
    UnauthenticatedOutput,
    StaleSelection,
    WrongCandidate,
    PolicyMismatch,
    ProfileMismatch,
    IncompleteCohort,
    ArtifactMismatch,
}

/// This decision grants only this source-gate claim, never runtime authority.
// r[impl molten.audit_f02.candidate_binding]
// r[impl molten.audit_f02.real_evidence]
// r[impl molten.startup_binding.refresh]
// r[impl molten.startup_binding.runtime_profile]
pub fn admit(binding: &Binding, selected: &Selection, observed: &Observation<'_>) -> Result<(), Issue> {
    if binding.schema != SCHEMA {
        return Err(Issue::UnsupportedSchema);
    }
    if binding.producer_profile != PRODUCER_PROFILE {
        return Err(Issue::UnsupportedProducer);
    }
    validate_identities(binding, selected, observed)?;
    if !observed.authenticated_output {
        return Err(Issue::UnauthenticatedOutput);
    }
    if selected.binding_ref != observed.binding_ref {
        return Err(Issue::StaleSelection);
    }
    if binding.executable_ref != observed.executing_ref {
        return Err(Issue::WrongCandidate);
    }
    if binding.policy_ref != selected.policy_ref {
        return Err(Issue::PolicyMismatch);
    }
    if binding.profile_ref != selected.profile_ref {
        return Err(Issue::ProfileMismatch);
    }
    validate_cohort(&binding.artifacts, observed.artifacts)?;
    debug_assert_eq!(binding.executable_ref, observed.executing_ref);
    debug_assert_eq!(selected.binding_ref, observed.binding_ref);
    Ok(())
}

fn validate_identities(binding: &Binding, selected: &Selection, observed: &Observation<'_>) -> Result<(), Issue> {
    let identities = [
        binding.executable_ref.as_str(),
        binding.source_ref.as_str(),
        binding.dependencies_ref.as_str(),
        binding.toolchain_ref.as_str(),
        binding.policy_ref.as_str(),
        binding.profile_ref.as_str(),
        binding.provenance_ref.as_str(),
        selected.binding_ref.as_str(),
        selected.policy_ref.as_str(),
        selected.profile_ref.as_str(),
        observed.binding_ref,
        observed.executing_ref,
    ];
    if !identities.into_iter().all(is_content_ref) {
        return Err(Issue::InvalidIdentity);
    }
    debug_assert!(is_content_ref(&binding.executable_ref));
    debug_assert!(is_content_ref(observed.executing_ref));
    Ok(())
}

fn validate_cohort(expected: &[Artifact], actual: &[Artifact]) -> Result<(), Issue> {
    if expected.len() != REQUIRED_ROLES.len() || actual.len() != REQUIRED_ROLES.len() {
        return Err(Issue::IncompleteCohort);
    }
    for role in REQUIRED_ROLES {
        let mut declared = expected.iter().filter(|artifact| artifact.role == role);
        let mut measured = actual.iter().filter(|artifact| artifact.role == role);
        let (Some(declared_artifact), Some(measured_artifact)) = (declared.next(), measured.next()) else {
            return Err(Issue::IncompleteCohort);
        };
        if declared.next().is_some() || measured.next().is_some() {
            return Err(Issue::IncompleteCohort);
        }
        if !is_content_ref(&declared_artifact.content_ref) || !is_content_ref(&measured_artifact.content_ref) {
            return Err(Issue::InvalidIdentity);
        }
        if declared_artifact.content_ref != measured_artifact.content_ref {
            return Err(Issue::ArtifactMismatch);
        }
    }
    debug_assert_eq!(expected.len(), REQUIRED_ROLES.len());
    debug_assert_eq!(actual.len(), REQUIRED_ROLES.len());
    Ok(())
}

fn is_content_ref(reference: &str) -> bool {
    let Some(digest) = reference.strip_prefix("blake3:") else {
        return false;
    };
    digest.len() == 64 && digest.bytes().all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
}

#[cfg(test)]
mod tests;
