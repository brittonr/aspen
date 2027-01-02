//! Execution logic for `molten vault` CLI subcommands.

use std::io::Read;

use base64::Engine;

pub(crate) fn run_vault_command(command: super::def::VaultCommand) -> molten::failures::Result<()> {
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .map_err(molten::failures::Failure::from)?;
    runtime.block_on(run_async(command)).map_err(vault_failure)
}

async fn run_async(command: super::def::VaultCommand) -> core::result::Result<(), String> {
    match command {
        super::def::VaultCommand::Serve {
            listen,
            kek_file,
            state_dir,
            iroh_key_file,
            peer_map,
            iroh_listen,
        } => {
            serve(ServeArgs {
                listen,
                kek_file,
                state_dir,
                iroh_key_file,
                peer_map,
                iroh_listen,
            })
            .await
        }
        super::def::VaultCommand::Put {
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
        super::def::VaultCommand::List { server, json } => list_secrets(&server, json).await,
        super::def::VaultCommand::Rotate { id, file, server } => rotate_secret(&id, &file, ServerUrl(&server)).await,
        super::def::VaultCommand::RevokeMachine {
            machine,
            reason,
            server,
        } => revoke_machine(&machine, reason.as_deref(), ServerUrl(&server)).await,
        super::def::VaultCommand::RestoreMachine { machine, server } => {
            restore_machine(&machine, ServerUrl(&server)).await
        }
        super::def::VaultCommand::Audit { limit, server, json } => audit_log(limit, &server, json).await,
    }
}

struct ServeArgs {
    listen: std::net::SocketAddr,
    kek_file: std::path::PathBuf,
    state_dir: std::path::PathBuf,
    iroh_key_file: Option<std::path::PathBuf>,
    peer_map: Option<std::path::PathBuf>,
    iroh_listen: Option<std::net::SocketAddr>,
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

async fn serve(args: ServeArgs) -> core::result::Result<(), String> {
    let store = std::sync::Arc::new(molten::vault_authority::SecretStore::open(&args.state_dir, &args.kek_file)?);
    let service = molten::vault_authority::SecretAuthorityService::new(store);
    let http_server = molten::vault_authority::AuthorityHttpServer::bind(args.listen, service.clone()).await?;
    debug_assert_ne!(http_server.local_addr().port(), 0, "bound HTTP server must have non-zero port");
    println!("aspen vault HTTP listening on http://{}", http_server.local_addr());

    let iroh_server = match (args.iroh_key_file.as_deref(), args.peer_map.as_deref()) {
        (Some(key_path), Some(peer_path)) => {
            let secret_key = molten::vault_authority::load_iroh_secret_key(key_path)?;
            let peers = std::sync::Arc::new(molten::vault_authority::AuthorityPeerMap::load_json_file(peer_path)?);
            let server =
                molten::vault_authority::AuthorityIrohServer::bind(args.iroh_listen, secret_key, peers, service)
                    .await?;
            println!("aspen vault Iroh (/onix/secrets/1) listening endpoint_id={}", server.endpoint_id());
            Some(server)
        }
        (Some(key_path), None) => {
            let secret_key = molten::vault_authority::load_iroh_secret_key(key_path)?;
            let peers = std::sync::Arc::new(molten::vault_authority::AuthorityPeerMap::new());
            let server =
                molten::vault_authority::AuthorityIrohServer::bind(args.iroh_listen, secret_key, peers, service)
                    .await?;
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
    debug_assert_eq!(iroh_server.is_some(), args.iroh_key_file.is_some(), "Iroh server presence must match key file");

    tokio::signal::ctrl_c().await.map_err(|err| format!("failed waiting for shutdown signal: {err}"))?;
    http_server.shutdown().await;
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
    debug_assert!(plaintext_b64.is_empty(), "plaintext_b64 must be zeroized after request build");

    let client = molten::vault_authority::AuthorityHttpClient::new(&args.server)?;
    let reply = client.post_json("/v1/secrets/put", &body).await?;
    ensure_ok(&reply)?;
    debug_assert!((200..300).contains(&reply.status), "put_secret reply must be 2xx");
    println!("{}", serde_json::to_string_pretty(&reply.body).map_err(|err| err.to_string())?);
    Ok(())
}

struct ServerUrl<'a>(&'a str);

async fn rotate_secret(
    raw_id: &str,
    file: &std::path::Path,
    server: ServerUrl<'_>,
) -> core::result::Result<(), String> {
    let id = molten_vault_core::SecretId::parse(raw_id).map_err(|err| format!("invalid --id `{raw_id}`: {err}"))?;
    let mut plaintext_b64 = read_secret_file_b64(file)?;
    let body = serde_json::json!({
        "id": id,
        "plaintext_b64": plaintext_b64,
    });
    zeroize::Zeroize::zeroize(&mut plaintext_b64);

    let client = molten::vault_authority::AuthorityHttpClient::new(server.0)?;
    let reply = client.post_json("/v1/secrets/rotate", &body).await?;
    ensure_ok(&reply)?;
    println!("{}", serde_json::to_string_pretty(&reply.body).map_err(|err| err.to_string())?);
    Ok(())
}

async fn list_secrets(server: &str, is_json: bool) -> core::result::Result<(), String> {
    let client = molten::vault_authority::AuthorityHttpClient::new(server)?;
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

async fn revoke_machine(
    machine: &str,
    reason: Option<&str>,
    server: ServerUrl<'_>,
) -> core::result::Result<(), String> {
    let body = serde_json::json!({
        "machine": machine,
        "reason": reason.unwrap_or("operator revoked"),
    });
    let client = molten::vault_authority::AuthorityHttpClient::new(server.0)?;
    let reply = client.post_json("/v1/secrets/revoke-machine", &body).await?;
    ensure_ok(&reply)?;
    println!("{}", serde_json::to_string_pretty(&reply.body).map_err(|err| err.to_string())?);
    Ok(())
}

async fn restore_machine(machine: &str, server: ServerUrl<'_>) -> core::result::Result<(), String> {
    let body = serde_json::json!({ "machine": machine });
    let client = molten::vault_authority::AuthorityHttpClient::new(server.0)?;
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
    let client = molten::vault_authority::AuthorityHttpClient::new(server)?;
    let reply = client.get_json(&path).await?;
    ensure_ok(&reply)?;
    debug_assert!((200..300).contains(&reply.status), "audit_log reply must be 2xx");
    debug_assert!(!path.is_empty(), "audit_log request path must be non-empty");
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
        molten::vault_authority::read_bounded_regular_file(path, max_bytes)?
    };
    let encoded = base64::engine::general_purpose::STANDARD.encode(&raw);
    zeroize::Zeroize::zeroize(&mut raw);
    debug_assert!(raw.is_empty(), "raw secret buffer must be zeroized after base64 encode");
    debug_assert!(!path.as_os_str().is_empty(), "secret source path must be non-empty");
    Ok(encoded)
}

fn ensure_ok(reply: &molten::vault_authority::AuthorityClientReply) -> core::result::Result<(), String> {
    if (200..300).contains(&reply.status) {
        return Ok(());
    }
    Err(format!("vault server returned HTTP {}: {}", reply.status, reply.body))
}

fn vault_failure(message: String) -> molten::failures::Failure {
    molten::failures::Failure::invalid_harness(message)
}
