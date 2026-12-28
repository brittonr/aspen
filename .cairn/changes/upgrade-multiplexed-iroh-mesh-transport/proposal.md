## Why

Aspen depends on Iroh 1.1 (QUIC) for peer transport and content exchange, yet its current live transport implementation defeats QUIC's core properties and caps throughput and latency orders of magnitude below a seamless distributed fabric:

1. **Dial-per-frame + full-payload echo ACK + unamortized synchronous wrapper**: Although `ClientEndpoint` (`crates/molten-transport-shell/src/transport/` post-C2; pre-C2 `src/fabric_transport/cross_process/iroh/parts/shell/p006/body.rs:6-15,57-66`) already reuses a bound UDP endpoint and exposes an async exchange, every single frame in Raft, fast-path, and cross-process transport still calls `endpoint.connect(...)` for a brand-new QUIC handshake, opens one bidirectional stream, waits for the receiver to echo the entire payload byte-for-byte as an ACK, and closes the connection—while the synchronous frame API wrapper still spawns a worker thread and Tokio runtime per frame (`docs/deferred-decisions.md:121`, 2.14 ms owner-held time per 1 KiB loopback frame).
2. **Strictly serial ingress and single-request-at-a-time service loops**: `Listener::poll_counted_frame` borrows `&mut self` and processes one connection end-to-end until `connection.closed().await`. `Host::serve_bound` blocks on one client operation until Raft commit before handling the next connection. `FastPathService::run_effects` awaits `NodeEffect::Send` serially across peers.
3. **Unbatched Redb fsyncs and 64 KiB data-plane ceiling**: `RedbReplicaPort` wraps Aspen's `RedbDurableStateAdapter` and issues separate immediate-durability Redb `write.commit()` fsyncs for `persist_hard_state`, `flush_log`, and `persist_commit` per step with no group commit. Meanwhile `iroh-blobs` only runs over an in-memory `MemStore`, `publish_iroh_blobs` copies local files instead of calling `iroh-blobs`, and `content_replication` has no live multi-node transfer daemon.
4. **Hardcoded static LAN-only connectivity**: Every `iroh::Endpoint::builder` site hardcodes `RelayMode::Disabled` and `PortmapperConfig::Disabled` with static `IP:PORT` descriptors (`MemoryLookup` only), preventing peers from surviving IP changes or traversing NAT/WAN under an explicitly admitted, confidential locator profile.

## What Changes

- **Versioned Pooled QUIC Mesh Profile (`molten-iroh-mesh-pool-v2`, ALPN `molten/mesh-pool/2`)**: Introduce a separately versioned pooled transport profile distinct from the legacy echo-frame and `direct-lan` profiles (rejecting mixed-version peers fail-closed). Reuse authenticated `(EndpointId, Alpn, Generation)` QUIC connections on a shared runtime with bounded multiplexed bidirectional and unidirectional streams and compact canonical `(sequence, payload_blake3)` ACKs. Preserve the strict uncertainty law: after possible submission, any absent or mismatched ACK is ALWAYS `Uncertain` (never retry-safe), compact ACKs establish only the transport-write boundary (not durable application commit), and unidirectional heartbeats NEVER count as quorum responses.
- **Bounded Concurrent Ingress & Client Multiplexing**: Refactor `Listener`, `ReplicaIngressPump`, and `Host::serve_bound` in `crates/molten-transport-shell` and `crates/molten-raft-shell` to bounded concurrent connection and request multiplexing behind `Semaphore` and `ReceiveGate` ceilings while keeping Raft stepping single-owner and preserving `origin/molten`'s volatile pre-vote, disk-loss recovery messages, and `isolate-harness-port-claims` claimed loopback ports.
- **Group-Committed Raft Durability in Aspen's `RedbDurableStateAdapter` & Parallel Fast-Path Fan-Out**: Add atomic per-step / bounded-window group-commit batching to Aspen's `RedbDurableStateAdapter` (`crates/molten-runtime-shell/src/durability/`) so `RedbReplicaPort` commits hard-state, log mutations, and commit-index advancement in one `MachineLoss` fsync before outbound sends or client ACKs. Convert `FastPathService::run_effects` to bounded concurrent peer fan-out over `IrohPeerMesh` strictly as an implementation improvement (making no acceleration-benefit or H1/H3 production admission claim).
- **Opt-In `mesh-relay` Profile with Per-Scope Encrypted, Scope-Bound Signed Hints**: Keep `molten-iroh-direct-lan-stream-v1` fail-closed with `RelayMode::Disabled`, and add a separately selected `molten-iroh-mesh-relay-v1` profile satisfying all `#10` prerequisites (`docs/deferred-decisions.md:164-208`) for a concrete admitted-member consumer (dynamic multi-host/WAN peer rebind in C3/C7): operator-allowlisted self-hosted relays, **per-recipient-scope** encrypted hint distribution with explicit out-of-band bootstrap provisioning and revocation key rotation (so admitted members outside the selected recipient scope and revoked old-key holders cannot decrypt fresh hints), `SignedAddressHint` bound to `(profile, cluster_id, member_id, membership_epoch, generation, allowed_recipient_scope, bounded_validity)`, address-set admission/bounds, clock-uncertainty handling, zero 0-RTT early-data effects, and independent per-operation `Connection::remote_id()` + UCAN authorization.
- **Durable `iroh-blobs` Streaming & Live `content_replication` Adapter**: Replace `MemStore` and file-copy `publish_iroh_blobs` in `crates/molten-transport-shell` with capability-rooted persistent `iroh-blobs` storage under `NodeStateRoot` for Bao-verified >64 KiB payloads and Raft snapshots, and wire `LiveMeshTransferAdapter` for `content_replication`.
- **Cross-Repo Rising-Tide Boundaries**: Keep Raft journal batching inside Aspen's own `RedbDurableStateAdapter` (upstreaming to `https://seed.radicle.garden/z3kGDT73ja8rewvGLwJFLF5MTx1ih.git` only if a demonstrably shared durable-authority-state primitive is missing); separate reusable self-hosted relay NixOS modules (`onixcomputer/onix-modules`) from fleet deployment (`onixcomputer/onix-core`).

## Success Criteria

- **SC-01**: `molten-iroh-mesh-pool-v2` (`molten/mesh-pool/2`) eliminates per-frame QUIC handshakes, full-payload echo ACKs, and per-frame runtime creation, showing >=10x throughput and <=0.2x warm p99 loopback/LAN latency versus the legacy echo-frame baseline (reporting cold and warm timings separately) while enforcing `Uncertain` on every post-submission absent/mismatched ACK and rejecting mixed-profile peers.
- **SC-02**: Concurrent bounded ingress and `Host::serve_bound` serve up to `max_connections` concurrently without head-of-line blocking from a slow peer/client and deny saturation before expensive handlers.
- **SC-03**: Group-committed `RedbDurableStateAdapter` batches Raft step durability into one atomic `MachineLoss` fsync before ACK (passing crash-prefix, pre-vote, disk-loss recovery, and Hegel checks), and `FastPathService` dispatches peer sends concurrently without changing H1/H3 admission status.
- **SC-04**: Live `molten-iroh-mesh-relay-v1` tests prove reconnection across an address change using encrypted, scope-bound signed hints and self-hosted relays while denying wrong-recipient, stale-epoch, revoked, expired, prohibited-address, 0-RTT, and cross-profile (`direct-lan`) relay attempts.
- **SC-05**: Durable `iroh-blobs` + `LiveMeshTransferAdapter` stream >1 MiB verified snapshots/payloads across distinct processes and restarts, rejecting tampered chunks and preserving deficits + `Uncertain` receipts on interruption.

## Out of Scope

- Dynamic Raft voter add/remove and Multi-Raft multiplexing (owned by `unify-live-fabric-control-and-data-plane`).
- Claiming fast-path acceleration performance benefit or H1/H3 production admission (owned by `add-consensus-fast-path-acceleration` and `admit-live-raft-production-cohort`).
- Using public unauthenticated relays or treating address hints, DNS records, or connectivity as authorization.

## Capabilities

### Added Capabilities
- `fabric-transport`: Versioned `molten-iroh-mesh-pool-v2` pooled QUIC multiplexing with compact digest ACKs, bounded concurrent ingress, and opt-in `molten-iroh-mesh-relay-v1` with encrypted scope-bound signed hints.
- `consensus`: Atomic group-committed `RedbDurableStateAdapter` Raft durability rounds, concurrent leader client multiplexing, and parallel fast-path peer fan-out.
- `content-addressed-chunk-store`: Capability-rooted durable `iroh-blobs` streaming for >64 KiB payloads and Raft snapshots.
- `content-replication`: Live multi-node pooled-mesh and `iroh-blobs` transfer adapter.

## Impact

- **Files (Post-C2 Vertical Crate Paths)**:
  - `crates/molten-core/src/fabric_transport/` (versioned pool/multiplex bounds, compact ACK uncertainty laws, `mesh-relay` threat model & encrypted/scope-bound `SignedAddressHint` validation)
  - `crates/molten-transport-shell/src/{transport,content_store,chunk,replication}/` (pooled `IrohPeerMesh`, concurrent `Listener`, `mesh-relay` dialer/hint decryption, durable `iroh-blobs`, `LiveMeshTransferAdapter`)
  - `crates/molten-runtime-shell/src/durability/` (Aspen's `RedbDurableStateAdapter` atomic step/group-commit batching)
  - `crates/molten-raft-shell/src/{raft,fastpath,reliability}/` (`RedbReplicaPort`, `ReplicaIngressPump`, `Host::serve_bound`, parallel `FastPathService` fan-out)
  - `docs/fabric-transport-session-runtime.md`, `docs/direct-lan-streaming.md`, `docs/content-replication.md`, `docs/distributed-system-fabric.md`
- **Upstream Rising-Tide Repos (Exact Consumed Sources)**:
  - `durable-authority-state` (`https://seed.radicle.garden/z3kGDT73ja8rewvGLwJFLF5MTx1ih.git`: only if a demonstrably shared multi-record batch primitive is missing outside Aspen's `RedbDurableStateAdapter`)
  - `onixcomputer/onix-modules` (reusable self-hosted Iroh relay & hint NixOS module) and `onixcomputer/onix-core` (fleet relay deployment)
- **Testing**: Pure-core unit and Hegel property tests, distinct-process live concurrency/cancellation/fault suites, live `mesh-relay` reconnection and negative disclosure/cross-profile suites, crash-prefix group-commit durability tests, paired cold/warm benchmarks, Octet zero-finding gate, `checks.molten-core-no-std`, `nix run .#cairn-validate-strict`, and `nix flake check`.
- **Non-Claims**: Local/loopback pooled-mesh benchmarks and distinct-process tests do not prove WAN/NAT production qualification, Internet pre-TLS DoS immunity, fast-path acceleration promotion, or live Raft production admission.
