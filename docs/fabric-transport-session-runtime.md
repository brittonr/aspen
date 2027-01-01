# Fabric transport session runtime

Aspen exposes extension-owned protocols through a canonical, adapter-neutral transport port. Protocol cores receive generation-scoped ids, commands, and events; they do not receive Iroh connections, sockets, executors, or simulator handles.

## Contract boundary

The pure contract lives in `crates/molten-core/src/fabric_transport/` and owns:

- versioned profiles, capabilities, framing, and finite listener/session/stream/byte/deadline limits;
- unique protocol and ALPN registration plus atomic generation transfer;
- separate transport, membership, application-principal, trust, capability, and bootstrap refs;
- legal session, stream, frame, datagram, credit, half-close, close, cancellation, and failure transitions;
- explicit pending, delivered, not-delivered, and uncertain delivery outcomes; and
- the rule that base transport performs no automatic retry.

Every protocol descriptor binds the extension and service identity, active generation, registration authority, profile, framing limit, listener limit, requested optional capabilities, and cleanup policy. Duplicate or conflicting registration denies. Replacement must advance the generation and present cleanup evidence for the prior owner. Once a listener drains, it refuses new sessions; cleanup waits until its generation has no live session.

## Adapter shells

`crates/molten-fabric-transport/src/` provides adapter shells over the same transition core:

- `IrohAdapter` owns canonical live-Iroh state transitions. Its same-process loopback remains a diagnostic conformance rail, not distributed-runtime evidence.
- `Registered` routes an admitted `SendFrame` through the typed `FabricEffectPort`, an exact imported endpoint descriptor, and a distinct Iroh peer without exposing Iroh-specific branches to the consuming extension.
- `DeterministicAdapter` runs the same command algebra while explicitly injecting overload, refusal, partition, timeout, disconnect, and adapter-failure observations.

The registered ports require the exact bound port, profile, request ref, service identity, and active generation before execution. Cross-process sends additionally require request-bound payload bytes registered under the profile's queue/frame limits. Each request is consumed once; the shell never retries automatically. Successful exchange returns the canonical acknowledgement transition. Adapter or malformed-exchange failure returns a canonical failed-session transition.

The live rails hash and check the frame before socket I/O, parse the length prefix before bounded allocation, record pending delivery at submission, and record delivered only after an explicit acknowledgement boundary. Failure after submission and before acknowledgement remains uncertain delivery.

## Cross-process endpoint handoff

The pure endpoint contract is in `crates/molten-core/src/fabric_transport/interprocess/`. A handoff is canonical Preserves that binds profile, protocol/ALPN, extension/service owner, generation, endpoint identity, listener identity, peer context, locator and validity cohorts, disclosure policy, framing/resources, and non-claims. Private keys, capabilities, runtime handles, and ambient paths are never serialized.

The original conformance shell remains explicit-loopback-only. The separately
selected `molten-iroh-direct-lan-stream-v1` profile permits fixed numeric direct
endpoints with actual authenticated peer binding and a typed per-source receive
gate before costly service authority resolution. See the
[inbound admission review](inbound-admission-rate-limit-review.md) and
[direct streaming consumer handoff](direct-lan-streaming.md). Relay, discovery,
custom/private locators and ambient fallback remain unsupported. Default status
emits locator classes and refs rather than raw locators. Import still checks
every exact binding before dial; it does not grant operation authority.

A listener publishes only after endpoint setup, exact ALPN activation, registration/capability/profile admission, and readiness. It can accept bounded sessions repeatedly. Drain stops admission, requires active sessions to reach terminal state, awaits endpoint close, and emits cleanup evidence. Client endpoint close is awaited and chained into its terminal cleanup ref.

`ListenerInput::admitted_peers` names, by peer id, each remote endpoint (`iroh:<EndpointId>`) a listener accepts and the peer context it was admitted under; `Listener::admit_peer` adds a peer learned after binding, and an empty table refuses every connection. After the handshake the listener compares the actual authenticated `Connection::remote_id()` with that table: an unadmitted endpoint is refused before any session, and an admitted one establishes its session with the peer context of its own entry rather than an echo of the listener's expectation, so a context mismatch also refuses it. The payload derivation receives the admitted peer id before acknowledgement; live Raft uses it to deny an envelope whose `from` names another voter. A client likewise requires the authenticated remote id to equal the imported descriptor identity. `Listener::poll_one_derived_frame` returns `ListenerPoll::Rejected` for a failed or stalled handshake, an unadmitted peer, or a failed session, leaving the listener ready; only listener failures are errors.

An entry's peer context is the context under which *this* listener admits the peer, normally its own `expected_peer_context_ref`; `AdmittedPeer::for_endpoint` builds it from the remote descriptor's identity and the local context. A remote descriptor's own expected context states what that remote listener requires and is never copied, so voters whose configurations name distinct per-node contexts still admit one another.

## Pooled multiplexed mesh (`molten-iroh-mesh-pool-v2`)

To avoid per-frame QUIC handshakes and full-payload echo overhead on steady-state control-plane RPCs, Aspen provides the version-separated `molten-iroh-mesh-pool-v2` profile (`ALPN` `molten/mesh-pool/2`), isolated from `molten/echo/1` and `molten-iroh-direct-lan-stream-v1`.

- **Pure `#![no_std]` contract** ([`crates/molten-core/src/fabric_transport/mesh_pool/`](../crates/molten-core/src/fabric_transport/mesh_pool/mod.rs)): owns bounded non-zero newtypes (`PeerPoolCapacity`, `BidiStreamLimit`, `UniStreamLimit`, `InflightFrameLimit`, `MeshGeneration`, `MeshStreamId`, `MeshFrameBytes`, `MeshDurationMs`), pool admission and generation fencing (`rotate_pool_generation`, `evict_expired_idle_connections`), compact 48-byte `(stream_id, sequence, payload_blake3)` ACK tracking (`MultiplexAckTracker`, `classify_compact_ack`), sibling-stream cancellation isolation, and unidirectional heartbeat non-quorum enforcement (`evaluate_stream_quorum_eligibility` denies consensus quorum credit for every Raft/ReadIndex role). Any absent, wrong-stream, mismatched-digest, or cancelled post-submission ACK classifies strictly as `DeliveryOutcome::Uncertain` (`RetryDisposition::UnsafeWithoutReconciliation`); a matching compact ACK carries only `AckBoundaryClaim::TransportWriteOnly`, never durable application commit.
- **Shared-runtime live shell** ([`crates/molten-fabric-transport/src/mesh_shell/`](../crates/molten-fabric-transport/src/mesh_shell/mod.rs)): `IrohPeerMesh` (`hub.rs`, `send.rs`, `dial.rs`, `wire.rs`) runs on `iroh 1.5.0` / `noq 1.6.0` with native `EndpointHooks` (`AdmissionGuard` in `hooks.rs`: `before_connect` + `after_handshake`) enforcing pre-stream `(EndpointId, Alpn)` and service-authority admission, `build_hardened_dns_resolver()` (`iroh::dns::FallbackMode::Never`), explicit `reject_zero_rtt_stream` (`RecvStream::is_0rtt()` denial), and `spawn_bounded_ingress` (`ingress.rs`, `server.rs`) enforcing global connection, global in-flight operation, and per-peer in-flight `Semaphore` ceilings.

### Paired cold vs warm loopback benchmark receipt

[`crates/molten-fabric-transport/tests/mesh_pool_benchmark/main.rs`](../crates/molten-fabric-transport/tests/mesh_pool_benchmark/main.rs) executes paired cold (fresh `endpoint.connect` + full-payload echo-frame on `molten/echo/1`) and warm (steady-state pooled `IrohPeerMesh` on `molten/mesh-pool/2` with 48-byte compact ACK) measurements over real local Iroh endpoints and emits a canonical BLAKE3-bound receipt (`molten-mesh-pool-v2-benchmark-receipt-v1`):

```sh
cargo nextest run -p molten-fabric-transport --test mesh_pool_benchmark --nocapture
```

Measured loopback receipt (`64` frames × `8,192` bytes, unoptimized debug test build, `canonical_receipt_ref` `blake3:be94a08e5f04b595614327aedf8c5887ee33bb1a878183cf0c3a1eeb815010c2`):

| Mode | ALPN | Handshakes | Pool hits | Throughput | Speedup vs cold | p50 latency | p99 latency | p99 ratio vs cold |
| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Cold fresh-connect echo | `molten/echo/1` | 64 | 0 | 278.73 fps | 1.00x | 3,301 us | 16,137 us | 1.000x |
| Warm pooled sequential | `molten/mesh-pool/2` | 1 | 64 | 2,233.15 fps | 8.01x | 440 us | 679 us | 0.042x |
| Warm pooled multiplexed (`concurrency=4`) | `molten/mesh-pool/2` | 1 | 64 | 4,679.38 fps | 16.78x | 750 us | 1,428 us | 0.088x |

This receipt carries the explicit non-claim `same-host-loopback-measurement-not-multi-host-wan-or-durable-commit-qualification`.

## Opt-in mesh relay and encrypted signed address hints (`molten-iroh-mesh-relay-v1`)

For deployments that explicitly opt in to self-hosted relay reachability, Aspen separates `molten-iroh-mesh-relay-v1` from `molten-iroh-direct-lan-stream-v1`:

- **Pure `#![no_std]` rules** ([`crates/molten-core/src/fabric_transport/mesh_relay/`](../crates/molten-core/src/fabric_transport/mesh_relay/mod.rs)): `MeshRelayProfileDescriptor`, `OperatorRelayAllowlist` (operator-configured HTTPS relays only; zero hardcoded public relay URLs), `ScopeKeyRegistry` (`keys.rs`, per-recipient-scope key provisioning and epoch/revocation rotation), and scope-bound encrypted `SignedAddressHint` validation (`locators.rs`, `gates.rs`) enforcing `profile_id`, `cluster_id`, `member_id`, `membership_epoch`, `generation`, `allowed_recipient_scope`, bounded locators, clock-skew/TTL bounds, revocation, `SecondaryPlaintextChannelPolicy::Prohibited`, and `ZeroRttPolicy::Denied`. `validate_direct_lan_forbids_relay_and_discovery` fails closed whenever `molten-iroh-direct-lan-stream-v1` attempts to enable relay or discovery.
- **Live lookup shell** ([`crates/molten-fabric-transport/src/mesh_shell/relay/directory.rs`](../crates/molten-fabric-transport/src/mesh_shell/relay/directory.rs), [`crypto.rs`](../crates/molten-fabric-transport/src/mesh_shell/relay/crypto.rs), [`hooks.rs`](../crates/molten-fabric-transport/src/mesh_shell/relay/hooks.rs)): `EncryptedSignedHintLookup` implements `iroh::address_lookup::AddressLookupBuilder` (`HINT_PROVENANCE = "molten-encrypted-signed-hint-v1"`), decrypting hints only for provisioned in-scope readers, rotating keys and purging stale or revoked endpoints on `rotate_scope_key`, and refusing `DIRECT_LAN_STREAM_PROFILE` fail-closed. Out-of-scope admitted members and revoked old-key holders fail cryptographic decryption with zero secondary plaintext fallback ([`tests/sealed.rs`](../crates/molten-fabric-transport/src/mesh_shell/tests/sealed.rs), [`tests/relay.rs`](../crates/molten-fabric-transport/src/mesh_shell/tests/relay.rs)). Verified address hints supply non-authoritative reachability only; independent `Connection::remote_id()` and UCAN/membership checks still gate every operation.

## Atomic Redb group-commit durability (`DurableStepBatch`)

To pair pooled transport concurrency with single-fsync consensus persistence, [`crates/molten-fabric-durability/src/adapters/store/commit/group.rs`](../crates/molten-fabric-durability/src/adapters/store/commit/group.rs) exposes `DurableStepBatch`, `ConsensusRoundDurability` (`DurableStep` vs `VolatilePreVote`), `coalesce_step_batches`, `RedbDurableStateAdapter::commit_step_batch`, and `RedbDurableStateAdapter::commit_coalesced_steps` (bounded by [`bounds.rs`](../crates/molten-fabric-durability/src/adapters/store/commit/bounds.rs)).

Each validated batch (or bounded coalesced group of steps) commits Raft hard state, log appends, ordered state mutations, and at most one snapshot in a single `DurabilityLevel::MachineLoss` Redb write transaction. Empty, oversized, corrupt-digest, regressive hard-state, non-`MachineLoss`, and `VolatilePreVote` batches are rejected fail-closed before touching disk; crash-prefix tests in [`batchtests.rs`](../crates/molten-fabric-durability/src/adapters/store/commit/batchtests.rs) verify that hard state and log entries never tear across crashes and that volatile pre-votes never persist.

## Flow control and cancellation

Send credit, session and stream in-flight bytes, queue slots, framing bounds, and deadlines are explicit. Exhausted credit emits a canonical backpressure event without mutating transport state. Progress resumes only through an explicit credit, acknowledgement, cancellation, or terminal command. Unknown, terminal, wrong-service, or wrong-generation handles deny before extension callback delivery.

Timeout, disconnect, malformed framing, partial I/O, and adapter failure terminate the affected session without automatic retry. Submission without definitive acknowledgement remains uncertain. Listener cancellation/revocation follows explicit drain and cleanup transitions; stale-generation callbacks deny before protocol delivery.

## Identity and authority

An authenticated transport identity is connectivity evidence only. Normal service admission requires separate membership, application-principal, trust-decision, and capability-authority refs. An explicit bootstrap policy may authorize a bounded exception. No transport event silently promotes a peer into membership or grants application authority.

## Distinct-process evidence and operator workflow

Run the checked two-process conformance path and then verify it offline:

```console
molten cluster fabric-transport-run --run-dir target/fabric-transport-run
molten cluster fabric-transport-verify --run-dir target/fabric-transport-run
```

The parent starts separate listener/client child commands, observes both starts, waits for the canonical handoff before client launch, bounds both waits, reaps both children, and writes a fixed-membership artifact directory. `parent-run.preserves` binds distinct invocation refs, child terminal refs, descriptor/profile/protocol/ALPN/service/generation, request/payload/ack refs, bounded resource totals, and cleanup. `artifact-index.tsv` hashes every admitted artifact; `verification.preserves` is a companion offline result. Unexpected, missing, oversized, non-regular, symlinked, non-canonical, re-bound, stale, child-only, or index-mismatched artifacts deny verification.

`failure.preserves` is emitted on parent-shell failure. It is always non-pass, binds only a hash of the raw error, records that child lifetimes are scope-bound without claiming cleanup success, and does not claim process separation. Diagnostic logs are bounded run members, not authority or success receipts.

Canonical Preserves/BLAKE3 artifacts cover profile identity, endpoint handoff, parent-observed process starts, protocol registration and transfer, session acknowledgement/failure, listener drain, cleanup, and bounded aggregate status. Default readback excludes payload bytes, secrets, raw process ids, raw locators, adapter handles, and packet-per-receipt requirements. Same-process loopback cannot satisfy distinct-process admission.

## Non-claims

The base transport port does not prove or provide:

- durable or exactly-once delivery;
- transactional messaging or global ordering;
- automatic retry safety;
- membership or application authority;
- consensus; or
- protocol compatibility or application-level success;
- cross-host, relay, WAN, NAT-traversal, fleet, or availability qualification; or
- adversarial process attestation, sandboxing, confidentiality, or production key provisioning.

The distinct-process harness establishes one bounded same-host connectivity observation for its exact inputs. It does not establish a production deployment or any stronger distributed-system claim.

Higher-level extensions must select and evidence any stronger semantics.
