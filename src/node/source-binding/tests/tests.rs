// r[verify molten.audit_f02.validation]
// r[verify molten.audit_f02.candidate_binding]
// r[verify molten.audit_f02.real_evidence]
#[test]
fn normal_startup_evidence_errors_preserve_active_lock_and_clean_shutdown() {
    for case in ["missing", "read-error", "synthetic"] {
        let workspace =
            crate::test_support::process_workspace(&format!("source-startup-{case}")).expect("isolated node root");
        std::fs::create_dir(workspace.join("control")).expect("control directory");
        let protected = [
            "control/node.lock.preserves",
            "shutdown-receipt.preserves",
            "startup-receipt.preserves",
        ];
        for path in protected {
            std::fs::write(workspace.join(path), format!("prior-{path}")).expect("existing lifecycle evidence");
        }
        let trust = workspace.join("source-gate-trust.json");
        match case {
            "read-error" => std::fs::create_dir(&trust).expect("unreadable regular-file input"),
            "synthetic" => {
                std::fs::write(&trust, br#"{"schema":"explicit-test-fixture"}"#).expect("synthetic trust carrier")
            }
            _ => {}
        }
        let root = crate::node_state::DirectoryRoot::open_existing(&workspace).expect("root capability");
        super::super::run_local_with_root(&root).expect_err("normal startup fails closed");
        for path in protected {
            assert_eq!(
                std::fs::read(workspace.join(path)).expect("preserved evidence"),
                format!("prior-{path}").as_bytes()
            );
        }
        assert!(!workspace.join("receipts").exists(), "source denial cannot prepare adapter effects");
        assert!(!workspace.join("source-binding-validation.preserves").exists());
    }
}

// r[verify molten.startup_binding.authentication]
#[test]
fn verifier_process_executes_the_selected_binary_under_valid_bounds() {
    use std::os::unix::fs::PermissionsExt;
    let workspace = crate::test_support::process_workspace("source-verifier-process").expect("isolated workspace");
    let verifier = workspace.join("verifier");
    std::fs::write(&verifier, "#!/bin/sh\nprintf 'verified %s' \"$#\"\n").expect("stand-in verifier executable");
    std::fs::set_permissions(&verifier, std::fs::Permissions::from_mode(0o755)).expect("executable mode");
    let trust = super::Trust {
        schema: "molten-node-source-trust-v1".to_owned(),
        nix: verifier,
        output: workspace.join("output"),
        public_key: "experimental:key".to_owned(),
        selection: molten_core::startup_binding::Selection {
            binding_ref: String::new(),
            policy_ref: String::new(),
            profile_ref: String::new(),
        },
        store_mode: super::StoreMode::Auto,
    };
    // The real process boundary must accept its own limits; only the program's exit decides.
    let stdout = trust.verifier().run(&["path-info", "--json"], &trust.output).expect("verifier process executes");
    assert!(stdout.starts_with(b"verified "), "{}", String::from_utf8_lossy(&stdout));
}

// r[verify molten.startup_binding.authentication]
// r[verify molten.startup_binding.runtime_closure]
#[test]
fn path_info_requires_the_selected_signature_and_returns_the_recorded_closure() {
    let output = std::path::Path::new(super::split_fixture::RUNTIME);
    let row = |signatures: serde_json::Value| {
        let mut rows = serde_json::Map::new();
        rows.insert(super::split_fixture::RUNTIME.into(), serde_json::json!({ "ca": null, "signatures": signatures }));
        rows.insert(super::split_fixture::GLIBC.into(), serde_json::json!({ "ca": null, "signatures": [] }));
        serde_json::to_vec(&rows).expect("path-info JSON")
    };
    let mut closure =
        super::process::authenticated_closure(&row(serde_json::json!(["operator:sig"])), output, "operator:pub")
            .expect("signed by the selected key");
    closure.sort();
    assert_eq!(closure, [super::split_fixture::GLIBC, super::split_fixture::RUNTIME]);
    let other = super::process::authenticated_closure(&row(serde_json::json!(["other:sig"])), output, "operator:pub");
    assert!(format!("{:?}", other.expect_err("other signer")).contains("independently selected key"));
    let unsigned = super::process::authenticated_closure(&row(serde_json::Value::Null), output, "operator:pub");
    assert!(format!("{:?}", unsigned.expect_err("unsigned")).contains("no real signatures"));
}

// r[verify molten.startup_binding.authentication]
#[test]
fn closure_cache_rejects_stale_and_malformed_entries() {
    let workspace = crate::test_support::process_workspace("source-closure-cache").expect("isolated node root");
    let root = crate::node_state::DirectoryRoot::open_existing(&workspace).expect("root capability");
    assert!(!super::closure_cache::is_valid(&root, "key-a"));
    super::closure_cache::record(&root, "key-a");
    assert!(super::closure_cache::is_valid(&root, "key-a"));
    assert!(!super::closure_cache::is_valid(&root, "key-b"));
    std::fs::write(workspace.join("cache/source-closure-validation.json"), b"{").expect("malformed cache");
    assert!(!super::closure_cache::is_valid(&root, "key-a"));
}

fn trust_for(output: &std::path::Path, public_key: &str) -> super::Trust {
    super::Trust {
        schema: "molten-node-source-trust-v1".to_owned(),
        nix: output.join("nix"),
        output: output.to_path_buf(),
        public_key: public_key.to_owned(),
        selection: molten_core::startup_binding::Selection {
            binding_ref: String::new(),
            policy_ref: String::new(),
            profile_ref: String::new(),
        },
        store_mode: super::StoreMode::Auto,
    }
}

#[test]
fn closure_cache_key_binds_every_measurement_input() {
    let workspace = crate::test_support::process_workspace("source-closure-cache-key").expect("isolated workspace");
    let output_path = workspace.join("output");
    std::fs::create_dir(&output_path).expect("output directory");
    let profile = &molten_core::startup_binding::closure::RUNTIME;
    std::fs::write(output_path.join(profile.file), b"closure").expect("closure input");
    for role in profile.roles {
        std::fs::write(output_path.join(format!("{role}-closure")), role.as_bytes()).expect("graph input");
    }
    let output = cap_std::fs::Dir::open_ambient_dir(&output_path, cap_std::ambient_authority()).expect("output dir");
    let trust = trust_for(&output_path, "key:a");
    let key = |trust: &super::Trust, binding: &str, executing: &str| {
        super::closure_cache::key(&output, trust, profile, binding, executing).expect("key")
    };
    let base = key(&trust, "binding-a", "executing-a");
    assert_ne!(base, key(&trust, "binding-b", "executing-a"));
    assert_ne!(base, key(&trust, "binding-a", "executing-b"));
    assert_ne!(base, key(&trust_for(&output_path, "key:b"), "binding-a", "executing-a"));
    std::fs::write(output_path.join(profile.file), b"changed").expect("changed closure input");
    assert_ne!(base, key(&trust, "binding-a", "executing-a"));
    std::fs::write(output_path.join("candidate-runtime-closure"), b"changed").expect("changed graph input");
    assert_ne!(base, key(&trust, "binding-a", "executing-a"));
}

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

// r[verify molten.startup_binding.authentication]
#[test]
fn store_mode_auto_uses_daemon_when_socket_exists_and_read_only_local_when_absent() {
    let workspace = crate::test_support::process_workspace("source-store-mode-auto").expect("isolated workspace");
    let nix = write_arg_echo_verifier(&workspace, "nix-echo");
    let output = workspace.join("output");
    let existing_socket = workspace.join("daemon.sock");
    std::fs::write(&existing_socket, b"").expect("dummy daemon socket");
    let missing_socket = workspace.join("missing.sock");

    let with_socket = super::process::Verifier {
        nix: &nix,
        public_key: "operator:pub-key-123",
        store_mode: super::StoreMode::Auto,
        daemon_socket: &existing_socket,
    };
    let daemon_args =
        parse_raw_echoed_lines(&with_socket.run(&["path-info", "--json"], &output).expect("auto with socket runs"));
    assert_eq!(daemon_args, vec![
        "--extra-experimental-features",
        "nix-command blake3-hashes",
        "--store",
        "daemon",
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
        "path-info",
        "--json",
        output.to_str().expect("UTF-8 output path"),
    ]);

    let without_socket = super::process::Verifier {
        nix: &nix,
        public_key: "operator:pub-key-123",
        store_mode: super::StoreMode::Auto,
        daemon_socket: &missing_socket,
    };
    let local_args = parse_raw_echoed_lines(
        &without_socket
            .run(&["store", "verify", "--sigs-needed", "1"], &output)
            .expect("auto without socket runs"),
    );
    assert_eq!(local_args, vec![
        "--extra-experimental-features",
        "nix-command blake3-hashes read-only-local-store",
        "--store",
        "local?read-only=true",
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
        "store",
        "verify",
        "--sigs-needed",
        "1",
        output.to_str().expect("UTF-8 output path"),
    ]);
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

    let forced_daemon = super::process::Verifier {
        nix: &nix,
        public_key: "operator:pub-key",
        store_mode: super::StoreMode::Daemon,
        daemon_socket: &missing_socket,
    };
    let daemon_args = parse_raw_echoed_lines(
        &forced_daemon.run(&["path-info"], &output).expect("explicit daemon runs with absent socket"),
    );
    assert_eq!(daemon_args[0], "--extra-experimental-features");
    assert_eq!(daemon_args[1], "nix-command blake3-hashes");
    assert_eq!(daemon_args[2], "--store");
    assert_eq!(daemon_args[3], "daemon");

    let forced_local = super::process::Verifier {
        nix: &nix,
        public_key: "operator:pub-key",
        store_mode: super::StoreMode::ReadOnlyLocal,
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
    let nar_verifier = super::process::Verifier {
        nix: &nar_nix,
        public_key: "operator:pub-key",
        store_mode: super::StoreMode::ReadOnlyLocal,
        daemon_socket: &existing_socket,
    };
    let digests = super::store::Store::nar_refs(&nar_verifier, std::slice::from_ref(&output))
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

    use super::store::Store;

    let workspace = crate::test_support::process_workspace("source-rebuild-fail-closed").expect("isolated workspace");
    let sentinel = workspace.join("spawned");
    let nix = workspace.join("nix-sentinel");
    std::fs::write(&nix, format!("#!/bin/sh\nprintf '%s\\n' \"$@\" > \"{}\"\n", sentinel.display()))
        .expect("sentinel verifier script");
    std::fs::set_permissions(&nix, std::fs::Permissions::from_mode(0o755)).expect("executable mode");

    let existing_socket = workspace.join("daemon.sock");
    std::fs::write(&existing_socket, b"").expect("dummy daemon socket");
    let missing_socket = workspace.join("missing.sock");

    let read_only_local = super::process::Verifier {
        nix: &nix,
        public_key: "operator:pub-key",
        store_mode: super::StoreMode::ReadOnlyLocal,
        daemon_socket: &existing_socket,
    };
    let error = format!(
        "{:?}",
        read_only_local
            .rebuild(super::split_fixture::DERIVATION)
            .expect_err("read-only-local denies rebuild")
    );
    assert!(error.contains("source rebuild requires nix daemon store"), "{error}");
    assert!(!sentinel.exists(), "nix must not be spawned when rebuild is denied in read-only-local mode");

    let auto_without_socket = super::process::Verifier {
        nix: &nix,
        public_key: "operator:pub-key",
        store_mode: super::StoreMode::Auto,
        daemon_socket: &missing_socket,
    };
    let error = format!(
        "{:?}",
        auto_without_socket
            .rebuild(super::split_fixture::DERIVATION)
            .expect_err("daemon-absent auto denies rebuild")
    );
    assert!(error.contains("source rebuild requires nix daemon store"), "{error}");
    assert!(!sentinel.exists(), "nix must not be spawned when rebuild is denied in daemon-absent auto mode");

    let auto_with_socket = super::process::Verifier {
        nix: &nix,
        public_key: "operator:pub-key",
        store_mode: super::StoreMode::Auto,
        daemon_socket: &existing_socket,
    };
    auto_with_socket
        .rebuild(super::split_fixture::DERIVATION)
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
    let parsed: super::Trust = serde_json::from_value(omitted).expect("omitted store_mode defaults to auto");
    assert_eq!(parsed.store_mode, super::StoreMode::Auto);

    for (raw, expected) in [
        ("auto", super::StoreMode::Auto),
        ("daemon", super::StoreMode::Daemon),
        ("read-only-local", super::StoreMode::ReadOnlyLocal),
    ] {
        let explicit = serde_json::json!({
            "schema": "molten-node-source-trust-v1",
            "nix": "/nix/store/nix/bin/nix",
            "output": "/nix/store/output",
            "public_key": "operator:pub",
            "selection": base_selection,
            "store_mode": raw,
        });
        let parsed: super::Trust = serde_json::from_value(explicit).expect("explicit store_mode parses");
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
    assert!(serde_json::from_value::<super::Trust>(invalid_mode).is_err());

    let unknown_field = serde_json::json!({
        "schema": "molten-node-source-trust-v1",
        "nix": "/nix/store/nix/bin/nix",
        "output": "/nix/store/output",
        "public_key": "operator:pub",
        "selection": base_selection,
        "unexpected": true,
    });
    assert!(serde_json::from_value::<super::Trust>(unknown_field).is_err());
}

/// Test-only accepted source over the synthetic gate receipt; no producer is authenticated.
pub(in super::super) fn fixture() -> crate::failures::Result<super::Accepted> {
    let gate_value = crate::quality::synthetic_clean_octet_gate_receipt_for_tests()?;
    let gate_ref = crate::codec::canonical_hash(&gate_value)?;
    let validation_value = crate::codec::record("node-source-fixture-validation-v1", vec![
        crate::codec::string("explicit-test-only-no-producer-authentication"),
        crate::codec::string(&gate_ref),
    ]);
    let validation_ref = crate::codec::canonical_hash(&validation_value)?;
    Ok(super::Accepted {
        binding_ref: validation_ref.clone(),
        gate_ref,
        gate_value,
        validation_ref,
        validation_value,
    })
}
