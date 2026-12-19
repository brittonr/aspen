//! Execution logic for the standalone `aspen-vault` CLI binary.

use std::io::Read;

use base64::Engine;

/// Parse process arguments and run the selected `aspen-vault` subcommand.
#[must_use]
pub fn run_entrypoint() -> std::process::ExitCode {
    let args = <super::spec::RootArgs as clap::Parser>::parse();
    match run_command(args.command) {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("error: {message}");
            std::process::ExitCode::FAILURE
        }
    }
}

/// Execute a parsed [`super::spec::VaultSubcommand`] on a Tokio multi-threaded runtime.
///
/// # Errors
/// Returns a human-readable diagnostic if runtime construction, I/O, validation, or server
/// communication fails.
pub fn run_command(command: super::spec::VaultSubcommand) -> core::result::Result<(), String> {
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .map_err(|err| format!("cannot initialize async runtime: {err}"))?;
    runtime.block_on(run_async(command))
}

async fn run_async(command: super::spec::VaultSubcommand) -> core::result::Result<(), String> {
    match command {
        super::spec::VaultSubcommand::Serve(opts) => serve(*opts).await,
        super::spec::VaultSubcommand::SplitKek {
            kek_file,
            threshold,
            shares,
            out_dir,
        } => split_kek(&kek_file, threshold, shares, &out_dir),
        super::spec::VaultSubcommand::Put {
            id,
            file,
            machines,
            units,
            allow_offline_cache,
            max_lease_secs,
            server,
        } => {
            put_secret(PutArgs {
                id,
                file,
                machines,
                units,
                allow_offline_cache,
                max_lease_secs,
                server,
            })
            .await
        }
        super::spec::VaultSubcommand::List { server, json } => list_secrets(&server, json).await,
        super::spec::VaultSubcommand::Rotate { id, file, server } => rotate_secret(&id, &file, &server).await,
        super::spec::VaultSubcommand::LeaseIssue {
            id,
            machine,
            unit,
            ttl_secs,
            server,
            json,
        } => lease_issue(&id, &machine, &unit, ttl_secs, &server, json).await,
        super::spec::VaultSubcommand::RotateDue {
            max_age_secs,
            rekey_only,
            dry_run,
            server,
            json,
        } => rotate_due(max_age_secs, rekey_only, dry_run, &server, json).await,
        super::spec::VaultSubcommand::RevokeMachine {
            machine,
            reason,
            server,
        } => revoke_machine(&machine, reason.as_deref(), &server).await,
        super::spec::VaultSubcommand::RestoreMachine { machine, server } => restore_machine(&machine, &server).await,
        super::spec::VaultSubcommand::Audit { limit, server, json } => audit_log(limit, &server, json).await,
    }
}

struct PutArgs {
    id: String,
    file: std::path::PathBuf,
    machines: Vec<String>,
    units: Vec<String>,
    allow_offline_cache: bool,
    max_lease_secs: Option<u64>,
    server: String,
}

fn split_kek(
    kek_file: &std::path::Path,
    threshold: u8,
    shares: u8,
    out_dir: &std::path::Path,
) -> core::result::Result<(), String> {
    let kek = crate::load_kek_file(kek_file)?;
    let summary = crate::write_kek_shares_dir(&kek, threshold, shares, out_dir)?;
    drop(kek);
    println!("{}", serde_json::to_string_pretty(&summary).map_err(|err| err.to_string())?);
    Ok(())
}

async fn serve(args: super::spec::ServeOptions) -> core::result::Result<(), String> {
    let (resolved_node_id, peer_endpoints) =
        resolve_cluster_peers(args.node_id.as_deref(), &args.replication_peers, args.replication_policy.as_deref())?;

    let loaded_peer_map = match (args.iroh_key_file.as_deref(), args.peer_map.as_deref()) {
        (Some(_), Some(peer_path)) => Some(std::sync::Arc::new(crate::VaultPeerMap::load_json_file(peer_path)?)),
        (Some(_), None) => Some(std::sync::Arc::new(crate::VaultPeerMap::new())),
        (None, Some(_)) => return Err(String::from("--peer-map requires --iroh-key-file")),
        (None, None) => None,
    };

    let loaded_iroh_key = match args.iroh_key_file.as_deref() {
        Some(key_path) => Some(crate::load_iroh_secret_key(key_path)?),
        None => None,
    };

    let (kek, loaded_local_share) = resolve_serve_kek(&args, &resolved_node_id, &peer_endpoints).await?;
    let mut opened_store = crate::VaultStore::open_with_kek_and_node_id(&args.state_dir, kek, &resolved_node_id)?;
    if let Some(ref node_key) = loaded_iroh_key {
        opened_store = opened_store.with_node_signing_key(node_key.clone());
    }
    let store = std::sync::Arc::new(opened_store);

    let mut service =
        crate::VaultAuthorityService::new(std::sync::Arc::clone(&store)).with_replica_endpoints(&peer_endpoints);
    if let Some(policy_path) = args.uki_policy.as_deref() {
        let policy = crate::load_uki_policy_file(policy_path)?;
        service = service.with_uki_policy(policy);
    }

    if let Some(local_share) = loaded_local_share {
        let mut allowlist = std::collections::BTreeSet::new();
        for peer in &peer_endpoints {
            allowlist.insert(peer.machine().to_owned());
        }
        let mut unseal_cfg = crate::UnsealPeerConfig::new(local_share, allowlist)?;
        if let Some(ref raw_pubkey) = args.boot_attestation_pubkey {
            let pubkey = raw_pubkey
                .parse::<::iroh::PublicKey>()
                .map_err(|err| format!("invalid --boot-attestation-pubkey `{raw_pubkey}`: {err}"))?;
            unseal_cfg = unseal_cfg.with_boot_attestation_authority(pubkey);
        }
        if let Some(min_gen) = args.min_generation {
            unseal_cfg = unseal_cfg.with_min_generation(min_gen);
        }
        service = service.with_unseal_config(unseal_cfg);
    }

    let (repl_shutdown_tx, mut repl_shutdown_rx) = tokio::sync::watch::channel(false);
    let repl_task = if peer_endpoints.is_empty() {
        None
    } else {
        let (repl_tx, mut repl_rx) = tokio::sync::mpsc::unbounded_channel();
        service = service.with_replication_sender(repl_tx);
        let worker_store = std::sync::Arc::clone(&store);
        let worker_peers = peer_endpoints.clone();
        let worker_iroh_client = match args.iroh_key_file.as_deref() {
            Some(key_path) => {
                let key = crate::load_iroh_secret_key(key_path)?;
                Some(crate::VaultIrohClient::bind(key).await?)
            }
            None => None,
        };
        // Initial best-effort catch-up on startup before serving live traffic.
        let _ = crate::catch_up_store_from_peers(&worker_store, &worker_peers, worker_iroh_client.as_ref()).await;
        Some(tokio::spawn(async move {
            let mut sync_tick = tokio::time::interval(std::time::Duration::from_secs(30));
            sync_tick.tick().await;
            loop {
                tokio::select! {
                    changed = repl_shutdown_rx.changed() => {
                        if changed.is_err() || *repl_shutdown_rx.borrow() {
                            break;
                        }
                    }
                    maybe_entry = repl_rx.recv() => {
                        let Some(entry) = maybe_entry else {
                            break;
                        };
                        let _report = crate::replicate_entry_to_peers(
                            &entry,
                            &worker_peers,
                            worker_iroh_client.as_ref(),
                        )
                        .await;
                    }
                    _ = sync_tick.tick() => {
                        let _ = crate::catch_up_store_from_peers(
                            &worker_store,
                            &worker_peers,
                            worker_iroh_client.as_ref(),
                        )
                        .await;
                    }
                }
            }
            if let Some(client) = worker_iroh_client {
                client.close().await;
            }
        }))
    };

    let http_server = crate::VaultHttpServer::bind(args.listen, service.clone()).await?;
    println!("aspen vault HTTP listening on http://{}", http_server.local_addr());

    let iroh_server = if let Some(key_path) = args.iroh_key_file.as_deref() {
        let secret_key = crate::load_iroh_secret_key(key_path)?;
        let peers = loaded_peer_map.unwrap_or_else(|| std::sync::Arc::new(crate::VaultPeerMap::new()));
        let server = crate::VaultIrohServer::bind(args.iroh_listen, secret_key, peers, service).await?;
        println!("aspen vault Iroh (/onix/secrets/1, /onix/vault/1) listening endpoint_id={}", server.endpoint_id());
        Some(server)
    } else {
        None
    };

    tokio::signal::ctrl_c().await.map_err(|err| format!("failed waiting for shutdown signal: {err}"))?;
    let _ = repl_shutdown_tx.send(true);
    if let Some(task) = repl_task {
        drop(task.await);
    }
    http_server.shutdown().await;
    if let Some(iroh) = iroh_server {
        iroh.shutdown().await;
    }
    Ok(())
}

async fn resolve_serve_kek(
    args: &super::spec::ServeOptions,
    node_id: &str,
    peer_endpoints: &[crate::VaultPeerEndpoint],
) -> core::result::Result<(molten_vault_core::ClusterKek, Option<molten_vault_core::KekShare>), String> {
    let optional_local_share = match args.local_kek_share.as_deref() {
        Some(path) if args.kek_peer_quorum.is_none() => Some(crate::load_kek_share_file(path)?),
        _ => None,
    };
    match (args.kek_file.as_deref(), args.kek_shares.as_deref(), args.kek_peer_quorum) {
        (Some(kek_path), None, None) => Ok((crate::load_kek_file(kek_path)?, optional_local_share)),
        (None, Some(share_paths), None) => Ok((crate::load_kek_from_shares(share_paths)?, optional_local_share)),
        (None, None, Some(quorum_k)) => {
            let local_share_path = args
                .local_kek_share
                .as_deref()
                .ok_or_else(|| String::from("--kek-peer-quorum requires --local-kek-share"))?;
            let iroh_client = match args.iroh_key_file.as_deref() {
                Some(key_path) => {
                    let key = crate::load_iroh_secret_key(key_path)?;
                    Some(crate::VaultIrohClient::bind(key).await?)
                }
                None => None,
            };
            let boot_attestation = match args.boot_attestation_file.as_deref() {
                Some(path) => Some(crate::load_boot_attestation_file(path)?),
                None => None,
            };
            let unsealed = crate::unseal_kek_from_peers(&crate::UnsealFromPeersInput {
                local_share_path,
                quorum_k,
                requester_machine: node_id,
                boot_attestation: boot_attestation.as_ref(),
                peers: peer_endpoints,
                iroh_client: iroh_client.as_ref(),
            })
            .await;
            if let Some(client) = iroh_client {
                client.close().await;
            }
            let unsealed = unsealed?;
            println!(
                "aspen vault autonomously unsealed in zeroized RAM ({}-of-{} quorum from {} peer(s), commitment=blake3:{})",
                quorum_k,
                unsealed.local_share.total_n,
                unsealed.provider_nodes.len(),
                unsealed.commitment_blake3
            );
            Ok((unsealed.kek, Some(unsealed.local_share)))
        }
        _ => Err(String::from("exactly one of --kek-file, --kek-shares, or --kek-peer-quorum is required")),
    }
}

fn resolve_cluster_peers(
    cli_node_id: Option<&str>,
    cli_peers: &[String],
    policy_path: Option<&std::path::Path>,
) -> core::result::Result<(String, Vec<crate::VaultPeerEndpoint>), String> {
    let mut node_id = cli_node_id.map(ToOwned::to_owned);
    let mut endpoints = Vec::new();

    if let Some(path) = policy_path {
        let policy = crate::load_replication_policy_file(path)?;
        if node_id.is_none() {
            node_id = policy.node_id;
        }
        for peer in policy.peers.into_iter().chain(policy.replication_peers) {
            if let (Some(eid), Some(lan_ip)) = (peer.endpoint_id.as_deref(), peer.lan_ipv4.as_deref()) {
                let port = peer.vault_port.unwrap_or(8444);
                let spec = format!("{}=iroh://{eid}@{lan_ip}:{port}", peer.host);
                endpoints.push(crate::VaultPeerEndpoint::parse(&spec)?);
            } else if let Some(http_url) = peer.http_url.as_deref() {
                let spec = format!("{}={http_url}", peer.host);
                endpoints.push(crate::VaultPeerEndpoint::parse(&spec)?);
            }
        }
    }

    for raw in cli_peers {
        endpoints.push(crate::VaultPeerEndpoint::parse(raw)?);
    }

    let resolved_node = node_id.unwrap_or_else(|| String::from("local-vault"));
    molten_vault_core::validate_slug("node_id", &resolved_node)
        .map_err(|err| format!("invalid --node-id `{resolved_node}`: {err}"))?;
    Ok((resolved_node, endpoints))
}

async fn put_secret(args: PutArgs) -> core::result::Result<(), String> {
    let id =
        molten_vault_core::SecretId::parse(&args.id).map_err(|err| format!("invalid --id `{}`: {err}", args.id))?;
    let acl = molten_vault_core::SecretAcl {
        allowed_machines: args.machines.into_iter().collect(),
        allowed_units: args.units.into_iter().collect(),
        max_lease_secs: args.max_lease_secs.unwrap_or(molten_vault_core::DEFAULT_LEASE_SECS),
        allow_offline_cache: args.allow_offline_cache,
    };
    acl.validate(&id.scope).map_err(|err| format!("invalid ACL: {err}"))?;

    let mut plaintext_b64 = read_secret_file_b64(&args.file)?;
    let body = serde_json::json!({
        "id": id,
        "plaintext_b64": plaintext_b64,
        "acl": acl,
    });
    zeroize::Zeroize::zeroize(&mut plaintext_b64);

    let client = crate::VaultHttpClient::new(&args.server)?;
    let reply = client.post_json("/v1/secrets/put", &body).await?;
    ensure_ok(&reply)?;
    println!("{}", serde_json::to_string_pretty(&reply.body).map_err(|err| err.to_string())?);
    Ok(())
}

async fn rotate_secret(raw_id: &str, file: &std::path::Path, server: &str) -> core::result::Result<(), String> {
    let id = molten_vault_core::SecretId::parse(raw_id).map_err(|err| format!("invalid --id `{raw_id}`: {err}"))?;
    let mut plaintext_b64 = read_secret_file_b64(file)?;
    let body = serde_json::json!({
        "id": id,
        "plaintext_b64": plaintext_b64,
    });
    zeroize::Zeroize::zeroize(&mut plaintext_b64);

    let client = crate::VaultHttpClient::new(server)?;
    let reply = client.post_json("/v1/secrets/rotate", &body).await?;
    ensure_ok(&reply)?;
    println!("{}", serde_json::to_string_pretty(&reply.body).map_err(|err| err.to_string())?);
    Ok(())
}

async fn lease_issue(
    raw_id: &str,
    machine: &str,
    unit: &str,
    ttl_secs: Option<u64>,
    server: &str,
    is_json: bool,
) -> core::result::Result<(), String> {
    let id = molten_vault_core::SecretId::parse(raw_id).map_err(|err| format!("invalid --id `{raw_id}`: {err}"))?;
    molten_vault_core::validate_slug("machine", machine).map_err(|err| format!("invalid --machine: {err}"))?;
    molten_vault_core::validate_unit_name(unit).map_err(|err| format!("invalid --unit: {err}"))?;

    let mut body = serde_json::json!({
        "id": id,
        "machine": machine,
        "unit": unit,
    });
    if let Some(ttl) = ttl_secs
        && let Some(obj) = body.as_object_mut()
    {
        obj.insert(String::from("ttl_secs"), serde_json::json!(ttl));
    }

    let client = crate::VaultHttpClient::new(server)?;
    let reply = client.post_json("/v1/secrets/lease-issue", &body).await?;
    ensure_ok(&reply)?;
    if is_json {
        println!("{}", serde_json::to_string_pretty(&reply.body).map_err(|err| err.to_string())?);
        return Ok(());
    }
    let lease_id = reply.body["lease"]["lease_id"].as_str().unwrap_or("");
    let expires_ms = reply.body["lease"]["expires_ms"].as_u64().unwrap_or(0);
    println!("issued lease_id={lease_id} expires_ms={expires_ms}");
    Ok(())
}

async fn rotate_due(
    max_age_secs: Option<u64>,
    rekey_only: bool,
    dry_run: bool,
    server: &str,
    is_json: bool,
) -> core::result::Result<(), String> {
    let mut body = serde_json::json!({
        "rekey_only": rekey_only,
        "dry_run": dry_run,
    });
    if let Some(secs) = max_age_secs
        && let Some(obj) = body.as_object_mut()
    {
        obj.insert(String::from("max_age_secs"), serde_json::json!(secs));
    }

    let client = crate::VaultHttpClient::new(server)?;
    let reply = client.post_json("/v1/secrets/rotate-due", &body).await?;
    ensure_ok(&reply)?;
    if is_json {
        println!("{}", serde_json::to_string_pretty(&reply.body).map_err(|err| err.to_string())?);
        return Ok(());
    }
    let due_count = reply.body["due_count"].as_u64().unwrap_or(0);
    let rotated_count = reply.body["rotated_count"].as_u64().unwrap_or(0);
    println!("rotate-due dry_run={dry_run} due={due_count} rotated={rotated_count}");
    Ok(())
}

async fn list_secrets(server: &str, is_json: bool) -> core::result::Result<(), String> {
    let client = crate::VaultHttpClient::new(server)?;
    let reply = client.get_json("/v1/secrets/list").await?;
    ensure_ok(&reply)?;
    if is_json {
        println!("{}", serde_json::to_string_pretty(&reply.body).map_err(|err| err.to_string())?);
        return Ok(());
    }
    let rv = reply.body.get("rv").and_then(serde_json::Value::as_u64).unwrap_or(0);
    let secrets = reply.body.get("secrets").and_then(serde_json::Value::as_array).map_or(&[][..], Vec::as_slice);
    println!("vault rv={rv} secrets={}", secrets.len());
    for entry in secrets {
        let ver = entry.get("version").and_then(serde_json::Value::as_u64).unwrap_or(0);
        let commit = entry.get("ciphertext_blake3").and_then(serde_json::Value::as_str).unwrap_or("");
        let id = entry.get("id").map_or_else(String::new, serde_json::Value::to_string);
        println!("  v{ver} blake3:{commit} id={id}");
    }
    Ok(())
}

async fn revoke_machine(machine: &str, reason: Option<&str>, server: &str) -> core::result::Result<(), String> {
    let body = serde_json::json!({
        "machine": machine,
        "reason": reason.unwrap_or("operator revoked"),
    });
    let client = crate::VaultHttpClient::new(server)?;
    let reply = client.post_json("/v1/secrets/revoke-machine", &body).await?;
    ensure_ok(&reply)?;
    println!("{}", serde_json::to_string_pretty(&reply.body).map_err(|err| err.to_string())?);
    Ok(())
}

async fn restore_machine(machine: &str, server: &str) -> core::result::Result<(), String> {
    let body = serde_json::json!({ "machine": machine });
    let client = crate::VaultHttpClient::new(server)?;
    let reply = client.post_json("/v1/secrets/restore-machine", &body).await?;
    ensure_ok(&reply)?;
    println!("{}", serde_json::to_string_pretty(&reply.body).map_err(|err| err.to_string())?);
    Ok(())
}

async fn audit_log(limit: Option<u64>, server: &str, is_json: bool) -> core::result::Result<(), String> {
    let path = match limit {
        Some(n) => {
            if n == 0 || n > molten_vault_core::MAX_AUDIT_EVENTS {
                return Err(format!("--limit must be between 1 and {}", molten_vault_core::MAX_AUDIT_EVENTS));
            }
            format!("/v1/secrets/audit?limit={n}")
        }
        None => String::from("/v1/secrets/audit"),
    };
    let client = crate::VaultHttpClient::new(server)?;
    let reply = client.get_json(&path).await?;
    ensure_ok(&reply)?;
    if is_json {
        println!("{}", serde_json::to_string_pretty(&reply.body).map_err(|err| err.to_string())?);
        return Ok(());
    }
    let events = reply.body.get("events").and_then(serde_json::Value::as_array).map_or(&[][..], Vec::as_slice);
    println!("vault audit events={}", events.len());
    for event in events {
        println!("  {event}");
    }
    Ok(())
}

fn read_secret_file_b64(path: &std::path::Path) -> core::result::Result<String, String> {
    let max_bytes = molten_vault_core::MAX_PLAINTEXT_BYTES;
    let is_stdin = path == std::path::Path::new("/dev/stdin") || path == std::path::Path::new("-");
    let mut raw = if is_stdin {
        let mut buf = Vec::new();
        std::io::stdin()
            .take(max_bytes.saturating_add(1))
            .read_to_end(&mut buf)
            .map_err(|err| format!("cannot read secret from stdin: {err}"))?;
        if (buf.len() as u64) > max_bytes {
            zeroize::Zeroize::zeroize(&mut buf);
            return Err(format!("stdin secret exceeds {max_bytes}-byte maximum"));
        }
        buf
    } else {
        crate::read_bounded_regular_file(path, max_bytes)?
    };
    let encoded = base64::engine::general_purpose::STANDARD.encode(&raw);
    zeroize::Zeroize::zeroize(&mut raw);
    Ok(encoded)
}

fn ensure_ok(reply: &crate::VaultClientReply) -> core::result::Result<(), String> {
    if (200..300).contains(&reply.status) {
        return Ok(());
    }
    Err(format!("vault server returned HTTP {}: {}", reply.status, reply.body))
}
