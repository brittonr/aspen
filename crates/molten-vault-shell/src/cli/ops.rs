//! Remote HTTP client operations for the standalone `aspen-vault` CLI.

use std::io::Read;

use base64::Engine;

pub(super) struct PutArgs {
    pub(super) id: String,
    pub(super) file: std::path::PathBuf,
    pub(super) machines: Vec<String>,
    pub(super) units: Vec<String>,
    pub(super) allow_offline_cache: bool,
    pub(super) max_lease_secs: Option<u64>,
    pub(super) server: String,
}

pub(super) struct RotateArgs<'a> {
    pub(super) id: &'a str,
    pub(super) file: &'a std::path::Path,
    pub(super) server: &'a str,
}

pub(super) struct RevokeMachineArgs<'a> {
    pub(super) machine: &'a str,
    pub(super) reason: Option<&'a str>,
    pub(super) server: &'a str,
}

pub(super) struct RestoreMachineArgs<'a> {
    pub(super) machine: &'a str,
    pub(super) server: &'a str,
}

pub(super) fn split_kek(
    kek_file: &std::path::Path,
    scheme: molten_vault_core::SplitScheme,
    out_dir: &std::path::Path,
) -> core::result::Result<(), String> {
    let kek = crate::load_kek_file(kek_file)?;
    let summary = crate::write_kek_shares_dir(&kek, scheme, out_dir)?;
    drop(kek);
    println!("{}", serde_json::to_string_pretty(&summary).map_err(|err| err.to_string())?);
    Ok(())
}

pub(super) async fn put_secret(args: PutArgs) -> core::result::Result<(), String> {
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
    debug_assert!(plaintext_b64.is_empty());

    let client = crate::AuthorityHttpClient::new(&args.server)?;
    let reply = client.post_json("/v1/secrets/put", &body).await?;
    ensure_ok(&reply)?;
    debug_assert!((200..300).contains(&reply.status));
    println!("{}", serde_json::to_string_pretty(&reply.body).map_err(|err| err.to_string())?);
    Ok(())
}

pub(super) async fn rotate_secret(args: RotateArgs<'_>) -> core::result::Result<(), String> {
    let id = molten_vault_core::SecretId::parse(args.id).map_err(|err| format!("invalid --id `{}`: {err}", args.id))?;
    let mut plaintext_b64 = read_secret_file_b64(args.file)?;
    let body = serde_json::json!({
        "id": id,
        "plaintext_b64": plaintext_b64,
    });
    zeroize::Zeroize::zeroize(&mut plaintext_b64);

    let client = crate::AuthorityHttpClient::new(args.server)?;
    let reply = client.post_json("/v1/secrets/rotate", &body).await?;
    ensure_ok(&reply)?;
    println!("{}", serde_json::to_string_pretty(&reply.body).map_err(|err| err.to_string())?);
    Ok(())
}

pub(super) async fn list_secrets(server: &str, is_json: bool) -> core::result::Result<(), String> {
    let client = crate::AuthorityHttpClient::new(server)?;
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

pub(super) async fn revoke_machine(args: RevokeMachineArgs<'_>) -> core::result::Result<(), String> {
    let body = serde_json::json!({
        "machine": args.machine,
        "reason": args.reason.unwrap_or("operator revoked"),
    });
    let client = crate::AuthorityHttpClient::new(args.server)?;
    let reply = client.post_json("/v1/secrets/revoke-machine", &body).await?;
    ensure_ok(&reply)?;
    println!("{}", serde_json::to_string_pretty(&reply.body).map_err(|err| err.to_string())?);
    Ok(())
}

pub(super) async fn restore_machine(args: RestoreMachineArgs<'_>) -> core::result::Result<(), String> {
    let body = serde_json::json!({ "machine": args.machine });
    let client = crate::AuthorityHttpClient::new(args.server)?;
    let reply = client.post_json("/v1/secrets/restore-machine", &body).await?;
    ensure_ok(&reply)?;
    println!("{}", serde_json::to_string_pretty(&reply.body).map_err(|err| err.to_string())?);
    Ok(())
}

pub(super) async fn audit_log(limit: Option<u64>, server: &str, is_json: bool) -> core::result::Result<(), String> {
    let path = match limit {
        Some(n) => {
            if n == 0 || n > molten_vault_core::MAX_AUDIT_EVENTS {
                return Err(format!("--limit must be between 1 and {}", molten_vault_core::MAX_AUDIT_EVENTS));
            }
            format!("/v1/secrets/audit?limit={n}")
        }
        None => String::from("/v1/secrets/audit"),
    };
    let client = crate::AuthorityHttpClient::new(server)?;
    let reply = client.get_json(&path).await?;
    ensure_ok(&reply)?;
    debug_assert!((200..300).contains(&reply.status));
    debug_assert!(path.starts_with("/v1/secrets/audit"));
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
    debug_assert!((raw.len() as u64) <= max_bytes);
    zeroize::Zeroize::zeroize(&mut raw);
    debug_assert!(raw.is_empty());
    Ok(encoded)
}

fn ensure_ok(reply: &crate::AuthorityClientReply) -> core::result::Result<(), String> {
    if (200..300).contains(&reply.status) {
        return Ok(());
    }
    Err(format!("vault server returned HTTP {}: {}", reply.status, reply.body))
}
