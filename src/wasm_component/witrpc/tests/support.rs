//! Test fixtures, Mantle-materialized Wasmtime 49 callee builder, and local/remote channel
//! helpers for `molten-fabric-wit-rpc-v1`.

pub fn cref(seed: &str) -> String {
    molten_preserves_core::identity::ContentRef::of_bytes(seed.as_bytes()).into_string()
}

pub fn canonical_payload(tag: crate::codec::FieldLabel<'_>, body: &str) -> Vec<u8> {
    let val = molten_preserves_core::build::record(tag.as_str(), vec![molten_preserves_core::build::string(body)]);
    molten_preserves_core::writer::encode_canonical(&val)
}

pub fn callee_bytes() -> Vec<u8> {
    super::super::super::tests::support::identity_bytes()
}

pub fn callee_bundle(component_bytes: &[u8]) -> molten_wasm_policy_core::witrpc::model::BundleBinding {
    molten_wasm_policy_core::witrpc::model::BundleBinding {
        component_ref: molten_preserves_core::identity::ContentRef::of_bytes(component_bytes).into_string(),
        wit_ref: molten_wasm_policy_core::fabric::WIT_SOURCE_REF.to_string(),
        mantle_bundle_ref: Some(cref("callee-mantle-bundle")),
        is_mantle_materialized: true,
    }
}

pub fn caller_bundle() -> molten_wasm_policy_core::witrpc::model::BundleBinding {
    molten_wasm_policy_core::witrpc::model::BundleBinding {
        component_ref: cref("caller-mantle-component"),
        wit_ref: molten_wasm_policy_core::fabric::WIT_SOURCE_REF.to_string(),
        mantle_bundle_ref: Some(cref("caller-mantle-bundle")),
        is_mantle_materialized: true,
    }
}

pub fn build_wasmtime_dispatcher() -> (
    std::sync::Arc<super::super::dispatcher::Router>,
    molten_wasm_policy_core::witrpc::model::BundleBinding,
) {
    let profile = super::super::super::fabric::profile::supported().expect("fabric profile");
    let bytes = callee_bytes();
    let callee = callee_bundle(&bytes);
    let handler = std::sync::Arc::new(
        super::super::callee::WasmtimeHandler::build(&profile, &bytes).expect("wasmtime callee handler"),
    );
    let dispatcher = std::sync::Arc::new(
        super::super::dispatcher::Router::new(super::super::dispatcher::Config {
            hosted_callee: callee.clone(),
            admitted_methods: vec!["aspen:fabric@1.0.0/actor.call".to_string()],
            max_concurrent_streams: 16,
            handler,
        })
        .expect("dispatcher"),
    );
    (dispatcher, callee)
}

pub fn remote_meta(
    alpn: &str,
    discriminator: [u8; 4],
    is_zero_rtt: bool,
) -> super::super::channel::RemoteConnectionMeta {
    super::super::channel::RemoteConnectionMeta {
        pool_key: super::super::framing::PooledAlpnKey {
            endpoint_id: "node-beta".to_string(),
            alpn: alpn.to_string(),
            generation: 5,
        },
        stream_discriminator: discriminator,
        caller_endpoint_id: "node-alpha".to_string(),
        session_ref: cref("quic-session-5"),
        is_zero_rtt,
    }
}

pub struct CallSpec<'a> {
    pub op_id: &'a str,
    pub inv_id: &'a str,
    pub dedup_seed: &'a str,
    pub body: &'a str,
}

pub fn valid_call_input(
    callee: &molten_wasm_policy_core::witrpc::model::BundleBinding,
    spec: CallSpec<'_>,
) -> super::super::dispatcher::RpcCallInput {
    let preserves_bytes = canonical_payload(crate::codec::FieldLabel("rpc-req"), spec.body);
    let wit_wire_bytes = format!("wit-wire:{}", spec.body).into_bytes();
    debug_assert!(!preserves_bytes.is_empty());
    debug_assert!(!wit_wire_bytes.is_empty());
    super::super::dispatcher::RpcCallInput {
        profile_id: molten_wasm_policy_core::witrpc::PROFILE_ID.to_string(),
        codec: molten_wasm_policy_core::witrpc::model::WireCodecKind::CanonicalPreservesDualIdentity,
        caller: caller_bundle(),
        callee: callee.clone(),
        method_scope: molten_wasm_policy_core::witrpc::model::MethodScope {
            wit_package: "aspen:fabric@1.0.0".to_string(),
            wit_interface: "actor".to_string(),
            method_name: "call".to_string(),
            call_shape: molten_wasm_policy_core::witrpc::model::CallShape::DeclaredUnary,
        },
        authority: molten_wasm_policy_core::witrpc::model::AuthorityBinding {
            policy_ref: cref("rpc-policy"),
            ucan_token_ref: cref("rpc-ucan"),
            holder_signature_ref: cref("rpc-holder-sig"),
            nonce_ref: cref(spec.inv_id),
            is_revoked: false,
            is_expired: false,
        },
        resources: molten_wasm_policy_core::witrpc::model::ResourceBinding {
            resource_ref: cref("rpc-resources"),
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
            operation_id: spec.op_id.to_string(),
            invocation_id: spec.inv_id.to_string(),
            dedup_key_ref: cref(spec.dedup_seed),
            max_automatic_retries: 0,
        },
        replay_context_ref: cref("rpc-replay-ctx"),
        wit_wire_bytes,
        preserves_bytes,
    }
}
