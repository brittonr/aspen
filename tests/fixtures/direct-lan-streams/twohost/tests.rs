use std::os::unix::ffi::OsStrExt;

use crate::*;

type Mutation = fn(&mut twohost::settings::RunSpec);

fn sample() -> twohost::settings::RunSpec {
    twohost::settings::RunSpec {
        schema: twohost::settings::SCHEMA.to_owned(),
        remote_ssh_target: "aspen3-1".to_owned(),
        remote_binary: "/srv/two-host/bin/directlanstreams".into(),
        remote_root: "/srv/two-host/runs".into(),
        listener_ip: std::net::Ipv4Addr::new(192, 168, 1, 252).into(),
        client_ip: std::net::Ipv4Addr::new(192, 168, 1, 132).into(),
        listener_port: 47_390,
        listener_key: "/srv/two-host/listener.key".into(),
        client_key: "/srv/two-host/client.key".into(),
        relay: "disabled".to_owned(),
        discovery: "disabled".to_owned(),
        source_revision: "0123456789abcdef0123456789abcdef01234567".to_owned(),
        build_ref: "directlanstreams test binary".to_owned(),
        evidence_dir: "/srv/two-host/evidence".into(),
    }
}

fn settings_document() -> serde_json::Value {
    serde_json::json!({
        "schema": twohost::settings::SCHEMA,
        "remote_ssh_target": "aspen3-1",
        "remote_binary": "/srv/two-host/bin/directlanstreams",
        "remote_root": "/srv/two-host/runs",
        "listener_ip": "192.168.1.252",
        "client_ip": "192.168.1.132",
        "listener_port": 47390,
        "listener_key": "/srv/two-host/listener.key",
        "client_key": "/srv/two-host/client.key",
        "relay": "disabled",
        "discovery": "disabled",
        "source_revision": "0123456789abcdef0123456789abcdef01234567",
        "build_ref": "directlanstreams test binary",
        "evidence_dir": "/srv/two-host/evidence",
    })
}

#[test]
fn two_host_settings_accept_explicit_lan_configuration() {
    assert_eq!(twohost::settings::validate(&sample()), Ok(()));
}

#[test]
fn two_host_settings_deny_wildcard_shared_or_implicit_configuration() {
    let denials: [(Mutation, &str); 15] = [
        (|s| s.schema = "v0".to_owned(), "two-host-settings-schema"),
        (|s| s.relay = "default".to_owned(), "two-host-relay-not-disabled"),
        (|s| s.discovery = "mdns".to_owned(), "two-host-discovery-not-disabled"),
        (
            |s| s.listener_ip = std::net::Ipv4Addr::UNSPECIFIED.into(),
            "two-host-listener-ip-not-explicit-unicast",
        ),
        (
            |s| s.listener_ip = std::net::Ipv4Addr::LOCALHOST.into(),
            "two-host-listener-ip-not-explicit-unicast",
        ),
        (
            |s| s.client_ip = std::net::Ipv4Addr::new(224, 0, 0, 1).into(),
            "two-host-client-ip-not-explicit-unicast",
        ),
        (
            |s| s.client_ip = std::net::Ipv6Addr::new(0xfe80, 0, 0, 0, 0, 0, 0, 1).into(),
            "two-host-client-ip-not-explicit-unicast",
        ),
        (|s| s.client_ip = s.listener_ip, "two-host-ips-not-distinct"),
        (
            |s| s.client_ip = std::net::Ipv6Addr::new(0xfd00, 0, 0, 0, 0, 0, 0, 1).into(),
            "two-host-ip-family-mismatch",
        ),
        (|s| s.listener_port = 0, "two-host-port-not-fixed"),
        (|s| s.remote_ssh_target = "-oProxyCommand=sh".to_owned(), "two-host-remote-target"),
        (|s| s.client_key = "client.key".into(), "two-host-path-not-absolute-utf8"),
        (|s| s.evidence_dir = "evidence".into(), "two-host-path-not-absolute-utf8"),
        (|s| s.source_revision = "molten".to_owned(), "two-host-source-revision"),
        (|s| s.build_ref = " ".to_owned(), "two-host-build-ref"),
    ];
    for (mutate, issue) in denials {
        let mut settings = sample();
        mutate(&mut settings);
        assert_eq!(twohost::settings::validate(&settings), Err(issue));
    }
}

#[test]
fn two_host_settings_load_requires_every_field_and_no_extras() -> TestResult {
    let workspace = test_support::process_workspace("two-host-settings")?;
    let path = workspace.join("settings.json");
    let mut document = settings_document();
    std::fs::write(&path, serde_json::to_vec(&document)?)?;
    assert_eq!(twohost::settings::load(&path)?.listener_port, 47_390);
    document["relay_url"] = "https://relay.invalid".into();
    std::fs::write(&path, serde_json::to_vec(&document)?)?;
    assert!(twohost::settings::load(&path).is_err(), "unknown relay setting was ignored");
    let mut missing = settings_document();
    missing.as_object_mut().ok_or("settings document")?.remove("listener_port");
    std::fs::write(&path, serde_json::to_vec(&missing)?)?;
    assert!(twohost::settings::load(&path).is_err(), "missing port was defaulted");
    Ok(())
}

fn write_secret(path: &std::path::Path, bytes: &[u8], mode: u32) -> TestResult {
    std::fs::write(path, bytes)?;
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode))?;
    Ok(())
}

#[test]
fn two_host_role_reads_only_its_own_matching_private_secret() -> TestResult {
    let workspace = test_support::process_workspace("two-host-secret")?;
    let path = workspace.join("listener.key");
    write_secret(&path, &[0x11; 32], 0o600)?;
    let client = iroh::SecretKey::from_bytes(&[0x22; 32]).public().to_string();
    let mut role = Placement::same_host(std::net::Ipv4Addr::LOCALHOST.into()).listener_config("positive", &workspace);
    role.secret_path = Some(path.clone());
    role.identities = Some(config::Identities {
        listener: iroh::SecretKey::from_bytes(&[0x11; 32]).public().to_string(),
        client: client.clone(),
    });
    assert_eq!(config::secret_for(&role, false)?, [0x11; 32]);
    assert_eq!(config::peer_for(&role, false, 1)?.endpoint_id, client);
    assert!(config::secret_for(&role, true).is_err(), "listener secret accepted as the client identity");
    let identities = role.identities.take();
    assert!(config::secret_for(&role, false).is_err(), "secret used without exchanged identities");
    role.identities = identities;
    write_secret(&path, &[0x11; 31], 0o600)?;
    assert!(config::secret_for(&role, false).is_err(), "short secret accepted");
    write_secret(&path, &[0x11; 32], 0o640)?;
    assert!(config::secret_for(&role, false).is_err(), "group-readable secret accepted");
    Ok(())
}

fn listener_observation() -> twohost::identity::HostObservation {
    twohost::identity::HostObservation {
        endpoint_id: "listener-key".to_owned(),
        hostname: "desktop".to_owned(),
        kernel: "6.18.60".to_owned(),
        machine_ref: "machine-a".to_owned(),
        binary_ref: "binary".to_owned(),
    }
}

fn client_observation() -> twohost::identity::HostObservation {
    twohost::identity::HostObservation {
        endpoint_id: "client-key".to_owned(),
        hostname: "aspen3".to_owned(),
        kernel: "6.18.60".to_owned(),
        machine_ref: "machine-b".to_owned(),
        binary_ref: "binary".to_owned(),
    }
}

#[test]
fn two_host_observations_require_distinct_machines_keys_and_one_binary() {
    let listener = listener_observation();
    assert_eq!(twohost::identity::require_distinct(&listener, &client_observation()), Ok(()));
    let denials: [(fn(&mut twohost::identity::HostObservation), &str); 4] = [
        (|c| c.endpoint_id = "listener-key".to_owned(), "two-host-keys-not-independent"),
        (|c| c.machine_ref = "machine-a".to_owned(), "two-host-same-machine"),
        (|c| c.hostname = "desktop".to_owned(), "two-host-same-hostname"),
        (|c| c.binary_ref = "other".to_owned(), "two-host-binary-mismatch"),
    ];
    for (mutate, issue) in denials {
        let mut client = client_observation();
        mutate(&mut client);
        assert_eq!(twohost::identity::require_distinct(&listener, &client), Err(issue));
    }
}

#[test]
fn two_host_observation_round_trips_canonically() -> TestResult {
    let observed = listener_observation();
    let bytes = molten::codec::canonical_bytes(&observed.value())?;
    assert_eq!(twohost::identity::HostObservation::parse(&bytes)?, observed);
    let other = molten::codec::canonical_bytes(&molten::codec::record("other", vec![]))?;
    assert!(twohost::identity::HostObservation::parse(&other).is_err());
    Ok(())
}

struct EvidenceSpec<'a> {
    peer: &'a str,
    delivery: &'a str,
    path: &'a str,
}

fn evidence(spec: EvidenceSpec<'_>) -> TestResult<Vec<u8>> {
    let mut fields: Vec<preserves::IOValue> =
        (0..31).map(|index| molten::codec::string(format!("field-{index}"))).collect();
    fields[6] = molten::codec::string(spec.peer);
    fields[12] = molten::codec::string(spec.delivery);
    fields[13] = molten::codec::string("clean");
    fields[14] = molten::codec::string(spec.path);
    for index in [10, 15, 16, 17, 18, 19, 20, 21, 22] {
        fields[index] = molten::codec::u64_value(index as u64);
    }
    let value = molten::codec::record(twohost::manifest::EVIDENCE_LABEL, fields);
    Ok(molten::codec::canonical_bytes(&value)?)
}

fn identities() -> config::Identities {
    config::Identities {
        listener: "listener-key".to_owned(),
        client: "client-key".to_owned(),
    }
}

fn observe(
    listener: TestResult<Vec<u8>>,
    client: Option<TestResult<Vec<u8>>>,
) -> TestResult<twohost::manifest::CaseRecord> {
    let artifacts = CaseArtifacts {
        listener: Some(listener?),
        client: client.transpose()?,
    };
    Ok(twohost::manifest::CaseRecord::observe("positive", Ok(artifacts), 40, &identities(), &[]))
}

#[test]
fn two_host_manifest_binds_hosts_path_bytes_and_case_results() -> TestResult {
    let passed = observe(
        evidence(EvidenceSpec {
            peer: "client-key",
            delivery: "delivered",
            path: "direct-ip",
        }),
        Some(evidence(EvidenceSpec {
            peer: "listener-key",
            delivery: "delivered",
            path: "direct-ip",
        })),
    )?;
    assert!(passed.is_passed());
    let redactions = [("/srv/two-host/runs".to_owned(), "<client-root>")];
    let error = "role failed in /srv/two-host/runs/slow".into();
    let failed = twohost::manifest::CaseRecord::observe("slow", Err(error), 0, &identities(), &redactions);
    assert_eq!(failed.failure.as_deref(), Some("role failed in <client-root>/slow"));
    let settings = sample();
    let listener = listener_observation();
    let client = client_observation();
    let cases = [passed, failed];
    let value = twohost::manifest::value(&twohost::manifest::Run {
        settings: &settings,
        run_id: "two-host-1",
        listener: &listener,
        client: &client,
        cases: &cases,
        started_ms: 1,
        finished_ms: 2,
    });
    let bytes = molten::codec::canonical_bytes(&value)?;
    assert_eq!(molten::codec::parse_canonical_bytes(&bytes)?, value);
    let text = molten::codec::to_text(&value)?;
    let digest = twohost::manifest::text_ref;
    for needle in [
        "\"direct-ip\" \"relay-disabled\" \"discovery-disabled\" \"explicit-unicast-bind\" 47390>".to_owned(),
        format!(
            "<host \"listener\" \"listener-key\" \"{}\" \"machine-a\" \"6.18.60\" <address \"private-ipv4\" \"{}\" 47390>>",
            digest("desktop"),
            digest("192.168.1.252:47390"),
        ),
        format!(
            "<host \"client\" \"client-key\" \"{}\" \"machine-b\" \"6.18.60\" <address \"private-ipv4\" \"{}\" \"ephemeral\">>",
            digest("aspen3"),
            digest("192.168.1.132"),
        ),
        "<case \"slow\" \"failed\" \"role failed in <client-root>/slow\" 0 <no-evidence> <no-evidence>>".to_owned(),
        "<totals 2 1 1 31 21>".to_owned(),
        "\"not-kiln-or-cloud-hypervisor-qualification\"".to_owned(),
    ] {
        assert!(text.contains(&needle), "manifest lacks {needle}: {text}");
    }
    // Published evidence carries no host names, LAN addresses or host-local paths.
    for host_material in ["/srv/two-host/runs", "192.168.", "desktop", "aspen3"] {
        assert!(!text.contains(host_material), "manifest published {host_material}");
    }
    Ok(())
}

#[test]
fn two_host_address_classes_name_scope_without_the_address() {
    let classes = [
        (std::net::Ipv4Addr::new(192, 168, 1, 252).into(), "private-ipv4"),
        (std::net::Ipv4Addr::new(100, 108, 13, 4).into(), "shared-ipv4"),
        (std::net::Ipv4Addr::new(100, 128, 0, 1).into(), "public-ipv4"),
        (std::net::Ipv6Addr::new(0xfd00, 0, 0, 0, 0, 0, 0, 1).into(), "unique-local-ipv6"),
        (std::net::Ipv6Addr::new(0x2001, 0xdb8, 0, 0, 0, 0, 0, 1).into(), "global-ipv6"),
    ];
    for (ip, class) in classes {
        assert_eq!(twohost::manifest::address_class(ip), class);
    }
}

#[test]
fn two_host_manifest_rejects_foreign_peer_or_non_direct_delivery() -> TestResult {
    let foreign = observe(
        evidence(EvidenceSpec {
            peer: "intruder-key",
            delivery: "delivered",
            path: "direct-ip",
        }),
        None,
    )?;
    assert!(foreign.failure.as_deref().is_some_and(|failure| failure.contains("other host")));
    let loopback = observe(
        evidence(EvidenceSpec {
            peer: "client-key",
            delivery: "delivered",
            path: "direct-loopback",
        }),
        None,
    )?;
    assert!(loopback.failure.as_deref().is_some_and(|failure| failure.contains("direct-ip")));
    let denied = observe(
        evidence(EvidenceSpec {
            peer: "not-authenticated",
            delivery: "not-delivered",
            path: "unavailable",
        }),
        None,
    )?;
    assert!(denied.is_passed());
    let not_evidence = molten::codec::canonical_bytes(&molten::codec::record("other", vec![]))?;
    assert!(twohost::manifest::summarize(&not_evidence).is_err());
    Ok(())
}

#[test]
fn two_host_shell_quoting_keeps_paths_single_words() -> TestResult {
    assert_eq!(twohost::remote::quote(std::path::Path::new("/srv/it's here"))?, r"'/srv/it'\''s here'");
    let invalid = std::path::Path::new(std::ffi::OsStr::from_bytes(&[b'/', 0xff]));
    assert!(twohost::remote::quote(invalid).is_err());
    assert!(twohost::remote::quote(std::path::Path::new(r"/srv/a\'b")).is_err(), "fish reads \\' as an escape");
    Ok(())
}
