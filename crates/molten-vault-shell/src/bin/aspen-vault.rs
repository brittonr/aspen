#![forbid(unsafe_code)]
//! Standalone minimal-TCB `aspen-vault` server and operator CLI binary.
//!
//! Built directly from `molten-vault-shell` + `molten-vault-core` with zero dependency on the root
//! `molten` crate, Wasmtime, Steel, or Nickel.

fn main() -> std::process::ExitCode {
    molten_vault_shell::cli::run_entrypoint()
}

#[cfg(test)]
mod tests {
    fn parse_args<const N: usize>(
        argv: [&str; N],
    ) -> core::result::Result<molten_vault_shell::cli::RootArgs, clap::Error> {
        <molten_vault_shell::cli::RootArgs as clap::Parser>::try_parse_from(argv)
    }

    #[test]
    fn parses_serve_required_and_optional_iroh_flags() {
        let minimal = parse_args([
            "aspen-vault",
            "serve",
            "--listen",
            "127.0.0.1:8443",
            "--kek-file",
            "/run/keys/cluster.kek",
            "--state-dir",
            "/var/lib/aspen-vault",
        ])
        .expect("parse minimal serve args");

        match minimal.command {
            molten_vault_shell::cli::VaultSubcommand::Serve(opts) => {
                assert_eq!(opts.listen, "127.0.0.1:8443".parse::<std::net::SocketAddr>().expect("addr"));
                assert_eq!(opts.kek_file, Some(std::path::PathBuf::from("/run/keys/cluster.kek")));
                assert!(opts.kek_shares.is_none());
                assert!(opts.kek_peer_quorum.is_none());
                assert!(opts.local_kek_share.is_none());
                assert_eq!(opts.state_dir, std::path::PathBuf::from("/var/lib/aspen-vault"));
                assert!(opts.uki_policy.is_none());
                assert!(opts.iroh_key_file.is_none());
                assert!(opts.peer_map.is_none());
                assert!(opts.iroh_listen.is_none());
            }
            other => panic!("unexpected subcommand: {other:?}"),
        }

        let full = parse_args([
            "aspen-vault",
            "serve",
            "--listen",
            "0.0.0.0:8443",
            "--kek-file",
            "/run/keys/cluster.kek",
            "--state-dir",
            "/var/lib/aspen-vault",
            "--iroh-key-file",
            "/run/keys/iroh.key",
            "--peer-map",
            "/etc/aspen-vault/peers.json",
            "--iroh-listen",
            "0.0.0.0:4433",
        ])
        .expect("parse full serve args");

        match full.command {
            molten_vault_shell::cli::VaultSubcommand::Serve(opts) => {
                assert_eq!(opts.iroh_key_file, Some(std::path::PathBuf::from("/run/keys/iroh.key")));
                assert_eq!(opts.peer_map, Some(std::path::PathBuf::from("/etc/aspen-vault/peers.json")));
                assert_eq!(opts.iroh_listen, Some("0.0.0.0:4433".parse::<std::net::SocketAddr>().expect("iroh addr")));
            }
            other => panic!("unexpected subcommand: {other:?}"),
        }
    }

    #[test]
    fn parses_put_and_rotate_subcommands() {
        let put = parse_args([
            "aspen-vault",
            "put",
            "--id",
            "shared/postgres/password",
            "--file",
            "/dev/stdin",
            "--machine",
            "aspen2",
            "--machine",
            "aspen3",
            "--unit",
            "postgres.service",
            "--allow-offline-cache",
            "--max-lease-secs",
            "900",
            "--server",
            "http://10.0.0.2:8443",
        ])
        .expect("parse put args");

        match put.command {
            molten_vault_shell::cli::VaultSubcommand::Put {
                id,
                file,
                machines,
                units,
                allow_offline_cache,
                max_lease_secs,
                server,
            } => {
                assert_eq!(id, "shared/postgres/password");
                assert_eq!(file, std::path::PathBuf::from("/dev/stdin"));
                assert_eq!(machines, vec![String::from("aspen2"), String::from("aspen3")]);
                assert_eq!(units, vec![String::from("postgres.service")]);
                assert!(allow_offline_cache);
                assert_eq!(max_lease_secs, Some(900));
                assert_eq!(server, "http://10.0.0.2:8443");
            }
            other => panic!("unexpected subcommand: {other:?}"),
        }

        let rotate = parse_args([
            "aspen-vault",
            "rotate",
            "--id",
            "shared/postgres/password",
            "--file",
            "/tmp/new.secret",
        ])
        .expect("parse rotate args");

        match rotate.command {
            molten_vault_shell::cli::VaultSubcommand::Rotate { id, file, server } => {
                assert_eq!(id, "shared/postgres/password");
                assert_eq!(file, std::path::PathBuf::from("/tmp/new.secret"));
                assert_eq!(server, molten_vault_shell::DEFAULT_VAULT_SERVER_URL);
            }
            other => panic!("unexpected subcommand: {other:?}"),
        }
    }

    #[test]
    fn parses_list_revoke_restore_and_audit_subcommands() {
        let list = parse_args(["aspen-vault", "list", "--json"]).expect("parse list args");
        match list.command {
            molten_vault_shell::cli::VaultSubcommand::List { server, json } => {
                assert_eq!(server, molten_vault_shell::DEFAULT_VAULT_SERVER_URL);
                assert!(json);
            }
            other => panic!("unexpected subcommand: {other:?}"),
        }

        let revoke = parse_args([
            "aspen-vault",
            "revoke-machine",
            "--machine",
            "aspen2",
            "--reason",
            "hardware maintenance",
        ])
        .expect("parse revoke-machine args");
        match revoke.command {
            molten_vault_shell::cli::VaultSubcommand::RevokeMachine {
                machine,
                reason,
                server,
            } => {
                assert_eq!(machine, "aspen2");
                assert_eq!(reason.as_deref(), Some("hardware maintenance"));
                assert_eq!(server, molten_vault_shell::DEFAULT_VAULT_SERVER_URL);
            }
            other => panic!("unexpected subcommand: {other:?}"),
        }

        let restore = parse_args([
            "aspen-vault",
            "restore-machine",
            "--machine",
            "aspen2",
            "--server",
            "http://127.0.0.1:9443",
        ])
        .expect("parse restore-machine args");
        match restore.command {
            molten_vault_shell::cli::VaultSubcommand::RestoreMachine { machine, server } => {
                assert_eq!(machine, "aspen2");
                assert_eq!(server, "http://127.0.0.1:9443");
            }
            other => panic!("unexpected subcommand: {other:?}"),
        }

        let audit = parse_args(["aspen-vault", "audit", "--limit", "25", "--json"]).expect("parse audit args");
        match audit.command {
            molten_vault_shell::cli::VaultSubcommand::Audit { limit, server, json } => {
                assert_eq!(limit, Some(25));
                assert_eq!(server, molten_vault_shell::DEFAULT_VAULT_SERVER_URL);
                assert!(json);
            }
            other => panic!("unexpected subcommand: {other:?}"),
        }
    }

    #[test]
    fn rejects_missing_required_serve_flags_and_unknown_subcommand() {
        let missing_kek = parse_args([
            "aspen-vault",
            "serve",
            "--listen",
            "127.0.0.1:8443",
            "--state-dir",
            "/var/lib/aspen-vault",
        ]);
        assert!(missing_kek.is_err());

        let unknown = parse_args(["aspen-vault", "bogus"]);
        assert!(unknown.is_err());

        // --kek-file and --kek-shares are mutually exclusive.
        let both_kek = parse_args([
            "aspen-vault",
            "serve",
            "--listen",
            "127.0.0.1:8443",
            "--kek-file",
            "/run/keys/cluster.kek",
            "--kek-shares",
            "/run/keys/share-1.json,/run/keys/share-2.json",
            "--state-dir",
            "/var/lib/aspen-vault",
        ]);
        assert!(both_kek.is_err());
    }

    #[test]
    fn parses_split_kek_and_serve_threshold_uki_flags() {
        let split = parse_args([
            "aspen-vault",
            "split-kek",
            "--kek-file",
            "/run/keys/cluster.kek",
            "--threshold",
            "2",
            "--shares",
            "3",
            "--out-dir",
            "/run/keys/shares",
        ])
        .expect("parse split-kek args");

        match split.command {
            molten_vault_shell::cli::VaultSubcommand::SplitKek {
                kek_file,
                threshold,
                shares,
                out_dir,
            } => {
                assert_eq!(kek_file, std::path::PathBuf::from("/run/keys/cluster.kek"));
                assert_eq!(threshold, 2);
                assert_eq!(shares, 3);
                assert_eq!(out_dir, std::path::PathBuf::from("/run/keys/shares"));
            }
            other => panic!("unexpected subcommand: {other:?}"),
        }

        let serve_threshold = parse_args([
            "aspen-vault",
            "serve",
            "--listen",
            "127.0.0.1:8443",
            "--kek-shares",
            "/run/keys/share-1.json,/run/keys/share-3.json",
            "--state-dir",
            "/var/lib/aspen-vault",
            "--uki-policy",
            "/etc/aspen-vault/uki-policy.json",
        ])
        .expect("parse serve with --kek-shares and --uki-policy");

        match serve_threshold.command {
            molten_vault_shell::cli::VaultSubcommand::Serve(opts) => {
                assert!(opts.kek_file.is_none());
                assert_eq!(
                    opts.kek_shares,
                    Some(vec![
                        std::path::PathBuf::from("/run/keys/share-1.json"),
                        std::path::PathBuf::from("/run/keys/share-3.json"),
                    ])
                );
                assert_eq!(opts.uki_policy, Some(std::path::PathBuf::from("/etc/aspen-vault/uki-policy.json")));
            }
            other => panic!("unexpected subcommand: {other:?}"),
        }
    }

    #[test]
    fn parses_peer_quorum_unseal_lease_issue_and_rotate_due_subcommands() {
        let serve_peer = parse_args([
            "aspen-vault",
            "serve",
            "--listen",
            "127.0.0.1:8443",
            "--kek-peer-quorum",
            "3",
            "--local-kek-share",
            "/run/keys/share-1.json",
            "--state-dir",
            "/var/lib/aspen-vault",
            "--node-id",
            "aspen1",
            "--replication-peer",
            "aspen2=http://192.168.1.50:8443,aspen3=http://192.168.1.51:8443",
        ])
        .expect("parse serve with --kek-peer-quorum");

        match serve_peer.command {
            molten_vault_shell::cli::VaultSubcommand::Serve(opts) => {
                assert!(opts.kek_file.is_none());
                assert!(opts.kek_shares.is_none());
                assert_eq!(opts.kek_peer_quorum, Some(3));
                assert_eq!(opts.local_kek_share, Some(std::path::PathBuf::from("/run/keys/share-1.json")));
                assert_eq!(opts.node_id.as_deref(), Some("aspen1"));
                assert_eq!(opts.replication_peers.len(), 2);
            }
            other => panic!("unexpected subcommand: {other:?}"),
        }

        // --kek-peer-quorum without --local-kek-share must fail closed.
        let missing_local = parse_args([
            "aspen-vault",
            "serve",
            "--listen",
            "127.0.0.1:8443",
            "--kek-peer-quorum",
            "3",
            "--state-dir",
            "/var/lib/aspen-vault",
        ]);
        assert!(missing_local.is_err());

        let lease = parse_args([
            "aspen-vault",
            "lease-issue",
            "--id",
            "shared/postgres/password",
            "--machine",
            "aspen2",
            "--unit",
            "postgres.service",
            "--ttl-secs",
            "600",
            "--json",
        ])
        .expect("parse lease-issue");
        match lease.command {
            molten_vault_shell::cli::VaultSubcommand::LeaseIssue {
                id,
                machine,
                unit,
                ttl_secs,
                server,
                json,
            } => {
                assert_eq!(id, "shared/postgres/password");
                assert_eq!(machine, "aspen2");
                assert_eq!(unit, "postgres.service");
                assert_eq!(ttl_secs, Some(600));
                assert_eq!(server, molten_vault_shell::DEFAULT_VAULT_SERVER_URL);
                assert!(json);
            }
            other => panic!("unexpected subcommand: {other:?}"),
        }

        let rotate_due = parse_args([
            "aspen-vault",
            "rotate-due",
            "--max-age-secs",
            "3600",
            "--rekey-only",
            "--dry-run",
            "--json",
        ])
        .expect("parse rotate-due");
        match rotate_due.command {
            molten_vault_shell::cli::VaultSubcommand::RotateDue {
                max_age_secs,
                rekey_only,
                dry_run,
                server,
                json,
            } => {
                assert_eq!(max_age_secs, Some(3600));
                assert!(rekey_only);
                assert!(dry_run);
                assert_eq!(server, molten_vault_shell::DEFAULT_VAULT_SERVER_URL);
                assert!(json);
            }
            other => panic!("unexpected subcommand: {other:?}"),
        }
    }
}
