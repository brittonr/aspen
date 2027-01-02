//! Approval-host verification of a build attestation against its runtime binding.
//!
//! The attestation is never deployed. It binds the runtime binding's candidate, source, toolchain,
//! policy and profile to the full measured build closure that `provenance_ref` names. The shell
//! authenticates both outputs and NAR-measures every build path before this decision runs.

#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;
pub const SCHEMA: &str = "molten-source-build-attestation-v1";

#[derive(Clone, Debug, Eq, PartialEq, serde::Deserialize, serde::Serialize)]
#[serde(deny_unknown_fields)]
pub struct Manifest {
    pub schema: alloc::string::String,
    pub executable_ref: alloc::string::String,
    pub source_ref: alloc::string::String,
    pub toolchain_ref: alloc::string::String,
    pub policy_ref: alloc::string::String,
    pub profile_ref: alloc::string::String,
    pub build_closure_ref: alloc::string::String,
    /// BLAKE3 of the retained `candidate.drv` bytes.
    pub derivation_ref: alloc::string::String,
    /// Store path of the candidate derivation, the input of an independent rebuild.
    pub derivation: alloc::string::String,
    /// Store path of the candidate output whose runtime closure the binding lists.
    pub candidate: alloc::string::String,
}

/// Byte measurements the shell took from the attestation output.
pub struct Observation<'a> {
    pub build_closure_ref: &'a str,
    pub derivation_ref: &'a str,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Issue {
    UnsupportedSchema,
    UnsupportedProducer,
    InvalidIdentity,
    ProvenanceMismatch,
    CandidateMismatch,
    DerivationMismatch,
    RuntimeListingMismatch,
    InvalidPath,
}

/// Accepts only an attestation whose build closure is the one `provenance_ref` names and whose
/// candidate is the runtime binding's candidate.
// r[impl molten.startup_binding.attestation_verification]
pub fn verify(
    binding: &super::Binding,
    manifest: &Manifest,
    runtime: &super::closure::Closure,
    build: &super::closure::Closure,
    observed: &Observation<'_>,
) -> Result<(), Issue> {
    if manifest.schema != SCHEMA || binding.schema != super::SCHEMA {
        return Err(Issue::UnsupportedSchema);
    }
    if binding.producer_profile != super::PRODUCER_PROFILE {
        return Err(Issue::UnsupportedProducer);
    }
    validate_identities(binding, manifest, observed)?;
    if binding.provenance_ref != observed.build_closure_ref || manifest.build_closure_ref != observed.build_closure_ref
    {
        return Err(Issue::ProvenanceMismatch);
    }
    if manifest.derivation_ref != observed.derivation_ref {
        return Err(Issue::DerivationMismatch);
    }
    let candidate = [
        (&manifest.executable_ref, &binding.executable_ref),
        (&manifest.source_ref, &binding.source_ref),
        (&manifest.toolchain_ref, &binding.toolchain_ref),
        (&manifest.policy_ref, &binding.policy_ref),
        (&manifest.profile_ref, &binding.profile_ref),
    ];
    if candidate.iter().any(|(attested, bound)| attested != bound) {
        return Err(Issue::CandidateMismatch);
    }
    validate_runtime_listing(runtime, build)?;
    validate_paths(manifest, runtime, build)?;
    debug_assert_eq!(binding.provenance_ref, observed.build_closure_ref);
    debug_assert_eq!(manifest.executable_ref, binding.executable_ref);
    Ok(())
}

fn validate_identities(binding: &super::Binding, manifest: &Manifest, observed: &Observation<'_>) -> Result<(), Issue> {
    let identities = [
        binding.provenance_ref.as_str(),
        manifest.executable_ref.as_str(),
        manifest.source_ref.as_str(),
        manifest.toolchain_ref.as_str(),
        manifest.policy_ref.as_str(),
        manifest.profile_ref.as_str(),
        manifest.build_closure_ref.as_str(),
        manifest.derivation_ref.as_str(),
        observed.build_closure_ref,
        observed.derivation_ref,
    ];
    if !identities.into_iter().all(super::is_content_ref) {
        return Err(Issue::InvalidIdentity);
    }
    Ok(())
}

/// The shipped runtime listing must be the attested candidate-runtime graph with the same NAR
/// identities.
fn validate_runtime_listing(runtime: &super::closure::Closure, build: &super::closure::Closure) -> Result<(), Issue> {
    let role = super::closure::RUNTIME_ROLES[0];
    let shipped = runtime.graphs.iter().find(|graph| graph.role == role);
    let attested = build.graphs.iter().find(|graph| graph.role == role);
    let (Some(shipped), Some(attested)) = (shipped, attested) else {
        return Err(Issue::RuntimeListingMismatch);
    };
    if shipped.paths != attested.paths {
        return Err(Issue::RuntimeListingMismatch);
    }
    let attested_refs = build
        .paths
        .iter()
        .map(|measured| (measured.path.as_str(), measured.nar_ref.as_str()))
        .collect::<alloc::collections::BTreeMap<_, _>>();
    let is_attested = |measured: &super::closure::MeasuredPath| {
        attested_refs.get(measured.path.as_str()) == Some(&measured.nar_ref.as_str())
    };
    if !runtime.paths.iter().all(is_attested) {
        return Err(Issue::RuntimeListingMismatch);
    }
    debug_assert_eq!(shipped.paths, attested.paths);
    debug_assert!(runtime.paths.len() <= attested_refs.len());
    Ok(())
}

fn validate_paths(
    manifest: &Manifest,
    runtime: &super::closure::Closure,
    build: &super::closure::Closure,
) -> Result<(), Issue> {
    let is_listed =
        |closure: &super::closure::Closure, path: &str| closure.paths.iter().any(|measured| measured.path == path);
    if !manifest.derivation.ends_with(".drv") || !is_listed(build, &manifest.derivation) {
        return Err(Issue::InvalidPath);
    }
    if manifest.candidate.ends_with(".drv") || !is_listed(runtime, &manifest.candidate) {
        return Err(Issue::InvalidPath);
    }
    Ok(())
}

#[cfg(test)]
mod tests;
