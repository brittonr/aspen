//! Validation of a handler binding and effect handle against one effect use.

use super::support::test_ref;
use super::support::test_refs;
use crate::effects::EffectHandle;
use crate::effects::EffectHandleRequest;
use crate::effects::EffectScope;
use crate::effects::HandlerBinding;
use crate::effects::TRANSFER_LOCAL_ONLY;
use crate::effects::TRANSFER_REMOTE_PROXY;
use crate::effects::validate_parsed_handle_for_request;

fn scope() -> EffectScope {
    EffectScope {
        run_ref: test_ref("run"),
        session_ref: test_ref("session"),
        actor_ref: Some(test_ref("actor")),
        turn_ref: None,
    }
}

fn binding() -> HandlerBinding<()> {
    HandlerBinding {
        binding_ref: test_ref("binding"),
        profile: "local".to_string(),
        scope: scope(),
        adapter_kind: "storage".to_string(),
        adapter_ref: test_ref("adapter"),
        executor_preflight_ref: None,
        policy_ref: test_ref("policy"),
        capability_context_ref: test_ref("capability-context"),
        context_ref: None,
        resource_refs: test_refs("resource"),
        operations: vec!["read".to_string(), "write".to_string()],
        evidence_refs: Vec::new(),
        checks: Vec::new(),
        value: (),
    }
}

fn handle(transfer: &str) -> EffectHandle<()> {
    EffectHandle {
        handle_ref: test_ref("handle"),
        kind: "storage".to_string(),
        scope: scope(),
        handler_binding_ref: test_ref("binding"),
        operations: vec!["read".to_string()],
        capability_context_ref: test_ref("capability-context"),
        context_ref: None,
        resource_refs: test_refs("resource"),
        not_before: Some(2),
        expires_at: Some(10),
        revocation_refs: test_refs("revocation"),
        transfer: transfer.to_string(),
        parent_handle_ref: None,
        evidence_refs: Vec::new(),
        checks: Vec::new(),
        value: (),
    }
}

struct RequestRefs {
    run: String,
    session: String,
    actor: String,
    policy: String,
    capability_context: String,
    resources: Vec<String>,
    revoked: Vec<String>,
}

fn refs() -> RequestRefs {
    RequestRefs {
        run: test_ref("run"),
        session: test_ref("session"),
        actor: test_ref("actor"),
        policy: test_ref("policy"),
        capability_context: test_ref("capability-context"),
        resources: test_refs("resource"),
        revoked: Vec::new(),
    }
}

fn request<'a>(refs: &'a RequestRefs, operation: &'a str, logical_time: u64) -> EffectHandleRequest<'a> {
    EffectHandleRequest {
        kind: "storage",
        operation,
        run_ref: &refs.run,
        session_ref: &refs.session,
        actor_ref: Some(&refs.actor),
        turn_ref: None,
        policy_ref: &refs.policy,
        capability_context_ref: &refs.capability_context,
        context_ref: None,
        resource_refs: &refs.resources,
        logical_time,
        remote_use: false,
        revoked_refs: &refs.revoked,
    }
}

fn denial(handle: &EffectHandle<()>, request: &EffectHandleRequest<'_>) -> String {
    validate_parsed_handle_for_request(&binding(), handle, request).expect_err("denied").to_string()
}

// r[verify molten.authority.no_std_capability_authority_kernel]
#[test]
fn matching_handle_validates_and_names_its_checks() {
    let refs = refs();
    let validation =
        validate_parsed_handle_for_request(&binding(), &handle(TRANSFER_LOCAL_ONLY), &request(&refs, "read", 5))
            .expect("validated");
    assert_eq!(validation.handle_ref, test_ref("handle"));
    assert_eq!(validation.checks.len(), 5);
}

// r[verify molten.authority.no_std_capability_authority_kernel]
#[test]
fn handle_denials_cover_operation_scope_lifetime_and_revocation() {
    let refs = refs();
    let local = handle(TRANSFER_LOCAL_ONLY);
    assert_eq!(denial(&local, &request(&refs, "write", 5)), "effect handle does not admit effect operation write");
    assert_eq!(denial(&local, &request(&refs, "read", 1)), "effect handle used before not-before bound");
    assert_eq!(denial(&local, &request(&refs, "read", 10)), "effect handle expired before request");
    let other_actor = RequestRefs {
        actor: test_ref("other-actor"),
        ..self::refs()
    };
    assert_eq!(
        denial(&local, &request(&other_actor, "read", 5)),
        "handler binding actor scope does not match request"
    );
    let revoked = RequestRefs {
        revoked: test_refs("revocation"),
        ..self::refs()
    };
    assert_eq!(denial(&local, &request(&revoked, "read", 5)), "effect handle revoked before request");
    let mut remote = request(&refs, "read", 5);
    remote.remote_use = true;
    assert_eq!(denial(&local, &remote), "local-only effect handle cannot be used remotely");
    assert_eq!(
        denial(&handle(TRANSFER_REMOTE_PROXY), &remote),
        "remote-proxy effect handle missing peer/node/revocation evidence refs"
    );
    let mut wrong_kind = request(&refs, "read", 5);
    wrong_kind.kind = "blob";
    assert_eq!(denial(&local, &wrong_kind), "effect handle kind mismatch: got storage, expected blob");
}
