//! Validation of a parsed handler binding and effect handle against one effect use. A handle is
//! never authority by itself: the binding, operation, scope, context, resources, lifetime,
//! revocation, and transfer policy must all match the request.

use super::EffectHandle;
use super::EffectHandleRequest;
use super::EffectHandleValidation;
use super::EffectScope;
use super::HandlerBinding;
use super::TRANSFER_LOCAL_ONLY;
use super::TRANSFER_REMOTE_PROXY;
use crate::error::AuthorityError;
use crate::error::Result;

/// The evidence a remote-proxy handle needs: peer, node, and revocation refs.
const REMOTE_PROXY_EVIDENCE_REFS: usize = 3;
const VALIDATION_CHECKS: [&str; 5] = [
    "handler-binding-available",
    "effect-handle-binding",
    "handle-not-authority",
    "operation-authorization-binding",
    "scope-lifetime-binding",
];

pub fn validate_parsed_handle_for_request<V>(
    handler: &HandlerBinding<V>,
    handle: &EffectHandle<V>,
    request: &EffectHandleRequest<'_>,
) -> Result<EffectHandleValidation> {
    require_binding_match(handler, handle, request)?;
    require_context_match(handler, handle, request)?;
    require_lifetime_match(handle, request)?;
    Ok(EffectHandleValidation {
        handler_binding_ref: handler.binding_ref.clone(),
        handle_ref: handle.handle_ref.clone(),
        checks: VALIDATION_CHECKS.iter().map(|check| String::from(*check)).collect(),
    })
}

fn require_binding_match<V>(
    handler: &HandlerBinding<V>,
    handle: &EffectHandle<V>,
    request: &EffectHandleRequest<'_>,
) -> Result<()> {
    if handle.handler_binding_ref != handler.binding_ref {
        return Err(AuthorityError::Denied("effect handle does not bind the supplied handler binding"));
    }
    if handle.kind != request.kind {
        return Err(AuthorityError::HandleKindMismatch {
            actual: handle.kind.clone(),
            expected: String::from(request.kind),
        });
    }
    require_operation(&handler.operations, request.operation, "handler binding")?;
    require_operation(&handle.operations, request.operation, "effect handle")?;
    require_scope_match(&handler.scope, request, "handler binding")?;
    require_scope_match(&handle.scope, request, "effect handle")
}

fn require_operation(operations: &[String], operation: &str, holder: &'static str) -> Result<()> {
    if operations.iter().any(|candidate| candidate == operation) {
        return Ok(());
    }
    Err(AuthorityError::OperationNotAdmitted {
        holder,
        operation: String::from(operation),
    })
}

fn require_scope_match(scope: &EffectScope, request: &EffectHandleRequest<'_>, holder: &'static str) -> Result<()> {
    let axes = [
        ("run", scope.run_ref == request.run_ref),
        ("session", scope.session_ref == request.session_ref),
        ("actor", scope.actor_ref.as_deref() == request.actor_ref),
        ("turn", scope.turn_ref.as_deref() == request.turn_ref),
    ];
    match axes.into_iter().find(|(_, is_match)| !is_match) {
        Some((axis, _)) => Err(AuthorityError::ScopeMismatch { holder, axis }),
        None => Ok(()),
    }
}

fn require_context_match<V>(
    handler: &HandlerBinding<V>,
    handle: &EffectHandle<V>,
    request: &EffectHandleRequest<'_>,
) -> Result<()> {
    let is_capability_context_match = handler.capability_context_ref == request.capability_context_ref
        && handle.capability_context_ref == request.capability_context_ref;
    let is_context_match =
        handler.context_ref.as_deref() == request.context_ref && handle.context_ref.as_deref() == request.context_ref;
    let is_resource_match =
        handler.resource_refs == request.resource_refs && handle.resource_refs == request.resource_refs;
    let checks = [
        (handler.policy_ref == request.policy_ref, "handler binding policy ref does not match request"),
        (is_capability_context_match, "effect handle capability context ref does not match request"),
        (is_context_match, "effect handle authority context ref does not match request"),
        (is_resource_match, "effect handle resource refs do not match request"),
    ];
    first_denial(checks)
}

fn require_lifetime_match<V>(handle: &EffectHandle<V>, request: &EffectHandleRequest<'_>) -> Result<()> {
    let is_premature = handle.not_before.is_some_and(|not_before| request.logical_time < not_before);
    let is_expired = handle.expires_at.is_some_and(|expires_at| request.logical_time >= expires_at);
    let is_revoked = request.revoked_refs.iter().any(|revoked| handle.revocation_refs.contains(revoked));
    let is_local_only_remote = request.remote_use && handle.transfer == TRANSFER_LOCAL_ONLY;
    first_denial([
        (!is_premature, "effect handle used before not-before bound"),
        (!is_expired, "effect handle expired before request"),
        (!is_revoked, "effect handle revoked before request"),
        (!is_local_only_remote, "local-only effect handle cannot be used remotely"),
    ])?;
    if request.remote_use && handle.transfer == TRANSFER_REMOTE_PROXY {
        return require_remote_proxy_bounds(handle);
    }
    Ok(())
}

/// A remote-proxy handle used remotely names its peer/node/revocation evidence, resource limits,
/// and a bounded expiry.
fn require_remote_proxy_bounds<V>(handle: &EffectHandle<V>) -> Result<()> {
    first_denial([
        (
            handle.evidence_refs.len() >= REMOTE_PROXY_EVIDENCE_REFS,
            "remote-proxy effect handle missing peer/node/revocation evidence refs",
        ),
        (!handle.resource_refs.is_empty(), "remote-proxy effect handle missing resource limits"),
        (handle.expires_at.is_some(), "remote-proxy effect handle missing bounded expiry"),
    ])
}

/// The denial of the first check that does not hold.
fn first_denial<const N: usize>(checks: [(bool, &'static str); N]) -> Result<()> {
    match checks.into_iter().find(|(is_holding, _)| !is_holding) {
        Some((_, denial)) => Err(AuthorityError::Denied(denial)),
        None => Ok(()),
    }
}
