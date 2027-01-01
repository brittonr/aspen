//! Paired cold (fresh `endpoint.connect` + full-payload echo-frame) vs warm (steady-state
//! pooled `IrohPeerMesh` `molten/mesh-pool/2` compact ACK) loopback benchmark and receipt test.

// r[verify molten.fabric_transport.pooled_multiplexed_mesh]

#![forbid(unsafe_code)]

const BENCH_SCHEMA: &str = "molten-mesh-pool-v2-benchmark-receipt-v1";
const BENCH_FRAMES: usize = 64;
const WARM_CONCURRENCY: usize = 4;
const PAYLOAD_BYTES: usize = 8_192;
const NON_CLAIM: &str = "same-host-loopback-measurement-not-multi-host-wan-or-durable-commit-qualification";
type BenchResult<T> = core::result::Result<T, String>;
type ClockFn = fn() -> std::time::Instant;
type Mesh = molten_fabric_transport::mesh_shell::IrohPeerMesh;
type PeerTarget = molten_fabric_transport::mesh_shell::PeerTargetAddr;

#[derive(Debug, Clone, serde::Serialize)]
struct ModeMetrics {
    total_us: u64,
    p50_us: u64,
    p99_us: u64,
    throughput_fps_x100: u64,
    handshakes: u64,
    pool_hits: u64,
}

#[derive(Debug, Clone, serde::Serialize)]
struct BenchmarkReceiptBody {
    schema: &'static str,
    profile_id: &'static str,
    warm_alpn: &'static str,
    cold_alpn: &'static str,
    frame_count: u64,
    warm_concurrency: u64,
    payload_bytes: u64,
    cold: ModeMetrics,
    warm_sequential: ModeMetrics,
    warm_multiplexed: ModeMetrics,
    seq_throughput_speedup_x100: u64,
    mux_throughput_speedup_x100: u64,
    p50_latency_ratio_x1000: u64,
    p99_latency_ratio_x1000: u64,
    non_claim: &'static str,
}

fn b3(label: &str) -> String {
    format!("blake3:{}", blake3::hash(label.as_bytes()).to_hex())
}

fn us(d: std::time::Duration) -> BenchResult<u64> {
    Ok(u64::try_from(d.as_micros()).map_err(|x| x.to_string())?.max(1))
}

fn ratio(num: u64, den: u64, scale: u128) -> BenchResult<u64> {
    let n = u128::from(num).checked_mul(scale).ok_or_else(|| "mul".to_owned())?;
    u64::try_from(n.checked_div(u128::from(den.max(1))).ok_or_else(|| "div".to_owned())?).map_err(|x| x.to_string())
}

fn admit_entry(id: iroh::EndpointId, tag: &str) -> molten_fabric_transport::mesh_shell::PeerAdmission {
    let f = |p: &str| b3(&format!("{p}-{tag}"));
    molten_fabric_transport::mesh_shell::PeerAdmission {
        endpoint_id: id,
        authority: molten_fabric_transport::PeerIdentityRefs {
            transport_identity_ref: f("t"),
            membership_ref: Some(f("m")),
            application_principal_ref: Some(f("p")),
            trust_decision_ref: Some(f("r")),
            capability_authority_ref: Some(f("u")),
            bootstrap_policy_ref: None,
        },
    }
}

fn make_pool_config() -> BenchResult<molten_fabric_transport::mesh_shell::PeerPoolConfig> {
    let pe = |issue: molten_fabric_transport::MeshPoolIssue| issue.code().to_owned();
    let cap = molten_fabric_transport::PeerPoolCapacity::new(8).map_err(pe)?;
    let inf = molten_fabric_transport::InflightFrameLimit::new(64).map_err(pe)?;
    let bounds = molten_fabric_transport::MeshPoolBounds {
        capacity: cap,
        stream_budget: molten_fabric_transport::StreamBudget {
            max_bidi_streams: molten_fabric_transport::BidiStreamLimit::new(64).map_err(pe)?,
            max_uni_streams: molten_fabric_transport::UniStreamLimit::new(8).map_err(pe)?,
            max_inflight_frames: inf,
        },
        max_frame_bytes: molten_fabric_transport::MeshFrameBytes::new(65_536).map_err(pe)?,
        idle_timeout_ms: molten_fabric_transport::MeshDurationMs::new(15_000).map_err(pe)?,
        total_timeout_ms: molten_fabric_transport::MeshDurationMs::new(30_000).map_err(pe)?,
    };
    Ok(molten_fabric_transport::mesh_shell::PeerPoolConfig {
        bounds,
        initial_generation: molten_fabric_transport::MeshGeneration::new(1).map_err(pe)?,
        profile_mode: molten_fabric_transport::mesh_shell::ProfileMode::DirectLanStrict,
        max_ingress_connections: cap,
        max_ingress_inflight_ops: inf,
        max_per_peer_inflight_ops: 32,
        connect_timeout: std::time::Duration::from_secs(5),
        io_timeout: std::time::Duration::from_secs(5),
    })
}

fn metrics(samples: &[u64], total_us: u64, handshakes: u64, pool_hits: u64) -> BenchResult<ModeMetrics> {
    let mut s = samples.to_vec();
    s.sort_unstable();
    let p50 = *s.get(s.len().saturating_mul(50).div_ceil(100).saturating_sub(1)).ok_or_else(|| "p50".to_owned())?;
    let p99 = *s.get(s.len().saturating_mul(99).div_ceil(100).saturating_sub(1)).ok_or_else(|| "p99".to_owned())?;
    let count = u64::try_from(samples.len()).map_err(|x| x.to_string())?;
    Ok(ModeMetrics {
        total_us,
        p50_us: p50,
        p99_us: p99,
        throughput_fps_x100: ratio(count, total_us, 100_000_000)?,
        handshakes,
        pool_hits,
    })
}

async fn bind_legacy(seed: u8, alpns: Vec<Vec<u8>>) -> BenchResult<iroh::Endpoint> {
    let addr = std::net::SocketAddr::new(std::net::IpAddr::V4(std::net::Ipv4Addr::LOCALHOST), 0);
    let key = iroh::SecretKey::from_bytes(&[seed; molten_fabric_transport::IROH_SECRET_KEY_BYTES]);
    iroh::Endpoint::builder(iroh::endpoint::presets::Minimal)
        .relay_mode(iroh::RelayMode::Disabled)
        .dns_resolver(molten_fabric_transport::mesh_shell::build_hardened_dns_resolver())
        .portmapper_config(iroh::endpoint::PortmapperConfig::Disabled)
        .clear_ip_transports()
        .bind_addr(addr)
        .map_err(|x| x.to_string())?
        .secret_key(key)
        .alpns(alpns)
        .bind()
        .await
        .map_err(|x| x.to_string())
}

async fn send_bytes(send: &mut iroh::endpoint::SendStream, data: &[u8]) -> BenchResult<()> {
    send.write_all(&u32::try_from(data.len()).map_err(|x| x.to_string())?.to_le_bytes())
        .await
        .map_err(|x| x.to_string())?;
    send.write_all(data).await.map_err(|x| x.to_string())?;
    send.finish().map_err(|x| x.to_string())
}

async fn echo_frame(
    send: &mut iroh::endpoint::SendStream,
    recv: &mut iroh::endpoint::RecvStream,
    out: Option<&[u8]>,
) -> BenchResult<Vec<u8>> {
    if let Some(data) = out {
        send_bytes(send, data).await?;
    }
    let mut lb = [0u8; 4];
    recv.read_exact(&mut lb).await.map_err(|x| x.to_string())?;
    let mut buf = vec![0u8; usize::try_from(u32::from_le_bytes(lb)).map_err(|x| x.to_string())?];
    recv.read_exact(&mut buf).await.map_err(|x| x.to_string())?;
    if out.is_none() {
        send_bytes(send, &buf).await?;
    }
    Ok(buf)
}

async fn run_cold_echo(payload: &[u8], frames: usize, clock: ClockFn) -> BenchResult<ModeMetrics> {
    let alpn = molten_fabric_transport::LEGACY_ECHO_ALPN.as_bytes();
    let (server, client) = (bind_legacy(0xA1, vec![alpn.to_vec()]).await?, bind_legacy(0xA2, Vec::new()).await?);
    let sock = server.bound_sockets().into_iter().next().ok_or_else(|| "no socket".to_owned())?;
    let saddr = iroh::EndpointAddr::from_parts(server.id(), [iroh::TransportAddr::Ip(sock)]);
    let srv_ep = server.clone();
    let srv_task = tokio::spawn(async move {
        for _ in 0..frames {
            let conn = srv_ep.accept().await.ok_or_else(|| "eof".to_owned())?.await.map_err(|x| x.to_string())?;
            let (mut s, mut r) = conn.accept_bi().await.map_err(|x| x.to_string())?;
            let _ = echo_frame(&mut s, &mut r, None).await?;
            conn.closed().await;
        }
        Ok::<(), String>(())
    });
    let mut samples = Vec::with_capacity(frames);
    let t0 = clock();
    for _ in 0..frames {
        let s0 = clock();
        let conn = client.connect(saddr.clone(), alpn).await.map_err(|x| x.to_string())?;
        let (mut s, mut r) = conn.open_bi().await.map_err(|x| x.to_string())?;
        assert_eq!(echo_frame(&mut s, &mut r, Some(payload)).await?, payload, "echo mismatch");
        conn.close(iroh::endpoint::VarInt::from_u32(0), b"done");
        samples.push(us(clock().saturating_duration_since(s0))?);
    }
    let total_us = us(clock().saturating_duration_since(t0))?;
    srv_task.await.map_err(|x| x.to_string())??;
    client.close().await;
    server.close().await;
    metrics(&samples, total_us, u64::try_from(frames).map_err(|x| x.to_string())?, 0)
}

async fn bind_mesh(seed: u8, tag: &str) -> BenchResult<Mesh> {
    let addr = std::net::SocketAddr::new(std::net::IpAddr::V4(std::net::Ipv4Addr::LOCALHOST), 0);
    let key = [seed; molten_fabric_transport::IROH_SECRET_KEY_BYTES];
    let cap =
        molten_fabric_transport::EndpointCapability::from_secret_bytes(key, b3(tag)).map_err(|x| x.to_string())?;
    Mesh::bind(addr, cap, make_pool_config()?, None).await.map_err(|x| x.to_string())
}

async fn send_warm(cli: &Mesh, tgt: &PeerTarget, seq: u64, body: &[u8], clock: ClockFn) -> BenchResult<u64> {
    let s0 = clock();
    let fseq = molten_fabric_transport::MeshFrameSequence::new(seq);
    let tick = molten_fabric_transport::MeshTickMs::new(u64::saturating_add(100, seq));
    let rcpt = cli.send_request(tgt, fseq, body, tick).await.map_err(|x| x.to_string())?;
    let elapsed = us(clock().saturating_duration_since(s0))?;
    assert_eq!(rcpt.verdict.outcome, molten_fabric_transport::DeliveryOutcome::Delivered);
    assert_eq!(rcpt.verdict.boundary, Some(molten_fabric_transport::AckBoundaryClaim::TransportWriteOnly));
    assert_eq!(rcpt.verdict.anomaly, None);
    assert!(rcpt.is_connection_reused);
    Ok(elapsed)
}

async fn run_warm_pooled(payload: &[u8], frames: usize, clock: ClockFn) -> BenchResult<(ModeMetrics, ModeMetrics)> {
    let (server, client) = (bind_mesh(0xB1, "srv").await?, bind_mesh(0xB2, "cli").await?);
    server.admit_peer(admit_entry(client.local_endpoint_id(), "cli")).map_err(|x| x.to_string())?;
    client.admit_peer(admit_entry(server.local_endpoint_id(), "srv")).map_err(|x| x.to_string())?;
    let target = server.explicit_target();
    let ingress = server.spawn_bounded_ingress(molten_fabric_transport::mesh_shell::FaultMode::Normal);
    let fseq0 = molten_fabric_transport::MeshFrameSequence::new(0);
    let t0 = molten_fabric_transport::MeshTickMs::new(1);
    let warm0 = client.send_request(&target, fseq0, payload, t0).await.map_err(|x| x.to_string())?;
    assert_eq!(warm0.verdict.outcome, molten_fabric_transport::DeliveryOutcome::Delivered);
    assert!(!warm0.is_connection_reused);
    let mut seq_samples = Vec::with_capacity(frames);
    let seq_t0 = clock();
    for idx in 1..=frames {
        let seq = u64::try_from(idx).map_err(|x| x.to_string())?;
        seq_samples.push(send_warm(&client, &target, seq, payload, clock).await?);
    }
    let seq_us = us(clock().saturating_duration_since(seq_t0))?;
    let client = std::sync::Arc::new(client);
    let body: std::sync::Arc<[u8]> = std::sync::Arc::from(payload);
    let gate = std::sync::Arc::new(tokio::sync::Semaphore::new(WARM_CONCURRENCY));
    let mut tasks = tokio::task::JoinSet::new();
    let mux_t0 = clock();
    for idx in 1..=frames {
        let permit = std::sync::Arc::clone(&gate).acquire_owned().await.map_err(|x| x.to_string())?;
        let (cli, tgt, fb) = (std::sync::Arc::clone(&client), target.clone(), std::sync::Arc::clone(&body));
        let seq = u64::try_from(frames.saturating_add(idx)).map_err(|x| x.to_string())?;
        tasks.spawn(async move {
            let _p = permit;
            send_warm(&cli, &tgt, seq, &fb, clock).await
        });
    }
    let mut mux_samples = Vec::with_capacity(frames);
    while let Some(res) = tasks.join_next().await {
        mux_samples.push(res.map_err(|x| x.to_string())??);
    }
    let mux_us = us(clock().saturating_duration_since(mux_t0))?;
    let snap = client.snapshot().await.map_err(|x| x.to_string())?;
    let hits = u64::try_from(frames).map_err(|x| x.to_string())?;
    assert_eq!(snap.handshakes_completed, 1);
    assert_eq!(snap.pool_hits, hits.saturating_mul(2));
    assert_eq!(snap.pending_ack_streams, 0);
    ingress.shutdown().await;
    std::sync::Arc::try_unwrap(client).map_err(|_| "shared".to_owned())?.close().await;
    server.close().await;
    Ok((metrics(&seq_samples, seq_us, 1, hits)?, metrics(&mux_samples, mux_us, 1, hits)?))
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn paired_cold_vs_warm_loopback_benchmark_emits_canonical_receipt() -> BenchResult<()> {
    let clock: ClockFn = std::time::Instant::now;
    let payload = vec![0xA5u8; PAYLOAD_BYTES];
    let cold = run_cold_echo(&payload, BENCH_FRAMES, clock).await?;
    let (warm_seq, warm_mux) = run_warm_pooled(&payload, BENCH_FRAMES, clock).await?;
    let frames_u64 = u64::try_from(BENCH_FRAMES).map_err(|x| x.to_string())?;
    let body = BenchmarkReceiptBody {
        schema: BENCH_SCHEMA,
        profile_id: molten_fabric_transport::MESH_POOL_PROFILE_ID,
        warm_alpn: molten_fabric_transport::MESH_POOL_V2_ALPN,
        cold_alpn: molten_fabric_transport::LEGACY_ECHO_ALPN,
        frame_count: frames_u64,
        warm_concurrency: u64::try_from(WARM_CONCURRENCY).map_err(|x| x.to_string())?,
        payload_bytes: u64::try_from(PAYLOAD_BYTES).map_err(|x| x.to_string())?,
        seq_throughput_speedup_x100: ratio(warm_seq.throughput_fps_x100, cold.throughput_fps_x100, 100)?,
        mux_throughput_speedup_x100: ratio(warm_mux.throughput_fps_x100, cold.throughput_fps_x100, 100)?,
        p50_latency_ratio_x1000: ratio(warm_seq.p50_us, cold.p50_us, 1_000)?,
        p99_latency_ratio_x1000: ratio(warm_seq.p99_us, cold.p99_us, 1_000)?,
        cold,
        warm_sequential: warm_seq,
        warm_multiplexed: warm_mux,
        non_claim: NON_CLAIM,
    };
    let encoded = serde_json::to_vec(&body).map_err(|x| x.to_string())?;
    let receipt_ref = format!("blake3:{}", blake3::hash(&encoded).to_hex());
    let rendered = serde_json::to_string_pretty(&body).map_err(|x| x.to_string())?;
    println!("mesh_pool_benchmark_receipt_ref={receipt_ref}\n{rendered}");
    assert!(receipt_ref.starts_with("blake3:"));
    assert_eq!(receipt_ref.len(), 71);
    assert_eq!(body.warm_sequential.handshakes, 1);
    assert_eq!(body.warm_multiplexed.handshakes, 1);
    assert_eq!(body.cold.handshakes, frames_u64);
    assert!(body.mux_throughput_speedup_x100 >= 400);
    assert!(body.p99_latency_ratio_x1000 <= 400);
    Ok(())
}
