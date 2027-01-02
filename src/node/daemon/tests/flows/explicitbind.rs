// Explicit live Iroh bind addresses: opt-in, validated, advertised exactly, admission unchanged.

const EXPLICIT_HOST: std::net::Ipv4Addr = std::net::Ipv4Addr::new(127, 0, 0, 2);

/// A claimed address on the explicit loopback host. Hold the claim until the test ends, so no other
/// socket takes the address before the endpoint binds it; the claim probes the port free on that
/// host over TCP and UDP and keeps every other claimant off the port on every loopback address.
fn explicit_address() -> (std::net::SocketAddr, crate::test_loopback::PortClaims) {
    crate::test_loopback::claim_address(EXPLICIT_HOST).expect("claimed explicit address")
}

fn listener_input(
    root: &std::path::Path,
    bind_addr: std::net::SocketAddr,
) -> super::super::super::vocabulary::requests::ControlLiveServeInput<'_> {
    super::super::super::vocabulary::requests::ControlLiveServeInput {
        state_root: root,
        topic: super::super::super::vocabulary::settings::DEFAULT_CONTROL_INGRESS_TOPIC,
        max_events: 8,
        event_timeout_ms: 5_000,
        max_requests_per_tick: 1,
        supervisor_policy_value: None,
        bind_addr: Some(bind_addr),
    }
}

/// Serves one explicit-address listener while `from_peer` sends from another explicit address.
fn serve_explicit_pair(
    from_peer: &'static str,
) -> (
    std::path::PathBuf,
    std::net::SocketAddr,
    super::super::super::access::entitlements::ControlLiveTicket,
    super::super::super::vocabulary::transits::ControlLiveSend,
    super::super::super::vocabulary::transits::ControlLiveServe,
) {
    let runtime = tokio::runtime::Builder::new_multi_thread().enable_all().build().expect("runtime");
    let (root, _identity) = super::super::flows::transfers::init_send_case();
    let (listener_addr, _listener_claim) = explicit_address();
    let input = listener_input(&root, listener_addr);
    runtime.block_on(async {
        let bound = super::super::super::listen::attach::bind_control_live_listener(&input)
            .await
            .expect("explicit listener");
        let ticket = super::super::super::access::issuance::parse_control_live_ticket(bound.live_ticket_value())
            .expect("ticket");
        let material = super::super::flows::transfers::send_material(&root, &ticket);
        let mut send_input = super::super::flows::transfers::build_send_input(&root, &ticket, &material);
        send_input.from_peer = from_peer;
        let (sender_addr, _sender_claim) = explicit_address();
        send_input.bind_addr = Some(sender_addr);
        let (served, sent) = tokio::join!(bound.serve(), async {
            tokio::time::sleep(std::time::Duration::from_millis(200)).await;
            super::super::super::online::sending::send_control_live_ingress(&send_input).await
        });
        let sent = sent.expect("explicit send");
        let served = served.expect("explicit listener serve");
        debug_assert!(!sent.send_receipt_ref.is_empty());
        debug_assert!(!served.listener_receipt_ref.is_empty());
        (root.clone(), listener_addr, ticket, sent, served)
    })
}

#[test]
fn explicit_listener_and_sender_carry_a_live_send_on_the_advertised_address() {
    let (_root, listener_addr, ticket, sent, served) = serve_explicit_pair("peer:external-send");
    assert_eq!(ticket.address_refs, vec![format!("ip:{listener_addr}")], "the ticket advertises exactly the bind");
    let send = super::super::super::records::receipts::parse_control_live_send_receipt(&sent.send_receipt_value)
        .expect("send receipt");
    assert_eq!(send.decision, "pass", "{:?}", send.diagnostics);
    assert_eq!(served.transport_receipt_refs.len(), 1, "the explicit listener received the send");
    assert_eq!(served.service.processed_request_refs.len(), 1);
}

#[test]
fn explicit_listener_still_refuses_an_unadmitted_peer() {
    let (root, _listener_addr, _ticket, sent, served) = serve_explicit_pair("peer:not-admitted");
    assert!(served.service.processed_request_refs.is_empty(), "an unadmitted peer's request is never processed");
    let send = super::super::super::records::receipts::parse_control_live_send_receipt(&sent.send_receipt_value)
        .expect("send receipt");
    let receipts = root.join("control/iroh-ingress/receipts");
    let has_admitted_receive = std::fs::read_dir(&receipts).into_iter().flatten().flatten().any(|entry| {
        let name = entry.file_name().to_string_lossy().into_owned();
        name.ends_with(".live-receive.receipt.preserves")
            && std::fs::read_to_string(entry.path()).is_ok_and(|text| text.contains("<decision \"pass\">"))
    });
    let is_refused = send.decision != "pass" || !has_admitted_receive;
    assert!(is_refused, "an unadmitted peer must not be received as admitted");
}

#[test]
fn explicit_bind_refuses_wildcard_multicast_port_zero_and_malformed_addresses() {
    for refused in [
        "0.0.0.0:7000",
        "[::]:7000",
        "224.0.0.1:7000",
        "127.0.0.2:0",
        "not-an-address",
        "127.0.0.2",
    ] {
        assert!(
            super::super::super::listen::endpoints::parse_live_bind_address(refused).is_err(),
            "{refused} must be refused"
        );
    }
    let accepted =
        super::super::super::listen::endpoints::parse_live_bind_address("192.168.1.2:47000").expect("explicit address");
    assert_eq!(accepted, std::net::SocketAddr::from(([192, 168, 1, 2], 47000)));
    let runtime = tokio::runtime::Builder::new_multi_thread().enable_all().build().expect("runtime");
    let lookup = iroh::address_lookup::memory::MemoryLookup::new();
    let wildcard = std::net::SocketAddr::from(([0, 0, 0, 0], 7000));
    let bound =
        runtime.block_on(super::super::super::listen::endpoints::live_gossip_endpoint(&lookup, None, Some(wildcard)));
    assert!(bound.is_err(), "a wildcard bind is refused before binding");
}

#[test]
fn live_endpoint_defaults_to_loopback_without_an_explicit_bind() {
    let (root, identity) = super::super::flows::transfers::init_send_case();
    let state_root = crate::node_state::DirectoryRoot::open(&root).expect("open node state root");
    let runtime = tokio::runtime::Builder::new_multi_thread().enable_all().build().expect("runtime");
    let lookup = iroh::address_lookup::memory::MemoryLookup::new();
    let endpoint = runtime
        .block_on(super::super::super::listen::endpoints::live_gossip_endpoint(&lookup, None, None))
        .expect("default endpoint");
    let ticket = super::super::super::listen::endpoints::live_ticket_for_bound_endpoint(
        &state_root,
        &identity,
        super::super::super::vocabulary::settings::DEFAULT_CONTROL_INGRESS_TOPIC,
        &endpoint.addr(),
    )
    .expect("default ticket");
    assert!(!ticket.address_refs.is_empty());
    assert!(
        ticket.address_refs.iter().all(|address| address.starts_with("ip:127.0.0.1:")),
        "{:?}",
        ticket.address_refs
    );
}
