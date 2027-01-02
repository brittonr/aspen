//! Effect record building and parsing over `PackedValue`, with the shell's denials.

use molten_preserves_core::build::*;
use molten_preserves_core::model::*;

use crate::actions::*;
use crate::tests::support::*;

fn declared_effect() -> DeclaredEffect {
    DeclaredEffect {
        effect_id: "storage.kv".to_string(),
        operation: "read".to_string(),
        input_schema_ref: test_ref("input-schema"),
        output_schema_ref: test_ref("output-schema"),
        resource_class: EFFECT_RESOURCE_CLASS_DEFAULT.to_string(),
        capability_refs: Vec::new(),
        evidence_refs: test_refs("effect-evidence"),
    }
}

fn manifest() -> PackedValue {
    effect_manifest_value(&EffectManifestInput {
        artifact_kind: "wasm".to_string(),
        artifact_ref: test_ref("artifact"),
        executor_kind: "wasm".to_string(),
        declared_effects: vec![declared_effect()],
        policy_refs: test_refs("policy"),
        evidence_refs: test_refs("evidence"),
    })
    .expect("manifest value")
}

fn scope() -> EffectScope {
    EffectScope {
        run_ref: test_ref("run"),
        session_ref: test_ref("session"),
        actor_ref: None,
        turn_ref: Some(test_ref("turn")),
    }
}

/// `value` with field `index` of its top-level record replaced by `field`.
fn with_field(value: &PackedValue, index: usize, field: PackedValue) -> PackedValue {
    let PackedValue::Record(record) = value else {
        panic!("expected a record")
    };
    let mut fields = record.fields.clone();
    fields[index] = field;
    PackedValue::record((*record.label).clone(), fields)
}

fn denial<T: core::fmt::Debug>(result: crate::denial::Result<T>) -> String {
    result.expect_err("expected a denial").to_string()
}

// r[verify molten.authority.no_std_capability_authority_kernel]
#[test]
fn manifests_round_trip_and_accept_the_legacy_declared_effect_shape() {
    let value = manifest();
    let parsed = parse_effect_manifest(&value).expect("manifest");
    assert_eq!(parsed.manifest_ref, canonical_hash(&value));
    assert_eq!(parsed.declared_effects, vec![declared_effect()]);
    let effect = declared_effect();
    let legacy = record("declared-effect", vec![
        record("effect-id", vec![string(&effect.effect_id)]),
        record("operation", vec![string(&effect.operation)]),
        record("schemas", vec![string(&effect.input_schema_ref), string(&effect.output_schema_ref)]),
        record("evidence", vec![refs_sequence(&effect.evidence_refs)]),
    ]);
    let legacy_manifest = with_field(&value, 3, record("effects", vec![sequence(vec![legacy])]));
    let parsed = parse_effect_manifest(&legacy_manifest).expect("legacy manifest");
    assert_eq!(parsed.declared_effects, vec![effect]);
    let malformed = with_field(&value, 3, record("effects", vec![sequence(vec![string("x")])]));
    assert_eq!(denial(parse_effect_manifest(&malformed)), "expected declared effect record");
}

// r[verify molten.authority.no_std_capability_authority_kernel]
#[test]
fn effect_parsers_deny_with_the_shell_messages() {
    let value = manifest();
    let wrong_schema = with_field(&value, 0, string("molten.other.v1"));
    assert_eq!(
        denial(parse_effect_manifest(&wrong_schema)),
        "unsupported effect manifest schema molten.other.v1; expected molten.effects.manifest.v1"
    );
    let failing = with_field(&value, 6, checks_value(&[("declared-effect-ids", "fail")]));
    assert_eq!(denial(parse_effect_manifest(&failing)), "effect check declared-effect-ids status is fail");
    let missing = with_field(&value, 6, checks_value(&[("declared-effect-ids", "pass")]));
    assert_eq!(
        denial(parse_effect_manifest(&missing)),
        "effect manifest missing artifact-effect-manifest-link check"
    );
    let bad_ref = with_field(&value, 4, record("policy", vec![sequence(vec![string("blake3:00")])]));
    assert!(
        denial(parse_effect_manifest(&bad_ref))
            .starts_with("expected canonical content ref for policy, got blake3:00: ")
    );
    assert_eq!(denial(parse_effect_manifest(&string("x"))), "expected <effect-manifest-v1 ...> with arity 7");
}

// r[verify molten.authority.no_std_capability_authority_kernel]
#[test]
fn handles_round_trip_and_attenuate_only_by_narrowing() {
    let input = EffectHandleInput {
        kind: "storage".to_string(),
        scope: scope(),
        handler_binding_ref: test_ref("binding"),
        operations: vec!["read".to_string(), "write".to_string()],
        capability_context_ref: test_ref("capability-context"),
        context_ref: None,
        resource_refs: test_refs("resource"),
        not_before: Some(1),
        expires_at: Some(9),
        revocation_refs: Vec::new(),
        transfer: TRANSFER_ATTENUATED_DELEGATION.to_string(),
        parent_handle_ref: None,
        evidence_refs: Vec::new(),
    };
    let parent = effect_handle_value(&input).expect("handle");
    let parsed = parse_effect_handle(&parent).expect("parse handle");
    assert_eq!(parsed.scope, scope());
    assert_eq!((parsed.not_before, parsed.expires_at), (Some(1), Some(9)));
    let narrowed = HandleAttenuationInput {
        scope: scope(),
        operations: vec!["read".to_string()],
        expires_at: Some(5),
        transfer: TRANSFER_LOCAL_ONLY.to_string(),
        evidence_refs: Vec::new(),
    };
    let child = parse_effect_handle(&attenuated_handle_value(&parent, &narrowed).expect("child")).expect("parse child");
    assert_eq!(child.parent_handle_ref, Some(canonical_hash(&parent)));
    let widened = HandleAttenuationInput {
        operations: vec!["delete".to_string()],
        ..narrowed
    };
    assert!(attenuated_handle_value(&parent, &widened).is_err());
}

// r[verify molten.authority.no_std_capability_authority_kernel]
#[test]
fn optional_refs_accept_a_bare_reference_and_cleanup_must_preserve_artifacts() {
    let value = effect_response_value(&EffectResponseInput {
        request_ref: test_ref("request"),
        decision: "pass".to_string(),
        output_ref: None,
        diagnostics: vec!["ok".to_string()],
        evidence_refs: Vec::new(),
    })
    .expect("response");
    let bare = with_field(&value, 3, record("output", vec![string(test_ref("output"))]));
    assert_eq!(parse_effect_response(&bare).expect("bare output").output_ref, Some(test_ref("output")));
    let kept = handle_cleanup_receipt_value(HandleCleanupReceiptInput {
        handle_ref: &test_ref("handle"),
        action: "revoke",
        live_usability: LiveUsability::Revoked,
        artifact_retention: ArtifactRetention::Preserve,
        evidence_refs: &[],
    })
    .expect("cleanup");
    assert!(parse_handle_cleanup_receipt(&kept).expect("parse cleanup").preserve_artifact);
    let dropped = handle_cleanup_receipt_value(HandleCleanupReceiptInput {
        handle_ref: &test_ref("handle"),
        action: "revoke",
        live_usability: LiveUsability::Revoked,
        artifact_retention: ArtifactRetention::Discard,
        evidence_refs: &[],
    })
    .expect("cleanup");
    assert_eq!(
        denial(parse_handle_cleanup_receipt(&dropped)),
        "handle cleanup must preserve historical artifacts for replay"
    );
    let not_boolean = with_field(&kept, 3, record("live-usable", vec![string("no")]));
    assert_eq!(denial(parse_handle_cleanup_receipt(&not_boolean)), "expected boolean for cleanup live usability");
}
