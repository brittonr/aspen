//! Positive concurrent local & remote dispatch tests and planted negative controls for
//! `molten-fabric-wit-rpc-v1`.
// r[verify molten.component_rpc.wasmtime49_pooled_wit_rpc]

// r[verify molten.component_rpc.wasmtime49_pooled_wit_rpc]
#[tokio::test]
async fn concurrent_multiplexed_local_and_remote_calls_preserve_truthful_provenance() {
    let (dispatcher, callee) = super::support::build_wasmtime_dispatcher();
    let (local_chan, local_server) = super::super::channel::LocalRpcServer::pair(
        std::sync::Arc::clone(&dispatcher),
        "caller-local",
        "callee-local",
        5,
    );
    let server_handle = tokio::spawn(local_server.run());
    let local_client = super::super::channel::RpcClient::new(super::super::channel::Transport::Local(local_chan));
    let remote_chan = super::super::channel::Remote::new(
        super::support::remote_meta(
            molten_wasm_policy_core::witrpc::ALPN,
            molten_wasm_policy_core::witrpc::STREAM_DISCRIMINATOR,
            false,
        ),
        std::sync::Arc::clone(&dispatcher),
    );
    let remote_client = super::super::channel::RpcClient::new(super::super::channel::Transport::Remote(remote_chan));

    let mut tasks = tokio::task::JoinSet::new();
    spawn_verified_batch(&mut tasks, &local_client, &callee, "local", true);
    spawn_verified_batch(&mut tasks, &remote_client, &callee, "remote", false);
    while let Some(joined) = tasks.join_next().await {
        joined.expect("concurrent RPC task completed without panic");
    }
    assert_eq!(dispatcher.transcripts().len(), 8, "all 8 concurrent local+remote transcripts recorded");
    server_handle.abort();
}

fn spawn_verified_batch(
    tasks: &mut tokio::task::JoinSet<()>,
    client: &super::super::channel::RpcClient,
    callee: &molten_wasm_policy_core::witrpc::model::BundleBinding,
    prefix: &'static str,
    is_local: bool,
) {
    for idx in 0_u32..4 {
        let client_clone = client.clone();
        let callee_clone = callee.clone();
        tasks.spawn(async move {
            let input = super::support::valid_call_input(
                &callee_clone,
                &format!("{prefix}-op-{idx}"),
                &format!("{prefix}-inv-{idx}"),
                &format!("{prefix}-dedup-{idx}"),
                &format!("{prefix}-msg-{idx}"),
            );
            let expected = input.preserves_bytes.clone();
            let outcome = client_clone.call(input).await.expect("RPC call succeeds");
            assert_eq!(outcome.preserves_bytes, expected);
            if is_local {
                assert!(matches!(
                    outcome.transcript.record.transport,
                    molten_wasm_policy_core::witrpc::model::TransportProvenance::LocalInProcess { .. }
                ));
            } else {
                assert!(matches!(
                    outcome.transcript.record.transport,
                    molten_wasm_policy_core::witrpc::model::TransportProvenance::RemoteQuic { is_zero_rtt: false, .. }
                ));
            }
            assert_eq!(
                molten_wasm_policy_core::witrpc::transcript::r#ref(&outcome.transcript.record),
                outcome.transcript.transcript_ref
            );
        });
    }
}

// r[verify molten.component_rpc.wasmtime49_pooled_wit_rpc]
#[tokio::test]
async fn cross_alpn_bad_discriminator_zero_rtt_and_postcard_are_denied() {
    let (dispatcher, callee) = super::support::build_wasmtime_dispatcher();

    let mesh_pool_meta = super::support::remote_meta(
        molten_wasm_policy_core::witrpc::MESH_POOL_ALPN,
        molten_wasm_policy_core::witrpc::STREAM_DISCRIMINATOR,
        false,
    );
    assert_eq!(
        mesh_pool_meta.pool_key.validate().expect_err("mesh-pool/2 ALPN denied").class,
        molten_wasm_policy_core::witrpc::model::DenialClass::CrossAlpnDispatchDenied
    );
    let cross_alpn_client = super::super::channel::RpcClient::new(super::super::channel::Transport::Remote(
        super::super::channel::Remote::new(mesh_pool_meta, std::sync::Arc::clone(&dispatcher)),
    ));
    let cross_err = cross_alpn_client
        .call(super::support::valid_call_input(&callee, "op-alpn", "inv-alpn", "dedup-alpn", "x"))
        .await
        .expect_err("cross-ALPN dispatch denied");
    assert_eq!(cross_err.class, molten_wasm_policy_core::witrpc::model::DenialClass::CrossAlpnDispatchDenied);

    let bad_disc_client = super::super::channel::RpcClient::new(super::super::channel::Transport::Remote(
        super::super::channel::Remote::new(
            super::support::remote_meta(molten_wasm_policy_core::witrpc::ALPN, *b"BAD!", false),
            std::sync::Arc::clone(&dispatcher),
        ),
    ));
    let disc_err = bad_disc_client
        .call(super::support::valid_call_input(&callee, "op-disc", "inv-disc", "dedup-disc", "x"))
        .await
        .expect_err("bad stream discriminator denied");
    assert_eq!(disc_err.class, molten_wasm_policy_core::witrpc::model::DenialClass::InvalidStreamDiscriminator);

    let zero_rtt_client = super::super::channel::RpcClient::new(super::super::channel::Transport::Remote(
        super::super::channel::Remote::new(
            super::support::remote_meta(
                molten_wasm_policy_core::witrpc::ALPN,
                molten_wasm_policy_core::witrpc::STREAM_DISCRIMINATOR,
                true,
            ),
            std::sync::Arc::clone(&dispatcher),
        ),
    ));
    let zrtt_err = zero_rtt_client
        .call(super::support::valid_call_input(&callee, "op-0rtt", "inv-0rtt", "dedup-0rtt", "x"))
        .await
        .expect_err("0-RTT denied");
    assert_eq!(zrtt_err.class, molten_wasm_policy_core::witrpc::model::DenialClass::ZeroRttDenied);

    let ok_client = super::super::channel::RpcClient::new(super::super::channel::Transport::Remote(
        super::super::channel::Remote::new(
            super::support::remote_meta(
                molten_wasm_policy_core::witrpc::ALPN,
                molten_wasm_policy_core::witrpc::STREAM_DISCRIMINATOR,
                false,
            ),
            std::sync::Arc::clone(&dispatcher),
        ),
    ));
    let mut postcard_req = super::support::valid_call_input(&callee, "op-pc", "inv-pc", "dedup-pc", "x");
    postcard_req.codec = molten_wasm_policy_core::witrpc::model::WireCodecKind::Postcard;
    let pc_err = ok_client.call(postcard_req).await.expect_err("postcard denied");
    assert_eq!(pc_err.class, molten_wasm_policy_core::witrpc::model::DenialClass::UnsupportedCodec);
    assert!(dispatcher.transcripts().is_empty(), "denied calls instantiate zero callees");
}

// r[verify molten.component_rpc.wasmtime49_pooled_wit_rpc]
#[tokio::test]
async fn substituted_callee_loose_artifact_undeclared_shape_and_revoked_grant_are_denied() {
    let (dispatcher, callee) = super::support::build_wasmtime_dispatcher();
    let client = super::super::channel::RpcClient::new(super::super::channel::Transport::Remote(
        super::super::channel::Remote::new(
            super::support::remote_meta(
                molten_wasm_policy_core::witrpc::ALPN,
                molten_wasm_policy_core::witrpc::STREAM_DISCRIMINATOR,
                false,
            ),
            std::sync::Arc::clone(&dispatcher),
        ),
    ));

    let mut sub_callee = super::support::valid_call_input(&callee, "op-sub", "inv-sub", "dedup-sub", "sub");
    sub_callee.callee.component_ref = super::support::cref("substituted-malicious-callee");
    assert_eq!(
        client.call(sub_callee).await.expect_err("substituted callee denied").class,
        molten_wasm_policy_core::witrpc::model::DenialClass::TranscriptBindingMismatch
    );

    let mut loose = super::support::valid_call_input(&callee, "op-loose", "inv-loose", "dedup-loose", "loose");
    loose.callee.is_mantle_materialized = false;
    assert_eq!(
        client.call(loose).await.expect_err("loose artifact denied").class,
        molten_wasm_policy_core::witrpc::model::DenialClass::LooseArtifactDenied
    );

    for shape in [
        molten_wasm_policy_core::witrpc::model::CallShape::UndeclaredStream,
        molten_wasm_policy_core::witrpc::model::CallShape::UndeclaredFuture,
        molten_wasm_policy_core::witrpc::model::CallShape::ImplicitCancellation,
    ] {
        let mut req = super::support::valid_call_input(&callee, "op-shape", "inv-shape", "dedup-shape", "s");
        req.method_scope.call_shape = shape;
        assert_eq!(
            client.call(req).await.expect_err("undeclared call shape denied").class,
            molten_wasm_policy_core::witrpc::model::DenialClass::UndeclaredCallShape
        );
    }

    let mut bad_method = super::support::valid_call_input(&callee, "op-meth", "inv-meth", "dedup-meth", "m");
    bad_method.method_scope.method_name = "drop-cluster".to_string();
    assert_eq!(
        client.call(bad_method).await.expect_err("unadmitted method denied").class,
        molten_wasm_policy_core::witrpc::model::DenialClass::UnadmittedMethod
    );
    let mut revoked = super::support::valid_call_input(&callee, "op-rev", "inv-rev", "dedup-rev", "r");
    revoked.authority.is_revoked = true;
    assert_eq!(
        client.call(revoked).await.expect_err("revoked grant denied").class,
        molten_wasm_policy_core::witrpc::model::DenialClass::AuthorityDenied
    );
}

// r[verify molten.component_rpc.wasmtime49_pooled_wit_rpc]
#[tokio::test]
async fn different_retry_dedup_identity_and_altered_resource_delivery_transcripts_are_denied() {
    let (dispatcher, callee) = super::support::build_wasmtime_dispatcher();
    let client = super::super::channel::RpcClient::new(super::super::channel::Transport::Remote(
        super::super::channel::Remote::new(
            super::support::remote_meta(
                molten_wasm_policy_core::witrpc::ALPN,
                molten_wasm_policy_core::witrpc::STREAM_DISCRIMINATOR,
                false,
            ),
            std::sync::Arc::clone(&dispatcher),
        ),
    ));

    let admitted = super::support::valid_call_input(&callee, "op-once", "inv-1", "dedup-1", "payload-1");
    let outcome = client.call(admitted).await.expect("first call admitted");
    let conflicting_replay = super::support::valid_call_input(&callee, "op-once", "inv-2", "dedup-2", "payload-1");
    assert_eq!(
        client.call(conflicting_replay).await.expect_err("conflicting retry/dedup denied").class,
        molten_wasm_policy_core::witrpc::model::DenialClass::RetryPolicyDenied
    );

    let plan_req = molten_wasm_policy_core::witrpc::model::PlanRequest {
        profile_id: outcome.transcript.record.profile_id.clone(),
        transport: outcome.transcript.record.transport.clone(),
        codec: molten_wasm_policy_core::witrpc::model::WireCodecKind::CanonicalPreservesDualIdentity,
        caller: super::support::caller_bundle(),
        callee,
        method_scope: molten_wasm_policy_core::witrpc::model::MethodScope {
            wit_package: "aspen:fabric@1.0.0".to_string(),
            wit_interface: outcome.transcript.record.wit_interface.clone(),
            method_name: outcome.transcript.record.method_name.clone(),
            call_shape: molten_wasm_policy_core::witrpc::model::CallShape::DeclaredUnary,
        },
        admitted_methods: vec!["aspen:fabric@1.0.0/actor.call".to_string()],
        authority: molten_wasm_policy_core::witrpc::model::AuthorityBinding {
            policy_ref: outcome.transcript.record.policy_ref.clone(),
            ucan_token_ref: outcome.transcript.record.authority_ref.clone(),
            holder_signature_ref: super::support::cref("rpc-holder-sig"),
            nonce_ref: super::support::cref("inv-1"),
            is_revoked: false,
            is_expired: false,
        },
        resources: outcome.transcript.record.resources.clone(),
        delivery: outcome.transcript.record.delivery.clone(),
        retry_dedup: outcome.transcript.record.retry_dedup.clone(),
        request_identity: outcome.transcript.record.request_identity.clone(),
        replay_context_ref: outcome.transcript.record.replay_context_ref.clone(),
    };
    let expected_plan = molten_wasm_policy_core::witrpc::planning::admit_call(&plan_req).expect("re-derived plan");

    let mut altered_resource = outcome.transcript.record.clone();
    altered_resource.resources.max_fuel = 99_999_999;
    let mut altered_delivery = outcome.transcript.record.clone();
    altered_delivery.delivery.logical_deadline_ms = 99_999;
    let mut altered_dedup = outcome.transcript.record.clone();
    altered_dedup.retry_dedup.dedup_key_ref = super::support::cref("tampered-dedup");
    for tampered in [&altered_resource, &altered_delivery, &altered_dedup] {
        let tampered_ref = molten_wasm_policy_core::witrpc::transcript::r#ref(tampered);
        let err = molten_wasm_policy_core::witrpc::transcript::validate_replay(
            &molten_wasm_policy_core::witrpc::transcript::ReplayCheck {
                expected_plan: &expected_plan,
                recorded: tampered,
                expected_sequence: outcome.transcript.record.sequence,
                expected_transcript_ref: &tampered_ref,
            },
        )
        .expect_err("altered transcript denied");
        assert_eq!(err.class, molten_wasm_policy_core::witrpc::model::DenialClass::TranscriptBindingMismatch);
    }
}
