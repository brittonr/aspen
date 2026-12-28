## ADDED Requirements

### Requirement: Versioned pooled QUIC transport multiplexes authenticated streams with unambiguous ACK uncertainty
r[molten.fabric_transport.pooled_multiplexed_mesh] Aspen MUST provide a separately versioned pooled transport profile (`molten-iroh-mesh-pool-v2`, ALPN `molten/mesh-pool/2`) distinct from the legacy echo-frame and `direct-lan` profiles, rejecting mixed-profile peers fail-closed. Its pure core in `molten-core` and shared-runtime `IrohPeerMesh` shell in `crates/molten-transport-shell` MUST reuse authenticated `(EndpointId, Alpn, Generation)` QUIC connections across multiplexed bidirectional and unidirectional streams without spawning per-frame runtimes or threads, carrying compact canonical `(stream_id, sequence, payload_blake3)` ACKs rather than full-payload echoes. A compact ACK establishes only the transport-write boundary (never durable application commit); after possible submission, any absent ACK, wrong-stream ACK, or digest mismatch MUST classify strictly as `Uncertain` (never `Delivered` or retry-safe `NotDelivered`), and unidirectional heartbeat streams MUST NEVER count as consensus quorum acknowledgements.

#### Scenario: Pooled connection multiplexes streams with compact digest ACKs and isolates sibling cancellation
- GIVEN two admitted peers on `molten-iroh-mesh-pool-v2` (`molten/mesh-pool/2`) and the same active generation
- WHEN the sender dispatches concurrent frames across multiple bidirectional streams and cancels one stream mid-transfer
- THEN healthy sibling streams complete with matching compact `(stream_id, sequence, payload_blake3)` ACK receipts over the single pooled QUIC connection
- AND the cancelled stream preserves its pre-write progress marker and classifies strictly as `Uncertain` if submission may have occurred.

#### Scenario: Lost ACK, wrong-stream ACK, digest mismatch, stale generation, or mixed-profile peer fails safely
- GIVEN a peer withholding an ACK after submission, returning an ACK with a mismatched stream ID or `payload_blake3` digest, rotating generation, or attempting to connect using the legacy echo-frame ALPN
- WHEN validation runs
- THEN post-submission ACK anomalies classify strictly as `Uncertain` without silent retry
- AND stale-generation connections are drained and mixed-profile handshakes are denied fail-closed.

### Requirement: Transport and service ingress multiplex bounded concurrency with fault isolation
r[molten.fabric_transport.bounded_concurrent_ingress] `Listener`, `ReplicaIngressPump`, and reliability service `Host::serve_bound` MUST process incoming peer connections and client operations concurrently up to explicit finite `max_connections` and `max_inflight_ops` bounds while preserving per-source `ReceiveGate` rate limits, memory ceilings, `isolate-harness-port-claims` test port reservations, and cancellation uncertainty boundaries. A stalled or malicious peer MUST NOT head-of-line block unrelated healthy peers or clients.

#### Scenario: Slow peer does not stall concurrent healthy peers
- GIVEN a live listener configured with `max_connections >= 4` where peer A stalls mid-handshake or mid-frame
- WHEN peers B and C submit valid frames concurrently
- THEN peers B and C complete within their normal deadline budgets while peer A is bounded and evicted by its own idle/operation timeout.

#### Scenario: Exceeding concurrency or rate bounds denies before expensive work
- GIVEN a listener at its `max_connections` or per-source `ReceiveGate` ceiling
- WHEN an additional connection or frame arrives
- THEN admission refuses or defers it without allocating unbounded queues or invoking protected service handlers.

### Requirement: Opt-in mesh-relay profile enforces per-scope encrypted signed address hints
r[molten.fabric_transport.mesh_relay_and_signed_hints] Aspen MUST keep `molten-iroh-direct-lan-stream-v1` fail-closed with `RelayMode::Disabled`, and MUST provide a separately selected `molten-iroh-mesh-relay-v1` profile admitting operator-allowlisted self-hosted Iroh relays (never public default relays) and per-recipient-scope encrypted `SignedAddressHint` records for admitted-member rebind consumers. Every hint MUST bind `(profile_id, cluster_id, member_id, membership_epoch, generation, allowed_recipient_scope, bounded_addrs, issued_at, expires_at)` and MUST be encrypted exclusively to keys provisioned for `allowed_recipient_scope` via explicit bootstrap and rotated on revocation/epoch change so out-of-scope admitted members and revoked old-key holders cannot decrypt fresh hints; no secondary protocol mounted on the endpoint (including gossip peer data or stock `GossipAddressLookup`) MAY distribute unencrypted peer addresses or bypass `EncryptedSignedHintLookup`. Early-data 0-RTT effects MUST be denied (`RecvStream::is_0rtt()`), address-class/clock-skew bounds MUST be enforced, and hints MUST remain strictly non-authoritative locators with independent per-operation `Connection::remote_id()`, active membership, and UCAN/Basalt authorization.

#### Scenario: Peer reconnects live across address change via self-hosted relay and per-scope encrypted hint
- GIVEN two admitted peers in the same `allowed_recipient_scope` on `molten-iroh-mesh-relay-v1` with a bootstrapped scope key and self-hosted relay
- WHEN the target peer rebinds to a new IP address and publishes a freshly encrypted, validly signed hint for the current membership epoch
- THEN the in-scope sender decrypts and validates the hint, dials the updated locator or admitted relay, authenticates `Connection::remote_id()` and UCAN grants, and completes the exchange live.

#### Scenario: Out-of-scope admitted member and revoked key holder cannot decrypt fresh hints, and invalid or direct-LAN attempts deny
- GIVEN an admitted cluster member outside `allowed_recipient_scope`, a revoked member holding the rotated-out old scope key, a stale-epoch or prohibited-address hint, a 0-RTT early-data attempt, or a relay locator presented under `molten-iroh-direct-lan-stream-v1`
- WHEN decryption or profile admission runs
- THEN both the out-of-scope admitted member and the revoked old-key holder fail cryptographic decryption without learning any address
- AND stale-epoch, prohibited-address, 0-RTT, and `direct-lan` relay attempts deny fail-closed with zero fallback to public relays.
