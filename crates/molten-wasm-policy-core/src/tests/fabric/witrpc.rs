//! Unit tests for Wasmtime 49 typed WIT RPC (`molten-fabric-wit-rpc-v1`) planning, transport
//! isolation, call-shape enforcement, replayable transcript validation, and telemetry redaction.
// r[verify molten.component_rpc.wasmtime49_pooled_wit_rpc]

use alloc::string::ToString;

fn cref(seed: &str) -> alloc::string::String {
    crate::refs::content_ref(seed.as_bytes())
}

fn remote_transport() -> crate::witrpc::model::TransportProvenance {
    crate::witrpc::model::TransportProvenance::RemoteQuic {
        alpn: crate::witrpc::ALPN.into(),
        stream_discriminator: crate::witrpc::STREAM_DISCRIMINATOR,
        caller_endpoint_id: "node-alpha".into(),
        callee_endpoint_id: "node-beta".into(),
        session_ref: cref("quic-session-1"),
        generation: 3,
        is_zero_rtt: false,
    }
}

fn local_transport() -> crate::witrpc::model::TransportProvenance {
    crate::witrpc::model::TransportProvenance::LocalInProcess {
        caller_instance_id: "actor-local-a".into(),
        callee_instance_id: "actor-local-b".into(),
        channel_ref: cref("local-channel-1"),
        generation: 3,
    }
}

fn valid_request(transport: crate::witrpc::model::TransportProvenance) -> crate::witrpc::model::PlanRequest {
    crate::witrpc::model::PlanRequest {
        profile_id: crate::witrpc::PROFILE_ID.into(),
        transport,
        codec: crate::witrpc::model::WireCodecKind::CanonicalPreservesDualIdentity,
        caller: crate::witrpc::model::BundleBinding {
            component_ref: cref("caller-component"),
            wit_ref: cref("caller-wit"),
            mantle_bundle_ref: Some(cref("caller-mantle-bundle")),
            is_mantle_materialized: true,
        },
        callee: crate::witrpc::model::BundleBinding {
            component_ref: cref("callee-component"),
            wit_ref: cref("callee-wit"),
            mantle_bundle_ref: Some(cref("callee-mantle-bundle")),
            is_mantle_materialized: true,
        },
        method_scope: crate::witrpc::model::MethodScope {
            wit_package: "aspen:fabric@1.0.0".into(),
            wit_interface: "actor".into(),
            method_name: "call".into(),
            call_shape: crate::witrpc::model::CallShape::DeclaredUnary,
        },
        admitted_methods: alloc::vec!["aspen:fabric@1.0.0/actor.call".into()],
        authority: crate::witrpc::model::AuthorityBinding {
            policy_ref: cref("rpc-policy"),
            ucan_token_ref: cref("rpc-ucan"),
            holder_signature_ref: cref("rpc-holder-sig"),
            nonce_ref: cref("rpc-nonce"),
            is_revoked: false,
            is_expired: false,
        },
        resources: crate::witrpc::model::ResourceBinding {
            resource_ref: cref("rpc-resources"),
            max_request_bytes: 65_536,
            max_response_bytes: 65_536,
            max_fuel: 2_000_000,
        },
        delivery: crate::witrpc::model::DeliveryBinding {
            delivery_mode: "at-most-once-uncertain".into(),
            logical_deadline_ms: 5_000,
            max_concurrent_streams: 16,
        },
        retry_dedup: crate::witrpc::model::RetryDedupContext {
            operation_id: "op-42".into(),
            invocation_id: "inv-99".into(),
            dedup_key_ref: cref("dedup-key-99"),
            max_automatic_retries: 0,
        },
        request_identity: crate::witrpc::model::DualPayloadIdentity {
            wit_wire_digest_ref: cref("wit-wire-req"),
            preserves_ref: cref("preserves-req"),
            payload_bytes: 128,
        },
        replay_context_ref: cref("replay-ctx"),
    }
}

fn completed_transcript(
    plan: &crate::witrpc::model::ExecutionPlan,
    sequence: u64,
) -> crate::witrpc::model::TranscriptRecord {
    crate::witrpc::model::TranscriptRecord {
        schema_id: crate::witrpc::TRANSCRIPT_SCHEMA.into(),
        profile_id: plan.profile_id.clone(),
        plan_ref: plan.plan_ref.clone(),
        transport: plan.transport.clone(),
        caller_component_ref: plan.caller_component_ref.clone(),
        callee_component_ref: plan.callee_component_ref.clone(),
        wit_interface: plan.wit_interface.clone(),
        method_name: plan.method_name.clone(),
        call_shape: crate::witrpc::model::CallShape::DeclaredUnary,
        request_identity: plan.request_identity.clone(),
        response_identity: Some(crate::witrpc::model::DualPayloadIdentity {
            wit_wire_digest_ref: cref("wit-wire-resp"),
            preserves_ref: cref("preserves-resp"),
            payload_bytes: 64,
        }),
        resources: plan.resources.clone(),
        delivery: plan.delivery.clone(),
        retry_dedup: plan.retry_dedup.clone(),
        policy_ref: plan.policy_ref.clone(),
        authority_ref: plan.authority_ref.clone(),
        replay_context_ref: plan.replay_context_ref.clone(),
        sequence,
        outcome: crate::witrpc::model::TranscriptOutcome::Completed,
        non_claims: crate::witrpc::NON_CLAIMS.iter().map(|s| (*s).to_string()).collect(),
    }
}

fn assert_plan_denial(req: &crate::witrpc::model::PlanRequest, expected: crate::witrpc::model::DenialClass) {
    assert_eq!(crate::witrpc::planning::admit_call(req).map_err(|err| err.class), Err(expected));
}

fn assert_replay_denial(
    plan: &crate::witrpc::model::ExecutionPlan,
    recorded: &crate::witrpc::model::TranscriptRecord,
    expected_sequence: u64,
    expected_ref: &str,
    expected_class: crate::witrpc::model::DenialClass,
) {
    let result = crate::witrpc::transcript::validate_replay(&crate::witrpc::transcript::ReplayCheck {
        expected_plan: plan,
        recorded,
        expected_sequence,
        expected_transcript_ref: expected_ref,
    })
    .map_err(|err| err.class);
    assert_eq!(result, Err(expected_class));
}

// r[verify molten.component_rpc.wasmtime49_pooled_wit_rpc]
#[test]
fn plans_remote_quic_and_local_calls_with_truthful_distinct_provenance() {
    let remote_plan = crate::witrpc::planning::admit_call(&valid_request(remote_transport())).expect("remote plan");
    let local_plan = crate::witrpc::planning::admit_call(&valid_request(local_transport())).expect("local plan");
    assert!(crate::refs::valid_content_ref(&remote_plan.plan_ref));
    assert!(crate::refs::valid_content_ref(&local_plan.plan_ref));
    assert_ne!(remote_plan.plan_ref, local_plan.plan_ref);

    for plan in [&remote_plan, &local_plan] {
        let rec = completed_transcript(plan, 0);
        let rec_ref = crate::witrpc::transcript::r#ref(&rec);
        crate::witrpc::transcript::validate_replay(&crate::witrpc::transcript::ReplayCheck {
            expected_plan: plan,
            recorded: &rec,
            expected_sequence: 0,
            expected_transcript_ref: &rec_ref,
        })
        .expect("transcript validates");
    }
}

// r[verify molten.component_rpc.wasmtime49_pooled_wit_rpc]
#[test]
fn denies_cross_alpn_0rtt_postcard_and_loose_artifacts() {
    let mut cross_alpn = valid_request(remote_transport());
    if let crate::witrpc::model::TransportProvenance::RemoteQuic { alpn, .. } = &mut cross_alpn.transport {
        *alpn = crate::witrpc::MESH_POOL_ALPN.into();
    }
    assert_plan_denial(&cross_alpn, crate::witrpc::model::DenialClass::CrossAlpnDispatchDenied);

    let mut bad_disc = valid_request(remote_transport());
    if let crate::witrpc::model::TransportProvenance::RemoteQuic {
        stream_discriminator, ..
    } = &mut bad_disc.transport
    {
        *stream_discriminator = *b"BAD!";
    }
    assert_plan_denial(&bad_disc, crate::witrpc::model::DenialClass::InvalidStreamDiscriminator);

    let mut zero_rtt = valid_request(remote_transport());
    if let crate::witrpc::model::TransportProvenance::RemoteQuic { is_zero_rtt, .. } = &mut zero_rtt.transport {
        *is_zero_rtt = true;
    }
    assert_plan_denial(&zero_rtt, crate::witrpc::model::DenialClass::ZeroRttDenied);

    let mut postcard = valid_request(remote_transport());
    postcard.codec = crate::witrpc::model::WireCodecKind::Postcard;
    assert_plan_denial(&postcard, crate::witrpc::model::DenialClass::UnsupportedCodec);

    let mut loose = valid_request(remote_transport());
    loose.callee.is_mantle_materialized = false;
    assert_plan_denial(&loose, crate::witrpc::model::DenialClass::LooseArtifactDenied);
}

// r[verify molten.component_rpc.wasmtime49_pooled_wit_rpc]
#[test]
fn denies_undeclared_shapes_wrong_method_revoked_grants_and_retired_profiles() {
    for shape in [
        crate::witrpc::model::CallShape::UndeclaredStream,
        crate::witrpc::model::CallShape::UndeclaredFuture,
        crate::witrpc::model::CallShape::ImplicitCancellation,
    ] {
        let mut req = valid_request(remote_transport());
        req.method_scope.call_shape = shape;
        let receipt = crate::witrpc::planning::admit_call(&req).expect_err("undeclared shape denied");
        assert_eq!(receipt.class, crate::witrpc::model::DenialClass::UndeclaredCallShape);
        assert!(crate::refs::valid_content_ref(&receipt.receipt_ref));
    }

    let mut wrong_method = valid_request(remote_transport());
    wrong_method.method_scope.method_name = "drop-cluster".into();
    assert_plan_denial(&wrong_method, crate::witrpc::model::DenialClass::UnadmittedMethod);

    let mut revoked = valid_request(local_transport());
    revoked.authority.is_revoked = true;
    assert_plan_denial(&revoked, crate::witrpc::model::DenialClass::AuthorityDenied);

    let mut auto_retry = valid_request(remote_transport());
    auto_retry.retry_dedup.max_automatic_retries = 1;
    assert_plan_denial(&auto_retry, crate::witrpc::model::DenialClass::RetryPolicyDenied);

    let mut retired = valid_request(remote_transport());
    retired.profile_id = crate::component::retired::RPC_PROFILES[0].into();
    assert_plan_denial(&retired, crate::witrpc::model::DenialClass::RetiredProfileDenied);
}

// r[verify molten.component_rpc.wasmtime49_pooled_wit_rpc]
#[test]
fn transcript_replay_denies_substitution_reordering_drift_and_secret_telemetry() {
    let plan = crate::witrpc::planning::admit_call(&valid_request(remote_transport())).expect("admitted plan");
    let valid_rec = completed_transcript(&plan, 3);
    let valid_ref = crate::witrpc::transcript::r#ref(&valid_rec);

    assert_replay_denial(
        &plan,
        &valid_rec,
        3,
        &cref("wrong-transcript-ref"),
        crate::witrpc::model::DenialClass::TranscriptTampered,
    );
    assert_replay_denial(
        &plan,
        &valid_rec,
        4,
        &valid_ref,
        crate::witrpc::model::DenialClass::TranscriptSequenceMismatch,
    );

    let mut sub_callee = valid_rec.clone();
    sub_callee.callee_component_ref = cref("malicious-callee");
    let mut alt_dedup = valid_rec.clone();
    alt_dedup.retry_dedup.dedup_key_ref = cref("different-dedup");
    let mut alt_delivery = valid_rec.clone();
    alt_delivery.delivery.logical_deadline_ms = 99_999;
    let mut swapped_transport = valid_rec.clone();
    swapped_transport.transport = local_transport();

    for mutated in [&sub_callee, &alt_dedup, &alt_delivery, &swapped_transport] {
        assert_replay_denial(
            &plan,
            mutated,
            3,
            &crate::witrpc::transcript::r#ref(mutated),
            crate::witrpc::model::DenialClass::TranscriptBindingMismatch,
        );
    }

    let safe_attrs = alloc::vec![
        ("component_role".into(), "callee".into()),
        ("receipt_ref".into(), valid_ref.clone())
    ];
    crate::witrpc::transcript::validate_telemetry_attributes(&safe_attrs, &valid_ref)
        .expect("redacted telemetry passes");

    let secret_attrs = alloc::vec![("authorization".into(), "Bearer secret".into())];
    assert_eq!(
        crate::witrpc::transcript::validate_telemetry_attributes(&secret_attrs, &valid_ref).map_err(|e| e.class),
        Err(crate::witrpc::model::DenialClass::TelemetryRedactionDenied)
    );
}
