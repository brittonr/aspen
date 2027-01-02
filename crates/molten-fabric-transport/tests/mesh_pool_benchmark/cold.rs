//! Cold fresh-connection legacy echo benchmark helper for `mesh_pool_benchmark`.

async fn bind_legacy(seed: u8, alpns: Vec<Vec<u8>>) -> super::BenchResult<iroh::Endpoint> {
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

async fn send_bytes(send: &mut iroh::endpoint::SendStream, data: &[u8]) -> super::BenchResult<()> {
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
) -> super::BenchResult<Vec<u8>> {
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

async fn serve_one_echo(ep: &iroh::Endpoint) -> super::BenchResult<()> {
    let conn = ep.accept().await.ok_or_else(|| "eof".to_owned())?.await.map_err(|x| x.to_string())?;
    let (mut s, mut r) = conn.accept_bi().await.map_err(|x| x.to_string())?;
    let _ = echo_frame(&mut s, &mut r, None).await?;
    conn.closed().await;
    Ok(())
}

async fn send_one_echo(
    client: &iroh::Endpoint,
    saddr: iroh::EndpointAddr,
    alpn: &[u8],
    payload: &[u8],
) -> super::BenchResult<()> {
    let conn = client.connect(saddr, alpn).await.map_err(|x| x.to_string())?;
    let (mut s, mut r) = conn.open_bi().await.map_err(|x| x.to_string())?;
    assert_eq!(echo_frame(&mut s, &mut r, Some(payload)).await?, payload, "echo mismatch");
    conn.close(iroh::endpoint::VarInt::from_u32(0), b"done");
    Ok(())
}

pub(super) async fn run_echo(
    payload: &[u8],
    frames: usize,
    clock: super::ClockFn,
) -> super::BenchResult<super::ModeMetrics> {
    let alpn = molten_fabric_transport::LEGACY_ECHO_ALPN.as_bytes();
    let (server, client) = (bind_legacy(0xA1, vec![alpn.to_vec()]).await?, bind_legacy(0xA2, Vec::new()).await?);
    let sock = server.bound_sockets().into_iter().next().ok_or_else(|| "no socket".to_owned())?;
    let saddr = iroh::EndpointAddr::from_parts(server.id(), [iroh::TransportAddr::Ip(sock)]);
    let srv_ep = server.clone();
    let srv_task = tokio::spawn(async move {
        for _ in 0..frames {
            serve_one_echo(&srv_ep).await?;
        }
        Ok::<(), String>(())
    });
    let mut samples = Vec::with_capacity(frames);
    let t0 = clock();
    for _ in 0..frames {
        let s0 = clock();
        send_one_echo(&client, saddr.clone(), alpn, payload).await?;
        samples.push(super::us(clock().saturating_duration_since(s0))?);
    }
    let total_us = super::us(clock().saturating_duration_since(t0))?;
    srv_task.await.map_err(|x| x.to_string())??;
    client.close().await;
    server.close().await;
    debug_assert_eq!(samples.len(), frames);
    debug_assert!(total_us > 0);
    metrics(MetricsInput {
        samples: &samples,
        total_us,
        handshakes: u64::try_from(frames).map_err(|x| x.to_string())?,
        pool_hits: 0,
    })
}

pub(super) struct ScaledRatio {
    pub(super) numerator: u64,
    pub(super) denominator: u64,
    pub(super) scale: u128,
}

pub(super) fn ratio(spec: ScaledRatio) -> super::BenchResult<u64> {
    let n = u128::from(spec.numerator).checked_mul(spec.scale).ok_or_else(|| "mul".to_owned())?;
    u64::try_from(n.checked_div(u128::from(spec.denominator.max(1))).ok_or_else(|| "div".to_owned())?)
        .map_err(|x| x.to_string())
}

pub(super) struct MetricsInput<'a> {
    pub(super) samples: &'a [u64],
    pub(super) total_us: u64,
    pub(super) handshakes: u64,
    pub(super) pool_hits: u64,
}

pub(super) fn metrics(input: MetricsInput<'_>) -> super::BenchResult<super::ModeMetrics> {
    let mut s = input.samples.to_vec();
    s.sort_unstable();
    let p50 = *s.get(s.len().saturating_mul(50).div_ceil(100).saturating_sub(1)).ok_or_else(|| "p50".to_owned())?;
    let p99 = *s.get(s.len().saturating_mul(99).div_ceil(100).saturating_sub(1)).ok_or_else(|| "p99".to_owned())?;
    let count = u64::try_from(input.samples.len()).map_err(|x| x.to_string())?;
    Ok(super::ModeMetrics {
        total_us: input.total_us,
        p50_us: p50,
        p99_us: p99,
        throughput_fps_x100: ratio(ScaledRatio {
            numerator: count,
            denominator: input.total_us,
            scale: 100_000_000,
        })?,
        handshakes: input.handshakes,
        pool_hits: input.pool_hits,
    })
}
