use super::*;

#[test]
fn mesh_relay_policy_admits_valid_https_self_hosted_urls() {
    let policy = MeshRelayPolicy::self_hosted(vec![
        "https://relay.aspen.internal/".to_owned(),
        "https://relay-2.aspen.internal:8443/mesh-relay-v1".to_owned(),
        "https://[2001:db8::1]:443".to_owned(),
    ])
    .expect("valid https self-hosted relay URLs must be admitted");
    assert!(policy.is_enabled());
    assert_eq!(policy.relay_urls(), &[
        "https://relay.aspen.internal".to_owned(),
        "https://relay-2.aspen.internal:8443/mesh-relay-v1".to_owned(),
        "https://[2001:db8::1]:443".to_owned(),
    ]);
    assert!(!MeshRelayPolicy::disabled().is_enabled());
    assert!(MeshRelayPolicy::disabled().validate().expect("disabled validates").is_empty());
}

#[test]
fn mesh_relay_policy_rejects_empty_http_malformed_and_duplicate_urls_fail_closed() {
    assert!(MeshRelayPolicy::self_hosted(Vec::new()).is_err());

    for bad in [
        "",
        "   ",
        "http://relay.aspen.internal",
        "HTTPS://relay.aspen.internal",
        "ws://relay.aspen.internal",
        "wss://relay.aspen.internal",
        "https://",
        "https:///path",
        "https://user:pass@relay.aspen.internal",
        "https://relay.aspen.internal?token=abc",
        "https://relay.aspen.internal#frag",
        "https://relay.aspen.internal:0",
        "https://relay.aspen.internal:99999",
        "https://-bad.aspen.internal",
        "https://bad..aspen.internal",
        "https://relay.aspen.internal/../secret",
        "https://relay.aspen.internal/%2e%2e/secret",
        "https://relay.aspen.internal/%2Fsecret",
        "https://999.999.999.999",
        "https://127.0.0.256:8443",
        "https://relay with space.internal",
        "https://[not-ipv6]:443",
    ] {
        assert!(
            MeshRelayPolicy::self_hosted(vec![bad.to_owned()]).is_err(),
            "expected invalid relay URL to fail closed: {bad:?}"
        );
    }

    assert!(
        MeshRelayPolicy::self_hosted(vec![
            "https://Relay.Aspen.Internal/".to_owned(),
            "https://relay.aspen.internal".to_owned(),
        ])
        .is_err(),
        "case-insensitive duplicate canonical relay URLs must fail closed"
    );

    let too_many: Vec<String> =
        (0..=MAX_SELF_HOSTED_RELAY_URLS).map(|i| format!("https://relay-{i}.aspen.internal")).collect();
    assert!(MeshRelayPolicy::self_hosted(too_many).is_err(), "over-bound relay URL list must fail closed");
}
