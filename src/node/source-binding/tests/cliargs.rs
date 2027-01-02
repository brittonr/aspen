//! Nix verifier store-mode CLI argument and rebuild fail-closed tests.

fn write_arg_echo_verifier(workspace: &std::path::Path, name: &str) -> std::path::PathBuf {
    use std::os::unix::fs::PermissionsExt;

    let path = workspace.join(name);
    std::fs::write(&path, "#!/bin/sh\nfor arg in \"$@\"; do printf '%s\\n' \"$arg\"; done\n")
        .expect("stand-in verifier executable");
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).expect("executable mode");
    path
}

fn parse_raw_echoed_lines(stdout: &[u8]) -> Vec<String> {
    let text = std::str::from_utf8(stdout).expect("UTF-8 echoed arguments");
    let stripped = text.strip_suffix('\n').unwrap_or(text);
    stripped.split('\n').map(str::to_owned).collect()
}

struct NixInvocation<'a> {
    features: &'a str,
    store: &'a str,
}

fn expected_nix_args<'a>(invocation: NixInvocation<'a>, tail: &[&'a str]) -> Vec<&'a str> {
    let mut args = vec![
        "--extra-experimental-features",
        invocation.features,
        "--store",
        invocation.store,
        "--offline",
        "--option",
        "trusted-public-keys",
        "operator:pub-key-123",
        "--option",
        "extra-trusted-public-keys",
        "",
        "--option",
        "secret-key-files",
        "",
        "--option",
        "substituters",
        "",
        "--option",
        "plugin-files",
        "",
    ];
    args.extend_from_slice(tail);
    debug_assert!(!invocation.store.is_empty());
    debug_assert_eq!(args.len(), tail.len().saturating_add(20));
    args
}

// r[verify molten.startup_binding.authentication]
#[test]
fn store_mode_auto_uses_daemon_when_socket_exists_and_read_only_local_when_absent() {
    let workspace = crate::test_support::process_workspace("source-store-mode-auto").expect("isolated workspace");
    let nix = write_arg_echo_verifier(&workspace, "nix-echo");
    let output = workspace.join("output");
    let output_str = output.to_str().expect("UTF-8 output path");
    let existing_socket = workspace.join("daemon.sock");
    std::fs::write(&existing_socket, b"").expect("dummy daemon socket");
    let missing_socket = workspace.join("missing.sock");

    let with_socket = super::super::process::Verifier {
        nix: &nix,
        public_key: "operator:pub-key-123",
        store_mode: super::super::StoreMode::Auto,
        daemon_socket: &existing_socket,
    };
    let daemon_args =
        parse_raw_echoed_lines(&with_socket.run(&["path-info", "--json"], &output).expect("auto with socket runs"));
    assert_eq!(
        daemon_args,
        expected_nix_args(
            NixInvocation {
                features: "nix-command blake3-hashes",
                store: "daemon"
            },
            &["path-info", "--json", output_str],
        )
    );

    let without_socket = super::super::process::Verifier {
        nix: &nix,
        public_key: "operator:pub-key-123",
        store_mode: super::super::StoreMode::Auto,
        daemon_socket: &missing_socket,
    };
    let local_args = parse_raw_echoed_lines(
        &without_socket
            .run(&["store", "verify", "--sigs-needed", "1"], &output)
            .expect("auto without socket runs"),
    );
    assert_eq!(
        local_args,
        expected_nix_args(
            NixInvocation {
                features: "nix-command blake3-hashes read-only-local-store",
                store: "local?read-only=true",
            },
            &["store", "verify", "--sigs-needed", "1", output_str],
        )
    );
}

// r[verify molten.startup_binding.authentication]
#[test]
fn explicit_store_modes_override_socket_presence() {
    let workspace = crate::test_support::process_workspace("source-store-mode-explicit").expect("isolated workspace");
    let nix = write_arg_echo_verifier(&workspace, "nix-echo");
    let output = workspace.join("output");
    let existing_socket = workspace.join("daemon.sock");
    std::fs::write(&existing_socket, b"").expect("dummy daemon socket");
    let missing_socket = workspace.join("missing.sock");

    let forced_daemon = super::super::process::Verifier {
        nix: &nix,
        public_key: "operator:pub-key",
        store_mode: super::super::StoreMode::Daemon,
        daemon_socket: &missing_socket,
    };
    let daemon_args = parse_raw_echoed_lines(
        &forced_daemon.run(&["path-info"], &output).expect("explicit daemon runs with absent socket"),
    );
    assert_eq!(daemon_args[0], "--extra-experimental-features");
    assert_eq!(daemon_args[1], "nix-command blake3-hashes");
    assert_eq!(daemon_args[2], "--store");
    assert_eq!(daemon_args[3], "daemon");

    let forced_local = super::super::process::Verifier {
        nix: &nix,
        public_key: "operator:pub-key",
        store_mode: super::super::StoreMode::ReadOnlyLocal,
        daemon_socket: &existing_socket,
    };
    let local_args = parse_raw_echoed_lines(
        &forced_local
            .run(&["path-info"], &output)
            .expect("explicit read-only-local runs with present socket"),
    );
    assert_eq!(local_args[0], "--extra-experimental-features");
    assert_eq!(local_args[1], "nix-command blake3-hashes read-only-local-store");
    assert_eq!(local_args[2], "--store");
    assert_eq!(local_args[3], "local?read-only=true");

    let nar_args = workspace.join("nar-args");
    let nar_nix = workspace.join("nix-nar");
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::write(
            &nar_nix,
            format!("#!/bin/sh\nprintf '%s\\n' \"$@\" > \"{}\"\nprintf 'deadbeef\\n'\n", nar_args.display()),
        )
        .expect("nar verifier script");
        std::fs::set_permissions(&nar_nix, std::fs::Permissions::from_mode(0o755)).expect("executable mode");
    }
    let nar_verifier = super::super::process::Verifier {
        nix: &nar_nix,
        public_key: "operator:pub-key",
        store_mode: super::super::StoreMode::ReadOnlyLocal,
        daemon_socket: &existing_socket,
    };
    let digests = super::super::store::Store::nar_refs(&nar_verifier, std::slice::from_ref(&output))
        .expect("nar_refs runs in read-only-local mode");
    assert_eq!(digests, vec!["blake3:deadbeef"]);
    let recorded_nar_args = parse_raw_echoed_lines(&std::fs::read(&nar_args).expect("recorded nar args"));
    assert_eq!(recorded_nar_args[1], "nix-command blake3-hashes read-only-local-store");
    assert_eq!(recorded_nar_args[3], "local?read-only=true");
    assert!(recorded_nar_args.iter().any(|arg| arg == "hash"));
}

// r[verify molten.startup_binding.attestation_verification]
#[test]
fn rebuild_fails_closed_without_daemon_store_and_never_spawns_nix() {
    use std::os::unix::fs::PermissionsExt;

    use super::super::store::Store;

    let workspace = crate::test_support::process_workspace("source-rebuild-fail-closed").expect("isolated workspace");
    let sentinel = workspace.join("spawned");
    let nix = workspace.join("nix-sentinel");
    std::fs::write(&nix, format!("#!/bin/sh\nprintf '%s\\n' \"$@\" > \"{}\"\n", sentinel.display()))
        .expect("sentinel verifier script");
    std::fs::set_permissions(&nix, std::fs::Permissions::from_mode(0o755)).expect("executable mode");

    let existing_socket = workspace.join("daemon.sock");
    std::fs::write(&existing_socket, b"").expect("dummy daemon socket");
    let missing_socket = workspace.join("missing.sock");

    let read_only_local = super::super::process::Verifier {
        nix: &nix,
        public_key: "operator:pub-key",
        store_mode: super::super::StoreMode::ReadOnlyLocal,
        daemon_socket: &existing_socket,
    };
    let error = format!(
        "{:?}",
        read_only_local
            .rebuild(super::super::split_fixture::DERIVATION)
            .expect_err("read-only-local denies rebuild")
    );
    assert!(error.contains("source rebuild requires nix daemon store"), "{error}");
    assert!(!sentinel.exists(), "nix must not be spawned when rebuild is denied in read-only-local mode");

    let auto_without_socket = super::super::process::Verifier {
        nix: &nix,
        public_key: "operator:pub-key",
        store_mode: super::super::StoreMode::Auto,
        daemon_socket: &missing_socket,
    };
    let error = format!(
        "{:?}",
        auto_without_socket
            .rebuild(super::super::split_fixture::DERIVATION)
            .expect_err("daemon-absent auto denies rebuild")
    );
    assert!(error.contains("source rebuild requires nix daemon store"), "{error}");
    assert!(!sentinel.exists(), "nix must not be spawned when rebuild is denied in daemon-absent auto mode");

    let auto_with_socket = super::super::process::Verifier {
        nix: &nix,
        public_key: "operator:pub-key",
        store_mode: super::super::StoreMode::Auto,
        daemon_socket: &existing_socket,
    };
    auto_with_socket
        .rebuild(super::super::split_fixture::DERIVATION)
        .expect("auto with daemon socket permits rebuild");
    let recorded = std::fs::read(&sentinel).expect("rebuild invoked nix");
    let args = parse_raw_echoed_lines(&recorded);
    assert_eq!(args[1], "nix-command blake3-hashes");
    assert_eq!(args[3], "daemon");
    assert!(args.iter().any(|arg| arg == "--rebuild"));
}

#[test]
fn trust_deserialization_defaults_store_mode_and_denies_unknown_fields() {
    let base_selection = serde_json::json!({
        "binding_ref": "blake3:binding",
        "policy_ref": "blake3:policy",
        "profile_ref": "blake3:profile",
    });

    let omitted = serde_json::json!({
        "schema": "molten-node-source-trust-v1",
        "nix": "/nix/store/nix/bin/nix",
        "output": "/nix/store/output",
        "public_key": "operator:pub",
        "selection": base_selection,
    });
    let parsed: super::super::Trust = serde_json::from_value(omitted).expect("omitted store_mode defaults to auto");
    assert_eq!(parsed.store_mode, super::super::StoreMode::Auto);

    for (raw, expected) in [
        ("auto", super::super::StoreMode::Auto),
        ("daemon", super::super::StoreMode::Daemon),
        ("read-only-local", super::super::StoreMode::ReadOnlyLocal),
    ] {
        let explicit = serde_json::json!({
            "schema": "molten-node-source-trust-v1",
            "nix": "/nix/store/nix/bin/nix",
            "output": "/nix/store/output",
            "public_key": "operator:pub",
            "selection": base_selection,
            "store_mode": raw,
        });
        let parsed: super::super::Trust = serde_json::from_value(explicit).expect("explicit store_mode parses");
        assert_eq!(parsed.store_mode, expected);
    }

    let invalid_mode = serde_json::json!({
        "schema": "molten-node-source-trust-v1",
        "nix": "/nix/store/nix/bin/nix",
        "output": "/nix/store/output",
        "public_key": "operator:pub",
        "selection": base_selection,
        "store_mode": "writable-local",
    });
    assert!(serde_json::from_value::<super::super::Trust>(invalid_mode).is_err());

    let unknown_field = serde_json::json!({
        "schema": "molten-node-source-trust-v1",
        "nix": "/nix/store/nix/bin/nix",
        "output": "/nix/store/output",
        "public_key": "operator:pub",
        "selection": base_selection,
        "unexpected": true,
    });
    assert!(serde_json::from_value::<super::super::Trust>(unknown_field).is_err());
}
