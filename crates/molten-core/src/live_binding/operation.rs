use core::fmt::Write as _;

#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

fn semantic_error(error: impl core::fmt::Display) -> super::LiveBindingError {
    super::LiveBindingError::SemanticOperation(error.to_string())
}

// r[impl molten.effects.semantic_operation_identity]
// r[impl molten.effects.semantic_handler_matching]
pub fn validate_semantic_surfaces(
    declared_operation: &kamacite_core::WireIdentity,
    surfaces: &super::SemanticSurfaceBindings,
) -> Result<(), super::LiveBindingError> {
    let declared =
        kamacite_core::EffectOperationIdentity::from_wire(declared_operation.clone()).map_err(semantic_error)?;
    for identity in surfaces.identities() {
        let surface = kamacite_core::EffectOperationIdentity::from_wire(identity.clone()).map_err(semantic_error)?;
        kamacite_core::require_exact_semantic_operation(&declared, &surface).map_err(semantic_error)?;
    }
    Ok(())
}

pub fn validate_exact_handler(
    requested_operation: &kamacite_core::WireIdentity,
    handled_operation: &kamacite_core::WireIdentity,
    surfaces: &super::SemanticSurfaceBindings,
) -> Result<(), super::LiveBindingError> {
    let requested =
        kamacite_core::EffectOperationIdentity::from_wire(requested_operation.clone()).map_err(semantic_error)?;
    let handled =
        kamacite_core::EffectOperationIdentity::from_wire(handled_operation.clone()).map_err(semantic_error)?;
    kamacite_core::require_exact_semantic_operation(&requested, &handled).map_err(semantic_error)?;
    validate_semantic_surfaces(requested_operation, surfaces)
}

fn validate_compatibility_context(
    input: &super::SemanticCompatibilityAdmissionInput,
) -> Result<(), super::LiveBindingError> {
    let is_live_context = matches!(
        input.context,
        kamacite_core::CompatibilityContext::LiveHostExecution | kamacite_core::CompatibilityContext::RemoteRequest
    );
    if input.live_execution != is_live_context {
        return Err(super::LiveBindingError::SemanticContextDenied);
    }
    let required = [
        input.molten_policy_admitted,
        input.capability_admitted,
        input.provenance_admitted,
    ];
    if required.iter().any(|admitted| !admitted) {
        return Err(super::LiveBindingError::SemanticContextDenied);
    }
    Ok(())
}

// r[impl molten.effects.semantic_compatibility]
// r[impl molten.effects.semantic_identity_non_authority]
pub fn admit_directional_compatibility(
    input: &super::SemanticCompatibilityAdmissionInput,
) -> Result<super::SemanticCompatibilityAdmission, super::LiveBindingError> {
    validate_compatibility_context(input)?;
    kamacite_core::admit_semantic_operation_compatibility(
        &input.compatibility,
        &input.source_operation,
        &input.target_operation,
        input.context.clone(),
    )
    .map_err(semantic_error)?;
    Ok(super::SemanticCompatibilityAdmission {
        source_operation: input.source_operation.clone(),
        target_operation: input.target_operation.clone(),
        context: input.context.clone(),
        compatibility_admitted: true,
        runtime_authorized_by_identity: false,
        non_claims: super::SEMANTIC_NON_CLAIMS.iter().map(|claim| (*claim).to_string()).collect(),
    })
}

// r[impl molten.effects.semantic_replay_cache_binding]
pub fn derive_semantic_subject_identity(
    input: &super::SemanticDerivedIdentityInput,
) -> Result<kamacite_core::WireIdentity, super::LiveBindingError> {
    input
        .operation
        .validate_domain(kamacite_core::IdentityDomain::EffectOperation)
        .map_err(semantic_error)?;
    for (field, value) in [
        ("subject-ref", input.subject_ref.as_str()),
        ("handler-profile-ref", input.handler_profile_ref.as_str()),
        ("dependency-closure-ref", input.dependency_closure_ref.as_str()),
    ] {
        if value.is_empty() {
            return Err(super::LiveBindingError::SemanticOperation(format!("{field} must not be empty")));
        }
    }
    let operation_domain = input.operation.domain.to_string();
    let fields = [
        ("kind", input.kind.label()),
        ("operation-domain", operation_domain.as_str()),
        ("operation-algorithm", input.operation.algorithm.as_str()),
        ("operation-hex", input.operation.hex.as_str()),
        ("subject-ref", input.subject_ref.as_str()),
        ("handler-profile-ref", input.handler_profile_ref.as_str()),
        ("dependency-closure-ref", input.dependency_closure_ref.as_str()),
    ];
    let mut material = String::new();
    for (label, value) in fields {
        write!(material, "{}:{}:{};{};", label.len(), label, value.len(), value).map_err(semantic_error)?;
    }
    let identity = kamacite_core::compute_identity(kamacite_core::IdentityDomain::CanonicalValue, material.as_bytes());
    debug_assert!(!material.is_empty());
    debug_assert_eq!(identity.domain, kamacite_core::IdentityDomain::CanonicalValue);
    Ok(identity)
}

pub fn diagnose_semantic_mismatch(
    requested_operation: &kamacite_core::WireIdentity,
    handled_operation: &kamacite_core::WireIdentity,
) -> Vec<super::DeployDiagnostic> {
    if requested_operation == handled_operation {
        Vec::new()
    } else {
        vec![super::DeployDiagnostic::SemanticHandlerMismatch]
    }
}
