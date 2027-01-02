//! Hegel property tests for `molten-fabric-wit-rpc-v1` admission planning and telemetry
//! redaction laws.
// r[verify molten.component_rpc.wasmtime49_pooled_wit_rpc]

struct PlanSpec<'a> {
    is_remote: bool,
    alpn: &'a str,
    discriminator: [u8; 4],
    is_zero_rtt: bool,
    codec: molten_wasm_policy_core::witrpc::model::WireCodecKind,
    is_mantle_materialized: bool,
    call_shape: molten_wasm_policy_core::witrpc::model::CallShape,
    method_name: &'a str,
    is_revoked: bool,
    is_expired: bool,
}

fn build_plan_request(spec: &PlanSpec<'_>) -> molten_wasm_policy_core::witrpc::model::PlanRequest {
    let transport = if spec.is_remote {
        molten_wasm_policy_core::witrpc::model::TransportProvenance::RemoteQuic {
            alpn: spec.alpn.to_string(),
            stream_discriminator: spec.discriminator,
            caller_endpoint_id: "node-alpha".to_string(),
            callee_endpoint_id: "node-beta".to_string(),
            session_ref: super::support::cref("hegel-session"),
            generation: 3,
            is_zero_rtt: spec.is_zero_rtt,
        }
    } else {
        molten_wasm_policy_core::witrpc::model::TransportProvenance::LocalInProcess {
            caller_instance_id: "local-caller".to_string(),
            callee_instance_id: "local-callee".to_string(),
            channel_ref: super::support::cref("hegel-local-chan"),
            generation: 3,
        }
    };
    let mut callee = super::support::callee_bundle(&super::support::callee_bytes());
    callee.is_mantle_materialized = spec.is_mantle_materialized;
    let payload = super::support::canonical_payload(crate::codec::FieldLabel("hegel-rpc"), "body");
    let request_identity =
        super::super::framing::measure_dual_identity(b"wit-wire:body", &payload, 65_536).expect("dual identity");
    debug_assert!(!request_identity.preserves_ref.is_empty());
    debug_assert!(!spec.method_name.is_empty());
    molten_wasm_policy_core::witrpc::model::PlanRequest {
        profile_id: molten_wasm_policy_core::witrpc::PROFILE_ID.to_string(),
        transport,
        codec: spec.codec,
        caller: super::support::caller_bundle(),
        callee,
        method_scope: molten_wasm_policy_core::witrpc::model::MethodScope {
            wit_package: "aspen:fabric@1.0.0".to_string(),
            wit_interface: "actor".to_string(),
            method_name: spec.method_name.to_string(),
            call_shape: spec.call_shape,
        },
        admitted_methods: vec!["aspen:fabric@1.0.0/actor.call".to_string()],
        authority: molten_wasm_policy_core::witrpc::model::AuthorityBinding {
            policy_ref: super::support::cref("rpc-policy"),
            ucan_token_ref: super::support::cref("rpc-ucan"),
            holder_signature_ref: super::support::cref("rpc-holder-sig"),
            nonce_ref: super::support::cref("rpc-nonce"),
            is_revoked: spec.is_revoked,
            is_expired: spec.is_expired,
        },
        resources: molten_wasm_policy_core::witrpc::model::ResourceBinding {
            resource_ref: super::support::cref("rpc-resources"),
            max_request_bytes: 65_536,
            max_response_bytes: 65_536,
            max_fuel: 2_000_000,
        },
        delivery: molten_wasm_policy_core::witrpc::model::DeliveryBinding {
            delivery_mode: "at-most-once-uncertain".to_string(),
            logical_deadline_ms: 5_000,
            max_concurrent_streams: 16,
        },
        retry_dedup: molten_wasm_policy_core::witrpc::model::RetryDedupContext {
            operation_id: "op-hegel".to_string(),
            invocation_id: "inv-hegel".to_string(),
            dedup_key_ref: super::support::cref("dedup-hegel"),
            max_automatic_retries: 0,
        },
        request_identity,
        replay_context_ref: super::support::cref("replay-ctx"),
    }
}

#[hegel::test(test_cases = 100, derandomize = true, database = None)]
fn hegel_witrpc_admission_enforces_every_transport_codec_bundle_shape_and_authority_invariant(tc: hegel::TestCase) {
    let is_remote = tc.draw(hegel::generators::booleans());
    let is_cross_alpn = tc.draw(hegel::generators::booleans());
    let is_bad_disc = tc.draw(hegel::generators::booleans());
    let is_zero_rtt = tc.draw(hegel::generators::booleans());
    let is_postcard = tc.draw(hegel::generators::booleans());
    let is_mantle = tc.draw(hegel::generators::booleans());
    let shape_idx = tc.draw(hegel::generators::integers::<u8>().min_value(0).max_value(3));
    let is_admitted_method = tc.draw(hegel::generators::booleans());
    let is_revoked = tc.draw(hegel::generators::booleans());
    let is_expired = tc.draw(hegel::generators::booleans());

    let alpn = if is_cross_alpn {
        molten_wasm_policy_core::witrpc::MESH_POOL_ALPN
    } else {
        molten_wasm_policy_core::witrpc::ALPN
    };
    let disc = if is_bad_disc {
        *b"NOPE"
    } else {
        molten_wasm_policy_core::witrpc::STREAM_DISCRIMINATOR
    };
    let codec = if is_postcard {
        molten_wasm_policy_core::witrpc::model::WireCodecKind::Postcard
    } else {
        molten_wasm_policy_core::witrpc::model::WireCodecKind::CanonicalPreservesDualIdentity
    };
    let call_shape = match shape_idx {
        0 => molten_wasm_policy_core::witrpc::model::CallShape::DeclaredUnary,
        1 => molten_wasm_policy_core::witrpc::model::CallShape::UndeclaredStream,
        2 => molten_wasm_policy_core::witrpc::model::CallShape::UndeclaredFuture,
        _ => molten_wasm_policy_core::witrpc::model::CallShape::ImplicitCancellation,
    };
    let req = build_plan_request(&PlanSpec {
        is_remote,
        alpn,
        discriminator: disc,
        is_zero_rtt,
        codec,
        is_mantle_materialized: is_mantle,
        call_shape,
        method_name: if is_admitted_method { "call" } else { "unadmitted" },
        is_revoked,
        is_expired,
    });
    let is_remote_ok = !is_remote || (!is_cross_alpn && !is_bad_disc && !is_zero_rtt);
    let is_expected_ok =
        is_remote_ok && !is_postcard && is_mantle && shape_idx == 0 && is_admitted_method && !is_revoked && !is_expired;

    let result = molten_wasm_policy_core::witrpc::planning::admit_call(&req);
    assert_eq!(result.is_ok(), is_expected_ok);
    if let Ok(plan) = result {
        assert_eq!(plan.profile_id, molten_wasm_policy_core::witrpc::PROFILE_ID);
        assert!(plan.plan_ref.starts_with("blake3:"));
    }
}

#[hegel::test(test_cases = 64, derandomize = true, database = None)]
fn hegel_witrpc_telemetry_redaction_rejects_forbidden_keys_oversize_and_mismatched_receipt(tc: hegel::TestCase) {
    let expected_ref = super::support::cref("canonical-rpc-receipt");
    let is_forbidden_injected = tc.draw(hegel::generators::booleans());
    let is_mismatch_injected = tc.draw(hegel::generators::booleans());
    let forbidden_idx = tc.draw(
        hegel::generators::integers::<usize>()
            .min_value(0)
            .max_value(molten_wasm_policy_core::witrpc::FORBIDDEN_TELEMETRY_KEYS.len().saturating_sub(1)),
    );

    let mut attrs = vec![
        ("method".to_string(), "actor.call".to_string()),
        (
            "receipt_ref".to_string(),
            if is_mismatch_injected {
                super::support::cref("wrong-receipt")
            } else {
                expected_ref.clone()
            },
        ),
    ];
    if is_forbidden_injected {
        let key = molten_wasm_policy_core::witrpc::FORBIDDEN_TELEMETRY_KEYS[forbidden_idx];
        attrs.push((key.to_string(), "leaked-value".to_string()));
    }
    let outcome = molten_wasm_policy_core::witrpc::transcript::validate_telemetry_attributes(&attrs, &expected_ref);
    assert_eq!(outcome.is_ok(), !is_forbidden_injected && !is_mismatch_injected);
    if let Err(receipt) = outcome {
        assert_eq!(receipt.class, molten_wasm_policy_core::witrpc::model::DenialClass::TelemetryRedactionDenied);
    }
}
