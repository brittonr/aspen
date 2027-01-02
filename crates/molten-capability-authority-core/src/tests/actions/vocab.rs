//! Effect vocabularies, declared effects, attenuation, and admission diagnostics.

use crate::actions::*;
use crate::tests::support::*;

struct DeclaredSpec<'a> {
    effect_id: &'a str,
    operation: &'a str,
}

fn declared(spec: DeclaredSpec<'_>) -> DeclaredEffect {
    DeclaredEffect {
        effect_id: spec.effect_id.to_string(),
        operation: spec.operation.to_string(),
        input_schema_ref: test_ref("input-schema"),
        output_schema_ref: test_ref("output-schema"),
        resource_class: "default".to_string(),
        capability_refs: test_refs("capability"),
        evidence_refs: Vec::new(),
    }
}

fn manifest(declared_effects: Vec<DeclaredEffect>) -> EffectManifest<()> {
    EffectManifest {
        manifest_ref: test_ref("manifest"),
        artifact_kind: "wasm".to_string(),
        artifact_ref: test_ref("artifact"),
        executor_kind: "wasm".to_string(),
        declared_effects,
        policy_refs: Vec::new(),
        evidence_refs: Vec::new(),
        checks: Vec::new(),
        value: (),
    }
}

fn scope(actor: Option<&str>) -> EffectScope {
    EffectScope {
        run_ref: test_ref("run"),
        session_ref: test_ref("session"),
        actor_ref: actor.map(test_ref),
        turn_ref: None,
    }
}

// r[verify molten.authority.no_std_capability_authority_kernel]
#[test]
fn vocabularies_and_declared_effects_deny_with_shell_messages() {
    assert!(validate_handler_profile("replay").is_ok());
    let profile = validate_handler_profile("ambient").expect_err("unknown profile");
    assert_eq!(profile.to_string(), "unsupported effect handler profile ambient");
    assert!(
        validate_declared_effects(&[
            declared(DeclaredSpec {
                effect_id: "clock",
                operation: "now",
            }),
            declared(DeclaredSpec {
                effect_id: "clock",
                operation: "sleep",
            }),
        ])
        .is_ok()
    );
    let duplicate = validate_declared_effects(&[
        declared(DeclaredSpec {
            effect_id: "clock",
            operation: "now",
        }),
        declared(DeclaredSpec {
            effect_id: "clock",
            operation: "now",
        }),
    ])
    .expect_err("duplicate declared effect");
    assert_eq!(duplicate.to_string(), "duplicate declared effect clock operation now");
    let malformed = validate_declared_effects(&[declared(DeclaredSpec {
        effect_id: "Clock",
        operation: "now",
    })])
    .expect_err("uppercase id");
    assert_eq!(malformed.to_string(), "effect id Clock must use lowercase ascii, digits, or effect separators");
    let empty = validate_declared_effects(&[]).expect_err("no effects");
    assert_eq!(empty.to_string(), "effect manifest must declare at least one effect");
    let operations = validate_operations(&["read".to_string(), "read".to_string()]).expect_err("duplicate op");
    assert_eq!(operations.to_string(), "duplicate effect operation read");
    let refs = validate_unique_refs(&[test_ref("a"), test_ref("a")], "handler profile binding ref")
        .expect_err("duplicate ref");
    assert_eq!(refs.to_string(), format!("duplicate handler profile binding ref {}", test_ref("a")));
}

// r[verify molten.authority.no_std_capability_authority_kernel]
#[test]
fn attenuation_never_widens_scope_operations_transfer_or_expiry() {
    assert!(validate_scope_narrows(&scope(None), &scope(Some("actor"))).is_ok());
    let escape = validate_scope_narrows(&scope(Some("actor")), &scope(Some("other"))).expect_err("actor escape");
    assert_eq!(escape.to_string(), "attenuated effect handle cannot escape parent actor scope");
    let parent = ["read".to_string(), "write".to_string()];
    assert!(validate_operation_subset(&parent, &["read".to_string()]).is_ok());
    let widened = validate_operation_subset(&parent, &["delete".to_string()]).expect_err("new operation");
    assert_eq!(widened.to_string(), "attenuated effect handle operation delete is not in parent operation set");
    assert!(
        validate_transfer_attenuation(TransferAttenuation {
            parent: TRANSFER_REMOTE_PROXY,
            child: TRANSFER_LOCAL_ONLY,
        })
        .is_ok()
    );
    assert!(
        validate_transfer_attenuation(TransferAttenuation {
            parent: TRANSFER_LOCAL_ONLY,
            child: TRANSFER_ATTENUATED_DELEGATION,
        })
        .is_err()
    );
    assert!(
        validate_transfer_attenuation(TransferAttenuation {
            parent: TRANSFER_ATTENUATED_DELEGATION,
            child: TRANSFER_REMOTE_PROXY,
        })
        .is_err()
    );
    assert!(validate_expiry_attenuation(Some(10), Some(9)).is_ok());
    assert!(validate_expiry_attenuation(None, None).is_ok());
    assert!(validate_expiry_attenuation(Some(10), Some(11)).is_err());
    let removed = validate_expiry_attenuation(Some(10), None).expect_err("expiry removed");
    assert_eq!(removed.to_string(), "attenuated effect handle cannot remove parent expiry");
}

// r[verify molten.authority.no_std_capability_authority_kernel]
#[test]
fn support_diagnostics_follow_manifest_order() {
    let manifest = manifest(vec![
        declared(DeclaredSpec {
            effect_id: "clock",
            operation: "now",
        }),
        declared(DeclaredSpec {
            effect_id: "blob",
            operation: "put",
        }),
        declared(DeclaredSpec {
            effect_id: "net",
            operation: "get",
        }),
    ]);
    let mut mismatched = declared(DeclaredSpec {
        effect_id: "blob",
        operation: "put",
    });
    mismatched.resource_class = "bulk".to_string();
    let supported = [
        declared(DeclaredSpec {
            effect_id: "net",
            operation: "get",
        }),
        mismatched,
    ];
    assert_eq!(effect_support_diagnostics(&manifest, &supported), [
        "handler profile does not support declared effect clock operation now",
        "handler profile schema/resource/capability mismatch for effect blob operation put",
    ]);
    let both = [
        declared(DeclaredSpec {
            effect_id: "blob",
            operation: "put",
        }),
        supported[1].clone(),
        declared(DeclaredSpec {
            effect_id: "clock",
            operation: "now",
        }),
        declared(DeclaredSpec {
            effect_id: "net",
            operation: "get",
        }),
    ];
    assert!(effect_support_diagnostics(&manifest, &both).is_empty());
}

// r[verify molten.authority.no_std_capability_authority_kernel]
#[test]
fn replay_binding_drift_needs_compatibility_evidence() {
    let mut input = EffectProfileReplayBindingInput {
        integration_kind: "replay".to_string(),
        subject_ref: test_ref("subject"),
        effect_manifest_ref: test_ref("manifest-b"),
        handler_profile_ref: test_ref("profile"),
        profile_admission_ref: test_ref("admission"),
        expected_manifest_ref: Some(test_ref("manifest-a")),
        expected_handler_profile_ref: Some(test_ref("profile")),
        compatibility_ref: None,
        evidence_refs: Vec::new(),
    };
    assert_eq!(effect_profile_replay_binding_diagnostics(&input), [
        "effect profile binding manifest ref changed without compatibility evidence"
    ]);
    input.compatibility_ref = Some(test_ref("compatibility"));
    assert!(effect_profile_replay_binding_diagnostics(&input).is_empty());
    assert_eq!(unison_effect_compatibility_claim_diagnostics("Unison-Compatible runtime").len(), 1);
    assert!(unison_effect_compatibility_claim_diagnostics("prior art: unison abilities").is_empty());
}
