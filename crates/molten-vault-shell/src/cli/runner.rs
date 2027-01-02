//! Execution logic for the standalone `aspen-vault` CLI binary.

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

/// Execute a parsed [`super::spec::AuthoritySubcommand`] on a Tokio multi-threaded runtime.
///
/// # Errors
/// Returns a human-readable diagnostic if runtime construction, I/O, validation, or server
/// communication fails.
pub fn run_command(command: super::spec::AuthoritySubcommand) -> core::result::Result<(), String> {
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .map_err(|err| format!("cannot initialize async runtime: {err}"))?;
    runtime.block_on(run_async(command))
}

async fn run_async(command: super::spec::AuthoritySubcommand) -> core::result::Result<(), String> {
    match command {
        super::spec::AuthoritySubcommand::Serve {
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
        other => run_client_command(other).await,
    }
}

async fn run_client_command(command: super::spec::AuthoritySubcommand) -> core::result::Result<(), String> {
    match command {
        super::spec::AuthoritySubcommand::Serve { .. } => Ok(()),
        super::spec::AuthoritySubcommand::SplitKek {
            kek_file,
            threshold,
            shares,
            out_dir,
        } => super::ops::split_kek(
            &kek_file,
            molten_vault_core::SplitScheme {
                threshold_k: threshold,
                total_n: shares,
            },
            &out_dir,
        ),
        super::spec::AuthoritySubcommand::Put {
            id,
            file,
            machines,
            units,
            allow_offline_cache,
            max_lease_secs,
            server,
        } => {
            super::ops::put_secret(super::ops::PutArgs {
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
        super::spec::AuthoritySubcommand::List { server, json } => super::ops::list_secrets(&server, json).await,
        super::spec::AuthoritySubcommand::Rotate { id, file, server } => {
            super::ops::rotate_secret(super::ops::RotateArgs {
                id: &id,
                file: &file,
                server: &server,
            })
            .await
        }
        super::spec::AuthoritySubcommand::RevokeMachine {
            machine,
            reason,
            server,
        } => {
            super::ops::revoke_machine(super::ops::RevokeMachineArgs {
                machine: &machine,
                reason: reason.as_deref(),
                server: &server,
            })
            .await
        }
        super::spec::AuthoritySubcommand::RestoreMachine { machine, server } => {
            super::ops::restore_machine(super::ops::RestoreMachineArgs {
                machine: &machine,
                server: &server,
            })
            .await
        }
        super::spec::AuthoritySubcommand::Audit { limit, server, json } => {
            super::ops::audit_log(limit, &server, json).await
        }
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

fn open_authority_service(args: &ServeArgs) -> core::result::Result<crate::SecretAuthorityService, String> {
    let store = match (args.kek_file.as_deref(), args.kek_shares.as_deref()) {
        (Some(kek_path), None) => std::sync::Arc::new(crate::SecretStore::open(&args.state_dir, kek_path)?),
        (None, Some(share_paths)) => {
            std::sync::Arc::new(crate::SecretStore::open_with_kek_shares(&args.state_dir, share_paths)?)
        }
        (Some(_), Some(_)) => {
            return Err(String::from("--kek-file and --kek-shares are mutually exclusive"));
        }
        (None, None) => {
            return Err(String::from("one of --kek-file or --kek-shares is required"));
        }
    };
    let mut service = crate::SecretAuthorityService::new(store);
    if let Some(policy_path) = args.uki_policy.as_deref() {
        let policy = crate::load_uki_policy_file(policy_path)?;
        service = service.with_uki_policy(policy);
    }
    debug_assert!(args.kek_file.is_some() ^ args.kek_shares.is_some());
    debug_assert!(!args.state_dir.as_os_str().is_empty());
    Ok(service)
}

#[cfg(unix)]
async fn bind_optional_unix_server(
    args: &ServeArgs,
    service: crate::SecretAuthorityService,
) -> core::result::Result<Option<crate::AuthorityUnixServer>, String> {
    match args.unix_socket_path.clone() {
        Some(socket_path) => {
            let policy = match args.unix_peer_allowlist.as_deref() {
                Some(path) => std::sync::Arc::new(crate::PeerCredentialPolicy::load_json_file(path)?),
                None => std::sync::Arc::new(crate::PeerCredentialPolicy::new()),
            };
            let server = crate::AuthorityUnixServer::bind(socket_path, policy, service).await?;
            println!("aspen vault AF_UNIX (SO_PEERCRED) listening on {}", server.socket_path().display());
            Ok(Some(server))
        }
        None => {
            if args.unix_peer_allowlist.is_some() {
                return Err(String::from("--unix-peer-allowlist requires --unix-socket"));
            }
            Ok(None)
        }
    }
}

async fn bind_optional_iroh_server(
    args: &ServeArgs,
    service: crate::SecretAuthorityService,
) -> core::result::Result<Option<crate::AuthorityIrohServer>, String> {
    match (args.iroh_key_file.as_deref(), args.peer_map.as_deref()) {
        (Some(key_path), Some(peer_path)) => {
            let secret_key = crate::load_iroh_secret_key(key_path)?;
            let peers = std::sync::Arc::new(crate::AuthorityPeerMap::load_json_file(peer_path)?);
            let server = crate::AuthorityIrohServer::bind(args.iroh_listen, secret_key, peers, service).await?;
            println!("aspen vault Iroh (/onix/secrets/1) listening endpoint_id={}", server.endpoint_id());
            Ok(Some(server))
        }
        (Some(key_path), None) => {
            let secret_key = crate::load_iroh_secret_key(key_path)?;
            let peers = std::sync::Arc::new(crate::AuthorityPeerMap::new());
            let server = crate::AuthorityIrohServer::bind(args.iroh_listen, secret_key, peers, service).await?;
            println!(
                "aspen vault Iroh (/onix/secrets/1) listening endpoint_id={} (empty peer map)",
                server.endpoint_id()
            );
            Ok(Some(server))
        }
        (None, Some(_)) => Err(String::from("--peer-map requires --iroh-key-file")),
        (None, None) => Ok(None),
    }
}

async fn serve(args: ServeArgs) -> core::result::Result<(), String> {
    let service = open_authority_service(&args)?;
    let http_server = crate::AuthorityHttpServer::bind(args.listen, service.clone()).await?;
    debug_assert_ne!(http_server.local_addr().port(), 0);
    println!("aspen vault HTTP listening on http://{}", http_server.local_addr());

    #[cfg(unix)]
    let unix_server = bind_optional_unix_server(&args, service.clone()).await?;
    #[cfg(not(unix))]
    if args.unix_socket_path.is_some() || args.unix_peer_allowlist.is_some() {
        return Err(String::from("--unix-socket is only supported on Unix platforms"));
    }

    let iroh_server = bind_optional_iroh_server(&args, service).await?;
    debug_assert_eq!(iroh_server.is_some(), args.iroh_key_file.is_some());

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
