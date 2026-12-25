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
        super::spec::VaultSubcommand::Serve {
            listen,
            kek_file,
            kek_shares,
            state_dir,
            uki_policy,
            iroh_key_file,
            peer_map,
            iroh_listen,
            unix_socket_path,
            unix_peer_allowlist,
        } => {
            serve(ServeArgs {
                listen,
                kek_file,
                kek_shares,
                state_dir,
                uki_policy,
                iroh_key_file,
                peer_map,
                iroh_listen,
                unix_socket_path,
                unix_peer_allowlist,
            })
            .await
        }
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
        super::spec::VaultSubcommand::RevokeMachine {
            machine,
            reason,
            server,
        } => revoke_machine(&machine, reason.as_deref(), &server).await,
        super::spec::VaultSubcommand::RestoreMachine { machine, server } => restore_machine(&machine, &server).await,
        super::spec::VaultSubcommand::Audit { limit, server, json } => audit_log(limit, &server, json).await,
    }
}

struct ServeArgs {
    listen: std::net::SocketAddr,
    kek_file: Option<std::path::PathBuf>,
    kek_shares: Option<Vec<std::path::PathBuf>>,
    state_dir: std::path::PathBuf,
    uki_policy: Option<std::path::PathBuf>,
    iroh_key_file: Option<std::path::PathBuf>,
    peer_map: Option<std::path::PathBuf>,
    iroh_listen: Option<std::net::SocketAddr>,
    unix_socket_path: Option<std::path::PathBuf>,
    unix_peer_allowlist: Option<std::path::PathBuf>,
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

async fn serve(args: ServeArgs) -> core::result::Result<(), String> {
    let store = match (args.kek_file.as_deref(), args.kek_shares.as_deref()) {
        (Some(kek_path), None) => std::sync::Arc::new(crate::VaultStore::open(&args.state_dir, kek_path)?),
        (None, Some(share_paths)) => {
            std::sync::Arc::new(crate::VaultStore::open_with_kek_shares(&args.state_dir, share_paths)?)
        }
        (Some(_), Some(_)) => {
            return Err(String::from("--kek-file and --kek-shares are mutually exclusive"));
        }
        (None, None) => {
            return Err(String::from("one of --kek-file or --kek-shares is required"));
        }
    };
    let mut service = crate::VaultAuthorityService::new(store);
    if let Some(policy_path) = args.uki_policy.as_deref() {
        let policy = crate::load_uki_policy_file(policy_path)?;
        service = service.with_uki_policy(policy);
    }
    let http_server = crate::VaultHttpServer::bind(args.listen, service.clone()).await?;
    println!("aspen vault HTTP listening on http://{}", http_server.local_addr());

    #[cfg(unix)]
    let unix_server = match args.unix_socket_path {
        Some(socket_path) => {
            let policy = match args.unix_peer_allowlist.as_deref() {
                Some(path) => std::sync::Arc::new(crate::PeerCredentialPolicy::load_json_file(path)?),
                None => std::sync::Arc::new(crate::PeerCredentialPolicy::new()),
            };
            let server = crate::VaultUnixServer::bind(socket_path, policy, service.clone()).await?;
            println!("aspen vault AF_UNIX (SO_PEERCRED) listening on {}", server.socket_path().display());
            Some(server)
        }
        None => {
            if args.unix_peer_allowlist.is_some() {
                return Err(String::from("--unix-peer-allowlist requires --unix-socket"));
            }
            None
        }
    };
    #[cfg(not(unix))]
    if args.unix_socket_path.is_some() || args.unix_peer_allowlist.is_some() {
        return Err(String::from("--unix-socket is only supported on Unix platforms"));
    }

    let iroh_server = match (args.iroh_key_file.as_deref(), args.peer_map.as_deref()) {
        (Some(key_path), Some(peer_path)) => {
            let secret_key = crate::load_iroh_secret_key(key_path)?;
            let peers = std::sync::Arc::new(crate::VaultPeerMap::load_json_file(peer_path)?);
            let server = crate::VaultIrohServer::bind(args.iroh_listen, secret_key, peers, service).await?;
            println!("aspen vault Iroh (/onix/secrets/1) listening endpoint_id={}", server.endpoint_id());
            Some(server)
        }
        (Some(key_path), None) => {
            let secret_key = crate::load_iroh_secret_key(key_path)?;
            let peers = std::sync::Arc::new(crate::VaultPeerMap::new());
            let server = crate::VaultIrohServer::bind(args.iroh_listen, secret_key, peers, service).await?;
            println!(
                "aspen vault Iroh (/onix/secrets/1) listening endpoint_id={} (empty peer map)",
                server.endpoint_id()
            );
            Some(server)
        }
        (None, Some(_)) => {
            return Err(String::from("--peer-map requires --iroh-key-file"));
        }
        (None, None) => None,
    };

    tokio::signal::ctrl_c().await.map_err(|err| format!("failed waiting for shutdown signal: {err}"))?;
    http_server.shutdown().await;
    #[cfg(unix)]
    if let Some(unix) = unix_server {
        unix.shutdown().await;
    }
    if let Some(iroh) = iroh_server {
        iroh.shutdown().await;
    }
    Ok(())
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
        crate::reject_immutable_store_path(path, "secret plaintext file")?;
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
