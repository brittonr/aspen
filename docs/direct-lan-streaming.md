# Admitted direct-LAN streaming

Aspen exposes the explicit `molten-iroh-direct-lan-stream-v1` implementation profile through its existing cross-process Iroh transport. `molten` remains the internal crate/CLI/schema name. This document describes the consumer contract. The two-host and Kiln Cloud Hypervisor qualification runs of 2026-11-29 are recorded in the [archived change](../.cairn/archive/2026-11-29-admit-direct-lan-streams/tasks.md), with the scope described under [qualification](#qualification-and-exact-external-prerequisites).

## Selection and compatibility

The selected and qualified dependency cohort is registry **Iroh 1.1.0** (with `iroh-base`, `iroh-dns` and `iroh-relay` 1.1.0), backed by **NOQ 1.2.0** (`noq`, `noq-proto`, `noq-udp`) in this repository's lockfile. Qualification here means this repository's same-host gates listed below passed against that lock; it is not two-host evidence. The existing explicit-loopback `Listener`/`exchange_frame` conformance API and its canonical artifacts are unchanged. Direct streaming is a separately selected profile: it does not widen the loopback profile's bind policy or turn its receipts into cross-host evidence.

At Kiln revision [`0bb0175fac2c3bea069a82cfa340e74aff044e17`](https://github.com/OnixResearch/kiln/tree/0bb0175fac2c3bea069a82cfa340e74aff044e17), every Kiln crate pins `iroh = "=1.1.0"`, including the Iroh-using `kiln-adapter-iroh`, `kiln-hosted` and `kiln-adapter-iroh-observe`. `runtime/kiln-aspen-host`, the workspace where a migration bridge consumes Aspen, has its own lockfile selecting Iroh/`iroh-base`/`iroh-dns`/`iroh-relay` 1.1.0 and NOQ 1.2.0, the same versions as this lock, but it still depends on Aspen/Molten revision `22f8ded26ca1907c29948e08b53f35df23080733`, which predates the direct profile. The root Kiln workspace lock resolves NOQ 1.5.0 and is not the bridge closure. Kiln's own `DirectMigrationEndpoint` (`kiln-adapter-iroh`, ALPN `kiln/ch-migration/precopy/1`) is a separate bridge that does not use this profile. Interoperability with Iroh 1.0.x peers, or with Kiln's root NOQ 1.5.0 closure, is **not** asserted.

The explicit compatible composition to evaluate is a Kiln migration-side host bridge built against this Aspen revision and its Iroh 1.1.0/NOQ 1.2.0 closure. It uses this public protected-socket API (`direct::Acceptor`, `direct::proxy`, `ProtectedSocketService`), rather than passing Iroh connection types across the boundary. Kiln must select and retain its exact host-runtime revision, complete dependency closure, migration adapter and Cloud Hypervisor version before that composition can be qualified. A source-level handoff is not execution evidence or permission to repin Kiln silently.

Moving from Iroh 1.0.0/NOQ 1.0.0 to this cohort changes these behaviours ([Iroh changelog](https://github.com/n0-computer/iroh/blob/main/CHANGELOG.md), [NOQ changelog](https://github.com/n0-computer/noq/blob/main/CHANGELOG.md)):

- **Wire:** the Iroh client no longer sends TLS SNI, so the ClientHello stops disclosing the target EndpointId. Iroh servers never read SNI. Peer identity still comes only from the certificate-derived `Connection::remote_id()`, which this profile binds.
- Connecting with an empty ALPN now fails locally (Iroh 1.0.3). The profile always uses its non-empty registered ALPN.
- The serde encoding of `CustomAddr` changed. The profile and locator export reject custom transport addresses, so no Aspen artifact carries one.
- A NOQ endpoint at its pending-incoming limit now silently ignores a new Initial instead of answering `CONNECTION_REFUSED`, so the remote sees a handshake timeout rather than a refusal. Application-level refusal of a concurrent attempt is unchanged.
- NOQ 1.1–1.2 also carry congestion-control (CUBIC, BBRv3) and path-validation timer fixes, reject DATAGRAMs larger than the send buffer and change Linux GSO/GRO probing. Aspen sends no QUIC datagrams. The fixed frame, window and deadline bounds below are unchanged.

## Consumer API and authority order

The public Rust facade is `molten::fabric_transport`:

1. Supply the canonical `Profile` and `ProtocolDescriptor`, exact active generation, endpoint capability, explicit numeric unicast bind and direct IP handoff. `validate_direct_stream_bounds` requires the direct profile id, one admitted connection and one bidirectional stream. Do not use wildcard binds, relay/custom locators, ambient discovery or endpoint fallback.
2. The server calls `direct::Acceptor::bind(direct::Config)`; its configured peer context must equal `listener.expected_peer_context_ref` before binding or publishing a handoff. The client supplies `direct::Outbound { input, peer, bounds, request, clock }` and calls `direct::proxy`. `input` retains the normal exact endpoint-import expectations. Both configuration inputs and `RegisteredStreamRequest` receive an explicit monotonic `clock: fn() -> std::time::Instant` from the imperative consumer, normally `std::time::Instant::now`. These compose existing endpoint, listener and session owners; there is no new transport, scheduler or membership protocol.
3. A complete Iroh handshake supplies the actual `Connection::remote_id()` and negotiated ALPN. The binding must match the configured EndpointId, peer context, service, ALPN, remote client/listener role and active generation. Expected peer context is applied only in conjunction with an exact authenticated key match; it is not accepted merely because it was copied from a handoff.
4. The listener derives the rate source from `Incoming::remote_addr()` (IPv4 address or IPv6 /64, not a cheap-to-mint endpoint identity). `ReceiveGate` consumes an injected-time budget before the costly service handler. Only this gate constructs non-Clone `GatedInbound`; both private construction and the actual protected-service handler boundary have compile-fail coverage. The limiter covers service admission, **not** all QUIC/TLS handshake CPU.
5. The peers exchange a fixed 32-byte canonical operation-binding digest before payload. It binds request, operation, protected resource, generation and the complete stream contract. A mismatch denies before opening a local socket. Full-handshake-only APIs and an explicit `RecvStream::is_0rtt()` check refuse replayable early stream operations.
6. Implement `ProtectedSocketService::authorize(GatedInbound, &DirectStreamRequest)`. This trusted consumer port resolves current membership, application principal, trust, capability, expiry and revocation for the exact operation. It returns a canonical evidence ref, not an authority grant inferred from connectivity. No default production authority or fixture fallback is supplied.
7. `check_current(&direct::AdmittedOperation)` runs before local opening and each frame. `open` receives a privately constructed admitted operation and returns a protected `tokio::net::UnixStream`. The consumer must resolve it through its existing protected root and recheck currentness at the protected effect; the transport accepts no ambient socket path.

For registered extension effects, retain the existing `Registered` port and register a payload-free bidirectional `TransportCommand::OpenStream`. Call `Registered::proxy_stream` with `RegisteredStreamRequest`, the exact canonical binding and typed effect. The ordinary `FabricEffectPort::route` rejects `OpenStream` for the direct-stream profile; other profiles retain control-only setup for their bounded-frame path. Both the registered request reference and `OpenStream.operation_id` must match the protected request before applying a transition. Existing extension/service/generation/profile/target admission still precedes the transition, and the request is consumed before network effects. The protected stream never enters `Registered`'s `Vec<u8>` frame queue. Its terminal evidence, not closure of the control handle, owns delivery and uncertainty.

Neither endpoint possession, successful source admission, authenticated peer identity, a historical receipt nor transport ACK grants VM/storage authority. Kiln retains workflow attempt, placement, destination resume, migration cutover and result authority.

## Bounds and lifecycle

`DirectStreamBounds` is explicit and included in a canonical stream-contract ref exchanged by both peers:

- One admitted operation/connection and one bidirectional stream; the mutable listener serializes callers. Extra incoming attempts are refused while the selected operation runs. There is no spawned transfer worker or hidden transfer queue.
- A maximum payload frame size (at most 1 MiB), total payload bytes **per direction**, frame count **per direction**, idle timeout, total operation deadline and separate `cleanup_timeout_ms` (each total/cleanup deadline at most 300,000 ms). Operation execution and its cleanup have separate finite budgets; the timeout does not silently abandon cleanup or claim it succeeded.
- Two fixed application frame buffers. QUIC receive and send windows are each `2 * max_frame_bytes + 512`. The admitted queued/in-flight payload/control budget must therefore be at least `6 * max_frame_bytes + 1024`, and at most 64 MiB. No VM RAM image is collected in memory.
- Pending unauthenticated handshakes are a separate selected-runtime bound: NOQ 1.2.0 defaults to 65,536 pending attempts, 10 MiB buffered per attempt and 100 MiB aggregate incoming buffered data, unchanged from 1.0.0. Iroh 1.1.0 does not expose an endpoint builder setter for these endpoint-wide defaults; its `ServerConfigBuilder` only configures a per-`Incoming::accept_with` server config. These bounds are **not** included in `max_buffered_bytes`, and this source gate does not claim pre-TLS DoS protection. An operator needing smaller endpoint-wide unauthenticated bounds needs an admitted upstream/configuration change; do not report the application payload limit as a total endpoint/RSS bound.
- One unacknowledged outbound frame, no application frame backlog, QUIC backpressure and no consumption of another local frame until its acknowledgement. After an exact byte/frame bound, a one-byte overflow/EOF probe is the maximum extra local consumption; a consumed overflow is reported and never replayed.
- Partially read headers remain in the driver across readiness changes. Cancellation-safe `read` is selected against local readiness; dropping a partial `read_exact` is not used to restart a header.

The framed stream has a nine-byte kind/unsigned-64-bit prefix. DATA carries a 32-byte BLAKE3 digest followed by the bounded payload. ACK carries the corresponding sequence and digest and is emitted only after a matching bounded protected-socket write. FIN carries zero length, half-closes the protected local writer, and receives an empty-payload digest ACK. Either direction can continue sending after the other half-closes. Both FINs and definitive ACKs precede stream finish, a fixed one-byte trailing-EOF probe, and bounded observation that the peer received all final stream bytes. The listener owns clean connection closure while the client keeps its endpoint alive to acknowledge the listener's final bytes; failure still resets either side immediately. The wire framing is internal to this selected profile, not an interoperability assertion for other Iroh/application versions.

A watch cancellation signal or loss of its sender terminates the operation **while the API future continues to be polled**; idle/total timeouts, revocation, malformed framing, over-bound input and disconnect also terminate it. Local connection close with a nonzero code resets the failed operation. Local connection/endpoint closure is awaited within `cleanup_timeout_ms`; a timed-out cleanup remains `cleanup_observed=false`, even if the earlier byte acknowledgement was definitive. Consumers must check cleanup separately from delivery/stream terminal class. A cancelled handshake without an authenticated connection handle closes and drains its owning endpoint rather than fabricating cleanup from dropping the handshake or silently rebinding. Unobserved listener cleanup stops further admission and retains its active reservation for reconciliation. Dropping the API future itself bypasses its asynchronous cleanup and produces no terminal evidence; it is not the supported cancellation handshake described here. `reset_observed` records local reset initiation, not a remote application acknowledgement or proof of cleanup.

`begin_drain` or `begin_drain_with_reason` stops new protocol admission; registration, capability and profile revocation use the existing drain-reason enum. An active operation is bounded by its deadline and can be stopped through its cancellation owner/current-authority port. After its terminal observation, `drain_and_close` awaits endpoint cleanup. An already-draining listener is completed without applying a second BeginDrain transition. A pending/new generation cannot inherit an old consumed operation.

## Delivery evidence

Every completed API invocation returns canonical `direct::Evidence.value` and its BLAKE3 `evidence_ref`. It binds exact descriptor, operation, contract, actual authenticated peer (when available), configured peer context/service/ALPN/role/generation, observed direct path class, bytes/frames, local consumption, acknowledgement count, duration, receive denial code, operation-authority evidence and local cleanup. Raw payloads, keys, locators and local socket paths are excluded.

`Delivered` means the selected transport/socket-write acknowledgement boundary completed. A failed operation is `NotDelivered` only if protected-service opening has not started and there was no local consumption, submission or protected write. Starting `ProtectedSocketService::open` is already possibly effectful: it can connect or write before returning a socket. The private progress marker is therefore set **before** awaiting `open`; cancellation, timeout or an error after that point is `Uncertain` even with zero transport/local-consumption byte counters and no returned socket. Consumption, submission or a possibly partial protected write without full completion is also `Uncertain`, including lost ACK. This is deliberately conservative, not evidence that every attempted open mutated the service. A consumer must reconcile an uncertain result; the shell never redials, restarts an operation or replays consumed bytes. Transport ACK is not durable publication, completed migration or destination-resume authority. A lost terminal result also does not authorize replay of a registered effect. The canonical evidence schema and dependency cohort are unchanged.

Actual path readback distinguishes `direct-loopback`, `direct-ip` and unavailable observations. Relay/discovery/bulk fallback are unsupported and never silently selected. Direct-IP evidence alone does not establish two hosts or prove throughput, WAN/NAT traversal or control-plane fleet responsiveness.

## Cancellation ownership review

This is a source-backed inventory of the selected direct-stream API, not a runtime-wide cancellation audit. The transport maintainers own the [operation shell][direct-operation], [pump][direct-pump], [listener][direct-listener], [outbound owner][direct-outbound] and [registered-effect adapter][direct-registered]. The current executable consumers are the [private-socket fixture][socket-service] and [cancellation service][cancel-service]; the [unreachable denial fixture][unreachable-service] deliberately panics if authority/open is dispatched. There is no in-tree production `ProtectedSocketService` implementation supplying VM authority. A downstream protected-service implementer owns effects and unfinished work inside its `open` future, current-authority checks and application reconciliation; Kiln owns the external migration semantics.

| Boundary and selected future | Ownership, resumability and finite bound | Independent effect/resource evidence and consequence |
| --- | --- | --- |
| Observation: cancellation watch, local readiness, incoming-header `read` | Losing a branch of the pump's `select!` may drop a pending cancellation-safe `read`. `Transfer.header_bytes` and its nine-byte buffer survive local-readiness wins; a consumed prefix is not restarted. The watch is observation only; sender loss is cancellation. Idle and total deadlines bound the driver. | Peer-written partial prefixes and independently read local payload distinguish retained header progress from a replayed/misaligned header. This resumability is **inside the same live driver**, not a promise that a dropped API invocation can be resumed. |
| Admission: endpoint accept/handshake, source gate, authenticated peer/operation binding, `authorize` | Waiting for an incoming attempt has no protected-service dispatch. Once `AcceptSession` applies, the listener owns its sole reservation, even before a connection handle exists. The handshake/preface are total/idle bounded; preface `read_exact` is terminal on interruption, never retried. Gate/authority/currentness decisions and generation transitions are synchronous, with no await between check and state mutation. | Independent service-open counts and protected peers must remain untouched on wrong binding/generation or pre-open cancellation. A consumed rate token is not refunded. A reserved interrupted handshake requires endpoint close/drain; merely dropping its future is not cleanup. Synchronous consumer callbacks must themselves be bounded/nonblocking: an async timeout cannot preempt one. |
| Protected `open` | [The port][protected-port] returns an arbitrary consumer future, not a cancellation-safe observation. `SocketService::open` rechecks authority, increments opens and awaits a real Unix connection. The cancellation service takes a real socket, writes `OPEN_EFFECT` (`0x73`) and waits **before returning it**. The operation sets `is_open_started` before the idle-bounded await; total cancellation can also interrupt it. | The Unix peer's byte and subsequent EOF are independent of the receipt classifier. No returned socket and zero byte counters cannot establish non-delivery. Interrupted open is terminal, not resumable; the service owner must reconcile any remote/open-side effect or separately owned resource. Transport cleanup does not certify application rollback. |
| Local consumption and partial outbound header/digest/body writes | A local `read` result is counted before the next authority check/await. `submitted` is set before DATA header writing. The buffer and pending sequence belong to one driver; no second local frame is consumed while one is unacknowledged. Writes have idle bounds inside the total deadline. Exact byte/frame limits permit only the documented one-byte overflow probe. | A real local producer/remote receiver can observe consumption/submission even if `sent_bytes` has not advanced. Partial writes end this operation; neither the frame nor an overflow byte is silently retried. Revocation after consumption yields uncertainty, not stale-generation success or restored bytes. |
| Partial inbound digest/body reads | After a complete header, bounded `read_exact` calls fill the one inbound frame buffer. They are **not** selected against local readiness and restarted. Idle/total cancellation destroys the operation rather than resuming an unknown partial body. Length/frame/total bounds and digest validation precede a protected write. | Raw peer fragments and protected-peer reads distinguish network consumption from protected delivery. An incomplete/digest-invalid frame must not appear at the protected peer. No fresh operation may replay consumed wire bytes under an old request. |
| Protected local `write_all` | After digest/current-authority checks, receive progress is marked before the potentially partial socket write. The write is idle/total bounded, not cancellation-safe/resumable across operations. ACK is sent only after it completes. | Read actual bytes at the Unix peer while withholding its reads to exercise backpressure; counters alone cannot prove a full write. A cancelled/failed write can have a visible prefix and remains uncertain. Closing a transport cannot undo bytes already delivered locally. |
| ACK send/receive | Sequence plus digest must match the one pending frame. ACK digest reads and writes are idle/total bounded. Only full matching ACK consumption clears `pending` and advances acknowledgement progress. Lost/delayed ACK terminates without another local-frame read/replay. | The protected peer may already have received the complete payload while the sender lacks an ACK. Independently withholding/releasing the ACK distinguishes that case from non-delivery. ACK proves the selected bounded socket-write boundary, not durable application commit. |
| FIN, local shutdown and stream finish | `local_write.shutdown()` precedes FIN ACK. Both half-closes and pending ACK completion precede `send.finish()`, the one-byte trailing-EOF probe and `send.stopped()`. These completion observations have an idle bound within the total budget. | Protected-peer EOF and raw-peer FIN/ACK/EOF observations are distinct from declaring `Clean`. Cancellation after half-close can leave an effect with no clean terminal result. No completion join may turn an unresponsive peer into an unbounded wait. |
| Cleanup: connection/endpoint close and `drain_and_close` | Cleanup runs **after** the cancellation/total-timeout selection under its separate finite budget. Listener cleanup releases its reservation and applies session cleanup only when observed; timeout drains admission and retains the reservation. Outbound cleanup keeps the endpoint alive for clean peer closure, then closes it. `drain_and_close` is separately bounded. | Peer closure/EOF, endpoint state and denied subsequent admission must support the cleanup/capacity claim independently of receipt booleans. `cleanup_observed=false` means unfinished/unobserved ownership, not permission to reuse the slot. A local reset flag alone is insufficient. These observations cover owned local transport resources, not termination of arbitrary work spawned by a service implementation. |
| Outer API drop, abort or lost registered receipt | Dropping `accept_proxy`/`proxy` bypasses the post-selection cleanup and evidence builder; ordinary Rust resource drop is not an awaited close. The listener reservation already stored in `self` is not released by an unobserved terminal result. [Registered dispatch][direct-registered] consumes the request before awaiting network effects; dropping that future also skips its subsequent control `CloseStream`. | There is no fabricated terminal/cleanup receipt, capacity release or automatic replay. Retain/quarantine the owner and reconcile the old operation; signal cancellation and keep polling to bounded terminal evidence when a managed stop is possible. An abandoned listener denies later admission, rejects a different generation, and its `drain_and_close` reports the unterminated session as a failure instead of cleanup; discard that owner. A missing result never authorizes duplicate dispatch; even successful control-handle closure is not stream-delivery evidence. |

The [interrupted-open regression][cancel-regression] uses real Iroh endpoints and `UnixStream::pair`, with the protected peer's `0x73` read as an explicit pre-cancellation barrier and peer EOF checked independently afterward. Its original failing observation established the zero-byte false-`NotDelivered` defect; the fix is the pre-await marker, not a synthetic grant, a new schema field or an assumption about how `open` behaves. The [barrier scenarios][cancel-transfer] cover partial header and body reads, a completed and a backpressured protected write, a withheld ACK, stream shutdown, the actual outbound cleanup-timeout branch and a clean partial-header completion, interrupted by cancellation, a deadline or an outer drop where reachable. Each records barrier and interruption timing, independently observed protected bytes and EOF or reset, retained progress and any unfinished owner or resource; the independent ledger rejects deliberately broken progress and cleanup records. The 2026-11-17 parent run passed all 19 in-process scenarios plus the registered-request drop test, with [retained observations][cancel-evidence]. It is same-host loopback evidence only.

### Pinned Oxide comparison: no adoption at these sites

The review uses primary `oxidecomputer/cancel-safe-futures` sources pinned to [`ca46c04cce2c7de8eb56be2329abd2c56282a4a3`](https://github.com/oxidecomputer/cancel-safe-futures/tree/ca46c04cce2c7de8eb56be2329abd2c56282a4a3), not moving docs/latest. No dependency or transport abstraction is added.

| Candidate and pinned source | Exact matching-site decision |
| --- | --- |
| [`SinkExt::reserve`][oxide-sink] and synchronous [`Permit::feed`][oxide-permit] separate `poll_ready` from `start_send`; `send` additionally returns an asynchronous flush. | **Do not adopt:** the direct pump writes Iroh/Unix byte streams, not a `futures_sink::Sink<Item>`. Its selected-read header state, owned frame buffer, pre-await consumption/submission markers and one-pending-frame rule already expose the irreversible boundary. A Sink wrapper would not make byte writes or protected `open` reversible and would introduce an unnecessary second convention. |
| [`join_then_try!`][oxide-join] runs all listed branches through errors; it stores futures inline and does not impose deadlines or survive dropping the joined parent. | **Do not adopt:** the pump is one explicitly ordered driver, not a fail-fast join of independent cleanup effects. `refuse_excess` intentionally runs until the operation ends, so joining it to completion would hang without an outer budget. Stream finish and owner cleanup already have finite, separate budgets and ordered ownership. If future independent completion obligations require a join, all branches still need finite bounds and individual outcome accounting; the macro alone supplies neither cleanup evidence nor outer-drop safety. |
| [`coop_cancel`][oxide-coop] provides fan-in explicit cancellation plus an optional `Waiter` that observes **receiver drop**; its implementation uses an unbounded message channel. | **Do not adopt:** the watch already expresses the required signal and sender-loss cancellation without a cancellation-message backlog. The live API future owns the bounded cleanup phase. Receiver-drop notification would not prove a protected write, connection close or reservation release, and changing channels would not repair an arbitrary outer drop. The relevant fix is truthful uncertainty before `open`, not a different notification type. |
| [`RobustMutex`][oxide-mutex] offers synchronous action callbacks or poisoning on cancellation of async callbacks. It detects potentially broken guarded invariants, not external-effect rollback. | **Do not adopt:** the selected state is uniquely owned through `&mut Acceptor`, `&mut Registered`, service and pump references; no selected mutex guard spans these awaits. Listener reservation and consumed-request fencing already remain conservative after interruption. Introducing a mutex merely to poison it would not observe socket cleanup, reconcile an external service effect or permit replay. |

This decision is confined to the inventoried call sites. It is not a claim that cancellation is generally safe, that arbitrary service futures are droppable, or that unrelated runtime loops need no review. Maintenance changes that add spawned work, a shared async critical section, Sink-based queueing or independent joined cleanup must reopen this ownership decision. External two-host/Kiln/Cloud Hypervisor prerequisites remain unchanged.

[protected-port]: ../crates/molten-fabric-transport/src/consumer.rs
[direct-operation]: ../crates/molten-fabric-transport/src/cross_process/iroh/direct/operation.rs
[direct-pump]: ../crates/molten-fabric-transport/src/cross_process/iroh/direct/pump.rs
[direct-listener]: ../crates/molten-fabric-transport/src/cross_process/iroh/direct/listener.rs
[direct-outbound]: ../crates/molten-fabric-transport/src/cross_process/iroh/direct/outbound.rs
[direct-registered]: ../crates/molten-fabric-transport/src/cross_process/effect/stream.rs
[socket-service]: ../tests/fixtures/direct-lan-streams/service.rs
[cancel-service]: ../tests/fixtures/direct-lan-streams/cancellation/service.rs
[cancel-regression]: ../tests/fixtures/direct-lan-streams/cancellation/open.rs
[cancel-transfer]: ../tests/fixtures/direct-lan-streams/cancellation/transfer.rs
[cancel-module]: ../tests/fixtures/direct-lan-streams/cancellation.rs
[cancel-evidence]: ../.cairn/archive/2026-11-29-admit-direct-lan-streams/evidence/cancellation-20261117/checks.json
[unreachable-service]: ../crates/molten-fabric-transport/src/cross_process/tests/direct.rs
[oxide-sink]: https://github.com/oxidecomputer/cancel-safe-futures/blob/ca46c04cce2c7de8eb56be2329abd2c56282a4a3/src/sink/mod.rs
[oxide-permit]: https://github.com/oxidecomputer/cancel-safe-futures/blob/ca46c04cce2c7de8eb56be2329abd2c56282a4a3/src/sink/permit.rs
[oxide-join]: https://github.com/oxidecomputer/cancel-safe-futures/blob/ca46c04cce2c7de8eb56be2329abd2c56282a4a3/src/macros/join_then_try.rs
[oxide-coop]: https://github.com/oxidecomputer/cancel-safe-futures/blob/ca46c04cce2c7de8eb56be2329abd2c56282a4a3/src/coop_cancel.rs
[oxide-mutex]: https://github.com/oxidecomputer/cancel-safe-futures/blob/ca46c04cce2c7de8eb56be2329abd2c56282a4a3/src/sync/mutex.rs

## Qualification and exact external prerequisites

The executable consumer fixture is `tests/directlanstreams.rs`. Its parent launches independently configured listener/client/raw-peer child processes, observes readiness, bounds and reaps children, and uses real private Unix sockets. The earlier fifteen direct-stream cases cover multi-frame request/response, crossed listener context, wrong authenticated peer, stale generation/restart, current authority revocation, wrong ALPN/resource scope, oversized prefix, slow partial header, disconnect, actual consumed-data ACK loss, concurrent connection refusal, cancellation and drain; a later case covers receiver saturation. Its in-process [cancellation module][cancel-module] adds the 19 barrier scenarios above. The 2026-11-17 parent run passed 44 tests (16 direct-stream cases, 19 cancellation scenarios and nine workspace controls); the earlier 24-test record predates the cancellation scenarios. The standalone child-role entrypoint is ignored only when enumerated without parent-provisioned configuration; the parent invokes it during real cases.

Parent verification commands, **not run by the implementation workers**:

```sh
cargo test -p molten-core fabric_transport::receive
cargo test -p molten-core --doc
cargo test -p molten --lib fabric_transport
cargo test -p molten --doc
MOLTEN_DIRECT_STREAM_EVIDENCE_DIR="$PWD/target/direct-stream-evidence-review-1" \
  cargo test -p molten --test directlanstreams -- --test-threads=1
```

Choose a fresh explicit evidence directory for each retained run. Each case is create-only and retains native listener/client `.preserves` outputs plus `artifact-index.preserves` binding their canonical hashes. Payload fixtures, raw locators, private keys and local socket paths are not copied. Without the retention variable, ordinary test-workspace cleanup applies. This index is a bounded child-output inventory, not independent two-host/process attestation or a fabricated passing qualification receipt.

`MOLTEN_TEST_DIRECT_LAN_IP=<explicit-local-unicast-IP>` selects a named local NIC for the same-host suite. Without it the suite uses explicit loopback, under the distinct direct-stream profile. Neither variant becomes actual two-host qualification. Existing `cluster fabric-transport-run`/`fabric-transport-verify` remain the unchanged legacy loopback distinct-process rail.

External acceptance ran on 2026-11-29 ([tasks and evidence](../.cairn/archive/2026-11-29-admit-direct-lan-streams/tasks.md)). The [two-host mode](#two-host-mode-and-runbook) passed all 16 cases between britton-desktop and aspen3 at `595645f0e`, over the onix-core `aspen-direct-stream` rule. Kiln's migration bridge, pinned to Molten `7d1cbbb9f` (the same product code), carried a Cloud Hypervisor v54 precopy migration from aspen1 to aspen3: the positive case delivered with the destination left `Paused`, and all nine fault cases matched, the backpressure case with `--seccomp log` on the destination VMM. Those runs cover these hosts, this LAN and these revisions only; a local `/dev/kvm` device is not a second host or a migration run, and a new revision or host pair needs its own run. [Kiln #54](https://github.com/OnixResearch/kiln/issues/54), [#53](https://github.com/OnixResearch/kiln/issues/53) and [#55](https://github.com/OnixResearch/kiln/issues/55) retain channel integration, paired state transfer/paused handoff and live-migration qualification respectively. Host-local memfds must never be serialized across hosts, and a byte-stream receipt cannot authorize destination resume.

## Two-host mode and runbook

`direct_stream_two_host_qualification` in `tests/directlanstreams.rs` runs the fifteen separate-process cases and the crossed-context case between two real machines. It is `#[ignore]`d, inventoried as `two-host-lan`/`environment-blocked` in `config/testing/ignored-tests.toml`, and runs only when `MOLTEN_DIRECT_STREAM_TWO_HOST` names a settings file. Without that variable it fails instead of passing vacuously, and it never falls back to same-host execution. The same-host tests are unchanged.

Placement: the listener role runs on the host that runs the parent, bound to `listener_ip:listener_port`. Client and raw-peer roles (including the concurrent-connection and queue-saturation probes) run on the second host, bound to `client_ip` with ephemeral ports because those cases hold two client endpoints at once. ssh carries orchestration only: one owned control connection copies each published handoff to the client host, launches each remote role from the same test binary with `env -i` under a 90-second `timeout`, polls client-side readiness files and copies client evidence back. ssh hands every orchestration script to the client user's login shell, which need not be POSIX (aspen3's is fish), so the scripts use only simple commands joined by `;`, `&&` and `||`, and the parent refuses a path containing a backslash, which fish and POSIX sh quote differently. The stream itself uses the direct profile on the LAN path; relay and discovery are not configurable. While `queue-saturation` waits for the listener's `receiver-paused` marker, the parent also watches the client role: a client that exits before dialing is reported with its own log, not as the listener's later total-deadline `Timeout`.

Settings (`molten-direct-stream-two-host-settings-v1`, JSON, unknown fields rejected, nothing defaulted):

| Field | Rule |
| --- | --- |
| `remote_ssh_target` | ssh destination for the client host: letters, digits, `.`, `-`, `_`, `@`, not starting with `-` |
| `remote_binary`, `remote_root` | Absolute client-host paths: the copied test binary, and an existing directory under which each run creates its own create-only private run directory `run-<parent pid>` (removed at the end of the run). Each client role binds its protected Unix socket at `<remote_root>/run-<pid>/<case>/client-socket-<generation>/service.sock`, and a Unix socket address holds at most 107 path bytes on Linux. Before it opens ssh, the parent refuses a `remote_root` under which any case's socket path would exceed that limit (`two-host-socket-path-too-long`). `queue-saturation` is the longest case: with a 7-digit pid, `remote_root` may be at most 49 bytes. |
| `listener_ip`, `client_ip` | Distinct, same-family numeric unicast addresses; unspecified, loopback, multicast, broadcast and link-local are refused |
| `listener_port` | Fixed nonzero UDP port of the listener |
| `listener_key`, `client_key` | Absolute paths of each host's own 32-byte secret; regular file, no group/world access. The client key is read only on the client host. |
| `relay`, `discovery` | Must be `"disabled"` |
| `source_revision`, `build_ref` | The 40-hex Aspen commit and an operator description of the build; recorded next to the measured binary BLAKE3 |
| `evidence_dir` | Absolute path of a fresh directory (its parent must exist), normally `evidence/two-host-<YYYYMMDD>` under the Cairn change that requests the run |

Before any case, each host reports its public EndpointId, host name, kernel release, BLAKE3 of `/etc/machine-id` and BLAKE3 of its test binary. The parent refuses equal EndpointIds, machine ids or host names, and different binaries. Each role then holds only its own secret plus both public EndpointIds, and refuses a secret that does not derive its exchanged identity.

Each case is retained under `<evidence_dir>/<case>/` with the claim `two-host-child-output-bound-by-run-manifest-not-kiln-or-vm-qualification`. `run-manifest.preserves` (canonical) and `run-manifest.txt` record the run id; the source revision, build description and binary BLAKE3; the profile, `direct-ip` path class, `relay-disabled`, `discovery-disabled`, `explicit-unicast-bind` and port; each host's role, EndpointId, BLAKE3 of its host name, machine-id digest, kernel release and address (scope class such as `private-ipv4`, BLAKE3 of the exact `ip:port` or `ip` text, and the fixed port or `ephemeral`); each case's result, wall time and listener/client evidence summary (evidence ref, authenticated peer, delivery, terminal, path, bytes and duration); totals; start/finish times; and non-claims (`not-kiln-or-cloud-hypervisor-qualification`, `not-vm-migration-resume-or-placement-authority`, `not-throughput-wan-or-nat-qualification`). Host names and LAN addresses appear only as digests because published evidence must not carry them ([Publishing evidence](../CONTRIBUTING.md#publishing-evidence)); check them against the private settings with `printf %s 192.168.1.252:$PORT | b3sum`. A case fails if its evidence authenticates any peer other than the other host's key, or if a delivered stream used a path other than `direct-ip`. The manifest is written even when cases fail, and the test then fails. Failure diagnostics have the settings paths, addresses, ssh target, host names, temporary directory and home directory replaced by placeholders. The crossed-context case denies before binding, so it runs on the listener host only and exercises no network path.

Runbook for the parent, with britton-desktop (`192.168.1.252`, listener and parent) and aspen3 (`192.168.1.132`, client, reached as `aspen3-1`). The parent holds the machine claims and sets four shell variables first: `PORT=47923` (the listener port the host firewall declares), `REV` (the 40-hex Aspen commit under test), `ASPEN_WORKTREE` (the absolute path of the Aspen worktree on britton-desktop that will hold the evidence) and `CHANGE` (the active Cairn change that requests the run and keeps its evidence).

The firewall is declared, not opened per run. onix-core `ad87c338` defines the `aspen-direct-stream` tag, which accepts UDP 47923 from `192.168.1.0/24` on the host's LAN interfaces with a counted rule; britton-desktop and aspen3 carry it. Do not add or delete `nft` rules for a run: steps 4 and 6 only read the declared rule and its packet counter, which must rise across the run.

```sh
# 1. Build once on leviathan, from an Aspen worktree at $REV; print the test binary path.
aremote 'cargo test -p molten --test directlanstreams --no-run --message-format=json' \
  | jq -rR 'fromjson? | select(.reason == "compiler-artifact" and .target.name == "directlanstreams" and .profile.test) | .executable'
BIN=<printed path>

# 2. On britton-desktop: fetch the binary and its runtime closure, then copy both to aspen3.
mkdir -p -m 700 ~/aspen-two-host
scp "leviathan:$BIN" ~/aspen-two-host/directlanstreams
ssh leviathan "ldd '$BIN'" | grep -o '/nix/store/[^/ ]*' | sort -u > ~/aspen-two-host/closure.txt
nix copy --from ssh-ng://leviathan $(cat ~/aspen-two-host/closure.txt)
ssh aspen3-1 'mkdir -p -m 700 ~/aspen-two-host/runs'
scp ~/aspen-two-host/directlanstreams aspen3-1:aspen-two-host/directlanstreams
nix copy --to ssh-ng://aspen3-1 $(cat ~/aspen-two-host/closure.txt)

# 3. Independent keys, each generated on its own host (aspen3's login shell is fish, so wrap in sh -c).
(umask 077 && head -c 32 /dev/urandom > ~/aspen-two-host/listener.key)
ssh aspen3-1 "sh -c 'umask 077 && head -c 32 /dev/urandom > ~/aspen-two-host/client.key'"

# 4. Confirm the declared rule from the onix-core aspen-direct-stream tag; note its packet counter.
ssh root@britton-desktop.clan 'nft list chain inet nixos-fw input-allow | grep 47923'

# 5. Settings, then the run (from britton-desktop). Both hosts use the same home path.
cat > ~/aspen-two-host/settings.json <<EOF
{
  "schema": "molten-direct-stream-two-host-settings-v1",
  "remote_ssh_target": "aspen3-1",
  "remote_binary": "$HOME/aspen-two-host/directlanstreams",
  "remote_root": "$HOME/aspen-two-host/runs",
  "listener_ip": "192.168.1.252",
  "client_ip": "192.168.1.132",
  "listener_port": $PORT,
  "listener_key": "$HOME/aspen-two-host/listener.key",
  "client_key": "$HOME/aspen-two-host/client.key",
  "relay": "disabled",
  "discovery": "disabled",
  "source_revision": "$REV",
  "build_ref": "cargo test -p molten --test directlanstreams --no-run, Aspen dev shell on leviathan, $(basename "$BIN")",
  "evidence_dir": "$ASPEN_WORKTREE/.cairn/changes/$CHANGE/evidence/two-host-$(date -u +%Y%m%d)"
}
EOF
cd ~/aspen-two-host
MOLTEN_DIRECT_STREAM_TWO_HOST="$PWD/settings.json" timeout 1800 ./directlanstreams \
  --exact direct_stream_two_host_qualification --ignored --nocapture --test-threads=1 2>&1 | tee two-host.log

# 6. Read the counter again; it must have risen. Nothing to close: the rule is declared.
ssh root@britton-desktop.clan 'nft list chain inet nixos-fw input-allow | grep 47923'

# 7. Before committing, scan the new evidence for host material.
cd "$ASPEN_WORKTREE"
python3 scripts/evidence-publication-guard.py \
  $(git ls-files --others --exclude-standard ".cairn/changes/$CHANGE/evidence")
```

`nix copy --from`/`--to` needs a trusted Nix user on the receiving store. Both client roles use ephemeral source ports, so aspen3 needs no inbound rule: its outbound flows to `192.168.1.252:$PORT` are tracked. aspen3's `192.168.1.132` is DHCP-assigned; a role fails to bind if the address has moved, so confirm it with `ssh aspen3-1 ip -4 addr show eth0` first. A move outside `192.168.1.0/24` also leaves the declared rule. The two CPUs differ (Ryzen 9 9950X3D and Ryzen AI MAX+ 395), which does not matter for this byte-stream run but rules it out as a homogeneous VM-migration pair. A passing run qualifies the Aspen profile between these two hosts only; the Kiln bridge and Cloud Hypervisor precopy run stay open.

## IPv6 address hints and host-local scope

IP hints cross host boundaries in two places: node live tickets (`live_ticket_address_refs` exports, `live_ticket_endpoint_addr` imports) and cross-process endpoint locators (`endpoint_locators` exports, `endpoint_addr` imports). Both use the shared admission in [`crates/molten-fabric-transport/src/address/mod.rs`](../crates/molten-fabric-transport/src/address/mod.rs). Direct-stream bind addresses are local configuration, not exchanged hints; `validate_bind` keeps its own explicit-unicast rule.

An exchanged hint admits unicast IPv4 (including loopback) and unicast IPv6 (global, unique-local or loopback) with zero `flowinfo` and zero `scope_id`. It rejects unspecified and multicast addresses, link-local IPv6, a nonzero flow label (the textual form cannot carry it), and a nonzero scope id (an interface index on the sender does not name an interface on the receiver). Producers omit local addresses outside this domain rather than publishing them in a lossy or host-local form; consumers reject such a hint, naming the field, instead of reinterpreting it. For every admitted hint the textual round trip preserves address, port, flow label and scope.

Compatibility: loopback tickets and unscoped IPv4 or IPv6 hints are unchanged. A ticket or locator carrying a scoped, link-local or flow-labelled IPv6 hint, which earlier code accepted or silently truncated, is now rejected; no supported consumer dials link-local or scoped peers. Hints stay subordinate to the authenticated Iroh identity, admitted peer context, protocol and generation, and admitting a hint grants no authority.
