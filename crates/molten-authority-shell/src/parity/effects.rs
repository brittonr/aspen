//! Effect manifest, profile, request, response, binding, handle, and admission bytes.

#![cfg(test)]

use molten_actions::*;

use super::*;

fn scope(actor: Option<&str>) -> EffectScope {
    EffectScope {
        run_ref: r("run"),
        session_ref: r("session"),
        actor_ref: actor.map(r),
        turn_ref: None,
    }
}

struct DeclaredSpec<'a> {
    effect_id: &'a str,
    operation: &'a str,
    resource_class: &'a str,
}

fn declared(spec: DeclaredSpec<'_>) -> DeclaredEffect {
    DeclaredEffect {
        effect_id: spec.effect_id.to_string(),
        operation: spec.operation.to_string(),
        input_schema_ref: r("input-schema"),
        output_schema_ref: r("output-schema"),
        resource_class: spec.resource_class.to_string(),
        capability_refs: rs(&["capability"]),
        evidence_refs: rs(&["effect-evidence"]),
    }
}

fn records() -> (IoValue, IoValue, IoValue) {
    let manifest = molten_actions::effect_manifest_value(&EffectManifestInput {
        artifact_kind: "wasm".to_string(),
        artifact_ref: r("artifact"),
        executor_kind: "wasm".to_string(),
        declared_effects: vec![
            declared(DeclaredSpec {
                effect_id: "clock",
                operation: "now",
                resource_class: "hostcall",
            }),
            declared(DeclaredSpec {
                effect_id: "blob",
                operation: "put",
                resource_class: "storage",
            }),
        ],
        policy_refs: rs(&["policy"]),
        evidence_refs: rs(&["manifest-evidence"]),
    });
    let profile = molten_actions::handler_profile_value(&HandlerProfileInput {
        profile: molten_actions::HANDLER_PROFILE_LOCAL.to_string(),
        handler_binding_refs: rs(&["binding-a", "binding-b"]),
        policy_ref: r("policy"),
        capability_context_ref: r("capability-context"),
        resource_refs: rs(&["resource"]),
        evidence_refs: rs(&["profile-evidence"]),
    });
    let request = molten_actions::effect_request_value(&EffectRequestInput {
        artifact_ref: r("artifact"),
        effect_id: "clock".to_string(),
        operation: "now".to_string(),
        handler_profile: molten_actions::HANDLER_PROFILE_LOCAL.to_string(),
        input_ref: r("input"),
        capability_refs: Vec::new(),
        evidence_refs: rs(&["request-evidence"]),
    });
    let (manifest, profile, request) =
        (manifest.expect("manifest"), profile.expect("profile"), request.expect("request"));
    assert!(manifest.is_record());
    assert!(profile.is_record());
    assert!(request.is_record());
    (manifest, profile, request)
}

fn handles() -> (IoValue, IoValue, IoValue) {
    let binding = molten_actions::handler_binding_value(&HandlerBindingInput {
        profile: "local".to_string(),
        scope: scope(None),
        adapter_kind: "storage".to_string(),
        adapter_ref: r("adapter"),
        executor_preflight_ref: Some(r("preflight")),
        policy_ref: r("policy"),
        capability_context_ref: r("capability-context"),
        context_ref: Some(r("authority-context")),
        resource_refs: rs(&["resource"]),
        operations: vec!["read".to_string(), "write".to_string()],
        evidence_refs: rs(&["binding-evidence"]),
    })
    .expect("binding");
    let handle = molten_actions::effect_handle_value(&EffectHandleInput {
        kind: "storage".to_string(),
        scope: scope(None),
        handler_binding_ref: molten_preserves_shell::canonical_hash(&binding).expect("binding ref"),
        operations: vec!["read".to_string(), "write".to_string()],
        capability_context_ref: r("capability-context"),
        context_ref: None,
        resource_refs: rs(&["resource"]),
        not_before: Some(1),
        expires_at: Some(50),
        revocation_refs: rs(&["revocation"]),
        transfer: molten_actions::TRANSFER_ATTENUATED_DELEGATION.to_string(),
        parent_handle_ref: None,
        evidence_refs: rs(&["handle-evidence"]),
    })
    .expect("handle");
    let child = molten_actions::attenuated_handle_value(&handle, &HandleAttenuationInput {
        scope: scope(Some("actor")),
        operations: vec!["read".to_string()],
        expires_at: Some(40),
        transfer: molten_actions::TRANSFER_LOCAL_ONLY.to_string(),
        evidence_refs: rs(&["attenuation-evidence"]),
    })
    .expect("attenuated handle");
    assert!(binding.is_record());
    assert!(handle.is_record());
    assert!(child.is_record());
    (binding, handle, child)
}

fn admissions(manifest: &IoValue, profile: &IoValue, request: &IoValue) -> Vec<(&'static str, IoValue)> {
    let binding = molten_actions::admit_effect_request(manifest, profile, request, &rs(&["admission-evidence"]));
    let profile_admission = molten_actions::admit_handler_profile_for_manifest(HandlerProfileAdmissionInput {
        manifest: manifest.clone(),
        handler_profile: profile.clone(),
        supported_effects: vec![
            declared(DeclaredSpec {
                effect_id: "clock",
                operation: "now",
                resource_class: "hostcall",
            }),
            declared(DeclaredSpec {
                effect_id: "blob",
                operation: "put",
                resource_class: "bulk",
            }),
        ],
        determinism_class: molten_actions::EFFECT_DETERMINISM_DETERMINISTIC.to_string(),
        replay_class: molten_actions::EFFECT_REPLAY_CLASS_RECORDED.to_string(),
        current_policy_ref: r("policy"),
        current_capability_context_ref: r("stale-capability-context"),
        evidence_refs: rs(&["admission-evidence"]),
    })
    .expect("profile admission");
    let replay = molten_actions::bind_effect_profile_replay_evidence(EffectProfileReplayBindingInput {
        integration_kind: "job-dag".to_string(),
        subject_ref: r("subject"),
        effect_manifest_ref: r("manifest-b"),
        handler_profile_ref: r("profile-b"),
        profile_admission_ref: profile_admission.receipt_ref.clone(),
        expected_manifest_ref: Some(r("manifest-a")),
        expected_handler_profile_ref: Some(r("profile-a")),
        compatibility_ref: None,
        evidence_refs: rs(&["replay-evidence"]),
    })
    .expect("replay binding");
    let rows = vec![
        ("effect-binding-receipt-deny", binding.expect("binding receipt").value),
        ("handler-profile-admission", profile_admission.value),
        ("effect-profile-replay-binding", replay.value),
    ];
    assert!(manifest.is_record());
    assert_eq!(rows.len(), 3);
    rows
}

fn auxiliary() -> Vec<(&'static str, IoValue)> {
    let compound = molten_actions::compound_handler_profile_value(&CompoundHandlerProfileInput {
        profile: "compound".to_string(),
        scope: scope(Some("actor")),
        handler_binding_refs: rs(&["binding-a"]),
        child_handle_refs: rs(&["child-a", "child-b"]),
        policy_ref: r("policy"),
        capability_context_ref: r("capability-context"),
        context_ref: None,
        resource_refs: rs(&["resource"]),
        evidence_refs: rs(&["compound-evidence"]),
    });
    let dynamic = molten_actions::dynamic_operation_record_value(&DynamicOperationRecordInput {
        operation: "invoke".to_string(),
        adapter_ref: r("adapter"),
        callable_ref: r("callable"),
        request_ref: r("request"),
        response_ref: r("response"),
        policy_ref: r("policy"),
        capability_context_ref: r("capability-context"),
        resource_refs: rs(&["resource"]),
        evidence_refs: Vec::new(),
    });
    let cleanup = molten_actions::handle_cleanup_receipt_value(molten_actions::HandleCleanupReceiptInput {
        handle_ref: &r("handle"),
        action: "revoke",
        live_usability: molten_actions::LiveUsability::Revoked,
        artifact_retention: molten_actions::ArtifactRetention::Preserve,
        evidence_refs: &rs(&["cleanup"]),
    });
    let response = molten_actions::effect_response_value(&EffectResponseInput {
        request_ref: r("request"),
        decision: "deny".to_string(),
        output_ref: None,
        diagnostics: vec!["denied by policy".to_string()],
        evidence_refs: rs(&["response-evidence"]),
    });
    let rows = vec![
        ("compound-handler-profile", compound.expect("compound")),
        ("dynamic-operation", dynamic.expect("dynamic operation")),
        ("handle-cleanup", cleanup.expect("cleanup")),
        ("effect-response", response.expect("response")),
    ];
    assert_eq!(rows.len(), 4);
    assert!(rows.iter().all(|(_, value)| value.is_record()));
    rows
}

fn cases() -> Vec<(&'static str, IoValue)> {
    let (manifest, profile, request) = records();
    let (binding, handle, child) = handles();
    let mut cases = admissions(&manifest, &profile, &request);
    cases.extend([
        ("effect-manifest", manifest),
        ("handler-profile", profile),
        ("effect-request", request),
        ("handler-binding", binding),
        ("effect-handle", handle),
        ("attenuated-handle", child),
    ]);
    cases.extend(auxiliary());
    cases
}

// r[verify molten.authority.no_std_capability_authority_kernel]
#[test]
fn effect_records_keep_pre_extraction_identities() {
    super::check(cases(), EXPECTED);
}

const EXPECTED: &[(&str, &str)] = &[
    (
        "effect-binding-receipt-deny",
        "blake3:e9e3854d9ccdaad44629a4fcf2b106d30bc0daf5550ef12011f3465ffb4e13ec",
    ),
    (
        "handler-profile-admission",
        "blake3:f5a703db142815e27c09450bd44011f4e4ae8300c8a5428f3c85e63e1d0f7e0d",
    ),
    (
        "effect-profile-replay-binding",
        "blake3:54ddcfe737f7135903a027e59243baaed65b9316f5fc48dba0ae2b956088acfa",
    ),
    ("effect-manifest", "blake3:e9f75eee476426ae6a7af6f3bd701d6836f7574f296270d36725b63dc80fa652"),
    ("handler-profile", "blake3:22439afc60fc44ea66b7fe0e009d591797759f7edacbcdf06e0399337732ee92"),
    ("effect-request", "blake3:f5fd1604c7a97d63aad3b09456b7671a08d7ffdd65c29d5e698d92c77ebb9a30"),
    ("handler-binding", "blake3:ff200b2e6caacfb9e8d5fc8a8d9fa70a63a0064b463c89413c397237b20e30c4"),
    ("effect-handle", "blake3:1cd7b8db889a96aa138d7a665a811cb8a8ea883e74b9a415c753f11d7f9a5657"),
    ("attenuated-handle", "blake3:e81c1e77b42b8fe63c3735897f569afa98b6ebcbb94fe8299b4946f33232b344"),
    (
        "compound-handler-profile",
        "blake3:08264567a6989e0f0bb631f8c1650a693258610f042bf87867fc0cad6cc6c94f",
    ),
    ("dynamic-operation", "blake3:0f2052f462c62ceb6da13bf496b0bbc7e87b553ffdf089e1d010abeb515ee175"),
    ("handle-cleanup", "blake3:cb45d8f6d58ba29f70f54031b7d67b9894bdd89ea0052d431258a9d739229c5a"),
    ("effect-response", "blake3:79edb53b0f3a4015fc6fec51c5e47a2e750b427dd62f7113d0f9cd2d83234304"),
];
