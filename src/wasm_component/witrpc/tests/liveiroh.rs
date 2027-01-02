//! Live cross-node Iroh QUIC concurrent calls and cross-ALPN / substituted-callee planted negative
//! controls for `molten-fabric-wit-rpc-v1`.
// r[verify molten.component_rpc.wasmtime49_pooled_wit_rpc]

async fn bind_loopback_iroh_endpoint(seed: u8, alpns: Vec<Vec<u8>>) -> iroh::Endpoint {
    let addr = std::net::SocketAddr::new(std::net::IpAddr::V4(std::net::Ipv4Addr::LOCALHOST), 0);
    let key = iroh::SecretKey::from_bytes(&[seed; molten_fabric_transport::IROH_SECRET_KEY_BYTES]);
    iroh::Endpoint::builder(iroh::endpoint::presets::Minimal)
        .relay_mode(iroh::RelayMode::Disabled)
        .dns_resolver(molten_fabric_transport::mesh_shell::build_hardened_dns_resolver())
        .portmapper_config(iroh::endpoint::PortmapperConfig::Disabled)
        .clear_ip_transports()
        .bind_addr(addr)
        .expect("bind loopback addr")
        .secret_key(key)
        .alpns(alpns)
        .bind()
        .await
        .expect("iroh endpoint bind")
}

fn to_wire_frame(input: super::super::dispatcher::RpcCallInput) -> super::super::framing::WireRequestFrame {
    let req_id = super::super::framing::measure_dual_identity(
        &input.wit_wire_bytes,
        &input.preserves_bytes,
        input.resources.max_request_bytes,
    )
    .expect("dual id");
    debug_assert!(!req_id.preserves_ref.is_empty());
    debug_assert!(!req_id.wit_wire_digest_ref.is_empty());
    super::super::framing::WireRequestFrame {
        profile_id: input.profile_id,
        codec: input.codec,
        caller: input.caller,
        callee: input.callee,
        method_scope: input.method_scope,
        authority: input.authority,
        resources: input.resources,
        delivery: input.delivery,
        retry_dedup: input.retry_dedup,
        request_identity: req_id,
        replay_context_ref: input.replay_context_ref,
        wit_wire_bytes: input.wit_wire_bytes,
        preserves_bytes: input.preserves_bytes,
    }
}

async fn send_over_iroh_bi(
    conn: &iroh::endpoint::Connection,
    frame: &super::super::framing::WireRequestFrame,
    discriminator: [u8; 4],
) -> super::super::framing::WireResponseFrame {
    let encoded = super::super::framing::encode_request_frame(frame, discriminator).expect("encode request");
    let (mut send, mut recv) = conn.open_bi().await.expect("open QUIC bi stream");
    super::super::framing::write_framed_bytes(&mut send, &encoded).await.expect("write framed req");
    send.finish().expect("finish send stream");
    let raw_resp = super::super::framing::read_framed_bytes(&mut recv).await.expect("read framed resp");
    super::super::framing::decode_response_frame(&raw_resp).expect("decode resp frame")
}

fn spawn_rpc_server(
    srv_ep: iroh::Endpoint,
    router: std::sync::Arc<super::super::dispatcher::Router>,
    client_ep_id: String,
) -> tokio::task::JoinHandle<()> {
    let server_ep_id = srv_ep.id().to_string();
    tokio::spawn(async move {
        let mut rejected_cross_alpn = 0_u32;
        let conn = loop {
            let incoming = srv_ep.accept().await.expect("incoming connection");
            match incoming.await {
                Ok(c) => break c,
                Err(_) => rejected_cross_alpn = rejected_cross_alpn.saturating_add(1),
            }
        };
        assert_eq!(rejected_cross_alpn, 1, "server must reject cross-ALPN handshake");
        debug_assert!(!server_ep_id.is_empty());
        let mut bi_tasks = tokio::task::JoinSet::new();
        for _ in 0..5 {
            let Ok((send, recv)) = conn.accept_bi().await else {
                break;
            };
            let router_ref = std::sync::Arc::clone(&router);
            let meta = super::super::channel::RemoteConnectionMeta {
                pool_key: super::super::framing::PooledAlpnKey {
                    endpoint_id: server_ep_id.clone(),
                    alpn: molten_wasm_policy_core::witrpc::ALPN.to_string(),
                    generation: 1,
                },
                stream_discriminator: molten_wasm_policy_core::witrpc::STREAM_DISCRIMINATOR,
                caller_endpoint_id: client_ep_id.clone(),
                session_ref: super::support::cref("live-iroh-session-1"),
                is_zero_rtt: false,
            };
            bi_tasks.spawn(async move {
                let mut stream = tokio::io::join(recv, send);
                super::super::channel::serve_framed_stream(&mut stream, &meta, router_ref.as_ref())
                    .await
                    .expect("serve framed witrpc stream");
            });
        }
        while let Some(done) = bi_tasks.join_next().await {
            done.expect("witrpc bi-stream handler task completed cleanly");
        }
    })
}

async fn run_admitted_iroh_call(
    conn: iroh::endpoint::Connection,
    callee: molten_wasm_policy_core::witrpc::model::BundleBinding,
    idx: u32,
) {
    let input = super::support::valid_call_input(&callee, super::support::CallSpec {
        op_id: &format!("iroh-op-{idx}"),
        inv_id: &format!("iroh-inv-{idx}"),
        dedup_seed: &format!("iroh-dedup-{idx}"),
        body: &format!("iroh-payload-{idx}"),
    });
    let expected_preserves = input.preserves_bytes.clone();
    let frame = to_wire_frame(input);
    let resp = send_over_iroh_bi(&conn, &frame, molten_wasm_policy_core::witrpc::STREAM_DISCRIMINATOR).await;
    match resp {
        super::super::framing::WireResponseFrame::Admitted {
            preserves_bytes,
            transcript,
            transcript_ref,
            ..
        } => {
            assert_eq!(preserves_bytes, expected_preserves);
            assert_eq!(molten_wasm_policy_core::witrpc::transcript::r#ref(&transcript), transcript_ref);
            assert!(matches!(
                transcript.transport,
                molten_wasm_policy_core::witrpc::model::TransportProvenance::RemoteQuic { is_zero_rtt: false, .. }
            ));
        }
        super::super::framing::WireResponseFrame::Denied { class, detail, .. } => {
            assert_eq!(class.as_str(), "admitted", "unexpected denial: {detail}");
        }
    }
}

#[tokio::test]
async fn live_cross_node_iroh_concurrent_rpc_and_cross_alpn_denial() {
    let rpc_alpn = molten_wasm_policy_core::witrpc::ALPN.as_bytes().to_vec();
    let mesh_alpn = molten_wasm_policy_core::witrpc::MESH_POOL_ALPN.as_bytes().to_vec();

    let server_ep = bind_loopback_iroh_endpoint(0xc4, vec![rpc_alpn.clone()]).await;
    let client_ep = bind_loopback_iroh_endpoint(0xc5, Vec::new()).await;
    let sock = server_ep.bound_sockets().into_iter().next().expect("bound loopback socket");
    let server_addr = iroh::EndpointAddr::from_parts(server_ep.id(), [iroh::TransportAddr::Ip(sock)]);
    let (dispatcher, callee) = super::support::build_wasmtime_dispatcher();
    let server_task =
        spawn_rpc_server(server_ep.clone(), std::sync::Arc::clone(&dispatcher), client_ep.id().to_string());

    // Planted negative 1: dialing with `molten/mesh-pool/2` ALPN fails closed at QUIC/TLS handshake.
    let cross_alpn_err =
        tokio::time::timeout(std::time::Duration::from_secs(3), client_ep.connect(server_addr.clone(), &mesh_alpn))
            .await
            .expect("cross-ALPN connect should fail promptly")
            .expect_err("cross-ALPN dial with mesh-pool/2 must be rejected by ALPN negotiation");
    let err_text = cross_alpn_err.to_string().to_ascii_lowercase();
    assert!(
        ["protocol", "handshake", "alpn"].iter().any(|needle| err_text.contains(needle)),
        "expected ALPN/handshake refusal, got: {err_text}"
    );

    // Positive: 4 concurrent multiplexed unary calls over 1-RTT `molten/fabric-wit-rpc/1` QUIC.
    let conn = client_ep.connect(server_addr, &rpc_alpn).await.expect("1-RTT fabric-wit-rpc connect");
    let mut join_set = tokio::task::JoinSet::new();
    for idx in 0_u32..4 {
        join_set.spawn(run_admitted_iroh_call(conn.clone(), callee.clone(), idx));
    }
    while let Some(res) = join_set.join_next().await {
        res.expect("concurrent Iroh WIT-RPC call succeeded");
    }

    // Planted negative 2: substituted callee ref over live Iroh QUIC denied fail-closed.
    let mut sub_input = super::support::valid_call_input(&callee, super::support::CallSpec {
        op_id: "iroh-sub",
        inv_id: "inv-sub",
        dedup_seed: "dedup-sub",
        body: "evil",
    });
    sub_input.callee.component_ref = super::support::cref("substituted-callee-over-iroh");
    let denied_resp =
        send_over_iroh_bi(&conn, &to_wire_frame(sub_input), molten_wasm_policy_core::witrpc::STREAM_DISCRIMINATOR)
            .await;
    assert!(matches!(denied_resp, super::super::framing::WireResponseFrame::Denied {
        class: molten_wasm_policy_core::witrpc::model::DenialClass::TranscriptBindingMismatch,
        ..
    }));
    assert_eq!(dispatcher.transcripts().len(), 4);

    conn.close(0_u32.into(), b"done");
    server_task.await.expect("witrpc server task completed cleanly");
    client_ep.close().await;
    server_ep.close().await;
}
