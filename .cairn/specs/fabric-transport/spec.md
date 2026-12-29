# Fabric Transport Specification

## Purpose

Defines the `fabric-transport` capability.

## Requirements

### Requirement: Extensions use a canonical transport port
r[molten.fabric_transport.port_contract] Aspen MUST expose versioned canonical transport commands and events for protocol registration, dial, accept, session state, streams, framed messages, optional datagrams, flow-control credits, cancellation, close, and failures. Transport ids and handles MUST be opaque, canonical, scoped to the active service generation, and independent of live-adapter runtime types.

#### Scenario: Protocol core uses adapter-neutral values
- GIVEN a running extension has an admitted transport binding
- WHEN its protocol core dials a peer and opens a stream
- THEN it submits canonical commands and receives canonical events
- AND it does not receive an Iroh, socket, executor, or simulator-owned object.

#### Scenario: Unsupported capability denies
- GIVEN an extension requests datagrams from a transport profile that does not declare them
- WHEN command validation runs
- THEN the command denies before adapter I/O
- AND diagnostics identify the unsupported capability and selected profile.

### Requirement: Protocol registration is unique and generation-fenced
r[molten.fabric_transport.protocol_registration] Aspen MUST require an explicit capability and admitted descriptor before a system extension can own a protocol or ALPN. Active registrations MUST bind protocol identity and version, extension identity, service generation, listener bounds, framing profile, and cleanup policy. Conflicting, duplicate, stale-generation, unauthorized, or unsupported registrations MUST deny.

#### Scenario: Admitted protocol activates
- GIVEN a running service generation holds protocol-registration authority and a compatible transport binding
- WHEN it registers an unowned protocol descriptor
- THEN the registry atomically activates routing to that generation.

#### Scenario: Replacement cannot race a stale listener
- GIVEN a service generation is draining and a replacement generation is admitted
- WHEN registration ownership transfers
- THEN new sessions route only to the replacement after atomic activation
- AND stale callbacks cannot accept sessions for the old generation.

### Requirement: Sessions and streams have canonical lifecycle events
r[molten.fabric_transport.session_streams] Aspen MUST define legal lifecycle transitions and terminal outcomes for outbound and inbound sessions, streams, framed messages, optional datagrams, half-close, full close, reset, refusal, timeout, cancellation, and adapter failure. Events MUST correlate to the originating command or listener and active service generation.

#### Scenario: Bidirectional stream completes
- GIVEN an active session and available stream budget
- WHEN the extension opens a bidirectional stream, exchanges bounded frames, and closes both directions
- THEN events preserve per-stream ordering and end in one canonical terminal state.

#### Scenario: Event for unknown handle is rejected
- GIVEN an adapter emits an event for an unknown, closed, or wrong-generation transport id
- WHEN event routing runs
- THEN routing denies or quarantines the adapter event
- AND does not deliver it to extension code.

### Requirement: Transport flow control and cancellation are bounded
r[molten.fabric_transport.flow_control] Aspen MUST enforce admitted bounds for listeners, sessions, streams, frames, queued events, queued bytes, in-flight bytes, and operation deadlines. The port MUST expose explicit credit or readiness, backpressure, cancellation, and terminal events so neither adapter nor extension requires an unbounded hidden queue.

#### Scenario: Sender observes backpressure
- GIVEN a stream has consumed its admitted send credit
- WHEN the extension submits another frame
- THEN the port delays or rejects it according to the declared profile
- AND restores progress only through an explicit credit, readiness, cancellation, or terminal event.

#### Scenario: Oversized frame is denied before callback
- GIVEN a remote peer sends a frame larger than the admitted framing bound
- WHEN the live or simulated adapter parses the outer frame
- THEN it denies or resets according to policy before delivering the payload to extension code.

### Requirement: Transport identity is separate from authority
r[molten.fabric_transport.identity_separation] Aspen MUST represent authenticated transport peer identity, membership identity, application principal, trust decision, and capability authority as separate canonical refs. Connectivity or possession of a transport identity MUST NOT by itself grant cluster membership, service access, protocol authority, or extension capabilities.

#### Scenario: Authenticated peer still requires service authorization
- GIVEN a transport adapter authenticates a remote peer identity
- WHEN that peer opens an extension protocol
- THEN service policy evaluates the relevant membership, principal, and capability evidence separately before request admission.

#### Scenario: Unknown peer has no ambient cluster authority
- GIVEN an authenticated transport peer is absent from the admitted membership view
- WHEN it sends a cluster-internal protocol message
- THEN the message denies unless an explicit bootstrap or guest policy permits it.

### Requirement: Live and simulated transport preserve one contract
r[molten.fabric_transport.live_sim_parity] Aspen MUST provide live and deterministic-simulation transport adapters that implement the same canonical command, event, lifecycle, flow-control, cancellation, identity, and failure contract. Protocol state-transition code SHOULD run unchanged across those adapters and MUST NOT branch on hidden adapter state.

#### Scenario: Shared trace matches
- GIVEN a deterministic protocol fixture that excludes declared adapter-specific metadata
- WHEN it runs against live loopback and simulation adapters
- THEN canonical protocol transitions and terminal outcomes match the fixture's allowed trace set.

#### Scenario: Adapter-specific behavior is declared
- GIVEN one adapter supports an optional transport capability or reports different diagnostic metadata
- WHEN its profile is registered
- THEN the difference is explicit in capability and non-claim fields
- AND it is not presented as base-port behavior.

### Requirement: Transport failures and delivery non-claims are explicit
r[molten.fabric_transport.failure_semantics] Aspen MUST classify local refusal, remote refusal, disconnect, reset, timeout, partition, malformed input, overload, cancellation, adapter failure, and uncertain delivery. The base transport port MUST NOT claim durable delivery, exact-once delivery, transactional messaging, global ordering, automatic retry safety, membership, consensus, or protocol-level success.

#### Scenario: Delivery is uncertain after disconnect
- GIVEN a frame was submitted and the connection fails before a definitive acknowledgement boundary
- WHEN the port reports completion
- THEN it reports an uncertain-delivery outcome rather than success or non-delivery certainty.

#### Scenario: Retry is extension-owned
- GIVEN an operation ends with an uncertain or retryable transport outcome
- WHEN no higher-level retry policy was selected
- THEN the base port does not automatically repeat the operation.

### Requirement: Transport evidence and readback are bounded
r[molten.fabric_transport.evidence] Aspen MUST emit canonical evidence for protocol registration, ownership transfer, listener activation and cleanup, material session failures, and selected aggregate traffic/resource boundaries. Operator readback MUST remain bounded and MUST NOT expose payloads or secrets by default.

#### Scenario: Registration evidence is inspectable
- GIVEN a protocol listener is active
- WHEN an authorized operator requests status
- THEN readback identifies the protocol, owning extension generation, transport profile, framing and resource bounds, and latest lifecycle evidence ref.

#### Scenario: Traffic evidence avoids packet receipts
- GIVEN a high-throughput extension exchanges many frames
- WHEN the default production evidence profile is active
- THEN aggregate counters and semantic boundary refs may be recorded
- AND one receipt per packet or frame is not required.

### Requirement: Transport validation covers positive and negative paths
r[molten.fabric_transport.final_validation] Aspen MUST run shared adapter conformance plus positive and negative tests for registration, generation fencing, framing, stream lifecycle, identity separation, backpressure, cancellation, malformed input, partitions, timeouts, uncertain delivery, drain, and cleanup.

#### Scenario: Shared adapter fixture passes
- GIVEN conforming live-loopback and deterministic-simulation adapters
- WHEN the shared suite runs
- THEN both satisfy the canonical transport contract.

#### Scenario: Non-conforming adapter denies production admission
- GIVEN an adapter loses terminal events, bypasses bounds, leaks implementation handles, or grants transport identity ambient authority
- WHEN conformance and admission run
- THEN production admission denies with a specific failed invariant.

### Requirement: Cross-process endpoints are explicit and capability-bound
r[molten.fabric_transport.cross_process_endpoint] Aspen MUST represent a live cross-process endpoint as a versioned canonical descriptor binding the exact transport profile, protocol and ALPN, public endpoint identity, owning extension and service, active generation, admitted locator cohort and disclosure policy, framing and resource profile, validity cohort, and descriptor identity. Export and import MUST exclude private key material, bearer authority, ambient paths, and raw adapter handles. Default evidence and status MUST bind redacted locator classes or refs rather than render raw direct or relay locators. Endpoint possession or successful import MUST NOT grant membership, protocol authority, application capability, or trust.

#### Scenario: Exact endpoint descriptor is admitted
- GIVEN a listener generation holds the required transport and protocol-registration capabilities
- WHEN it exports a descriptor and a client imports it with matching profile, protocol, owner, generation, endpoint identity, and peer context
- THEN endpoint admission returns a canonical dial plan
- AND the descriptor remains connectivity information rather than authority.

#### Scenario: Stale or mismatched descriptor denies before dial
- GIVEN an imported descriptor has a stale generation, wrong protocol or profile, unexpected endpoint identity, incompatible peer context, or an undeclared locator cohort
- WHEN endpoint admission runs
- THEN it denies before adapter I/O
- AND diagnostics identify the mismatched binding without selecting a fallback endpoint.

#### Scenario: Default readback redacts topology
- GIVEN an admitted endpoint descriptor contains direct or relay locator details needed for explicit handoff
- WHEN default evidence or operator status is rendered
- THEN it emits only admitted redacted locator classes or canonical refs
- AND it does not expose the raw locator details.

### Requirement: Cross-process listeners are supervised and generation-fenced
r[molten.fabric_transport.cross_process_listener] Aspen MUST expose explicit start, ready, accept, drain, cancellation, close, cleanup, failure, and replacement transitions for long-lived live listeners. Listener identity and callbacks MUST bind protocol ownership, service generation, transport profile, endpoint descriptor, listener and session bounds, and cleanup policy. Descriptor publication MUST occur only after endpoint setup, exact ALPN activation, registration ownership, and readiness pass. Drain, registration revocation, capability revocation, or profile revocation MUST stop new accepts before bounded existing-session handling, and stale or replaced generations MUST NOT deliver protocol callbacks.

#### Scenario: Listener drains and cleans up
- GIVEN an admitted listener is ready and owns active bounded sessions
- WHEN its service generation enters drain
- THEN new accepts stop before existing sessions follow the declared grace and cancellation policy
- AND the listener reaches a terminal state with cleanup evidence.

#### Scenario: Stale listener callback is fenced
- GIVEN protocol ownership has transferred to a replacement generation
- WHEN the old listener reports a new accept or frame
- THEN routing rejects or quarantines the callback before extension delivery
- AND the replacement generation remains the only active owner.

#### Scenario: Descriptor is not published before readiness
- GIVEN endpoint setup succeeded but exact ALPN activation, registration ownership, or readiness is incomplete or revoked
- WHEN descriptor publication is requested
- THEN publication denies
- AND no client-admissible endpoint artifact is emitted.

### Requirement: Cross-process sessions preserve the canonical transport contract
r[molten.fabric_transport.cross_process_session] Aspen MUST route cross-process dial, accept, session, stream, frame, acknowledgement, credit, cancellation, close, and failure observations through the accepted canonical transport command and event contract. The live shell MUST enforce outer framing and declared session, stream, queue, byte, credit, deadline, and cancellation bounds before callback delivery. Failure after submission and before a definitive acknowledgement MUST remain uncertain delivery, and the base shell MUST NOT retry automatically.

#### Scenario: Separate processes exchange one bounded frame
- GIVEN distinct listener and client processes hold compatible admitted endpoint, protocol, profile, identity, capability, and resource inputs
- WHEN the client opens a session and exchanges a frame through the declared acknowledgement boundary
- THEN both processes observe canonical adapter-neutral lifecycle events
- AND no Iroh, QUIC, socket, executor, or child-process handle enters protocol code.

#### Scenario: Disconnect before acknowledgement is uncertain
- GIVEN a frame has been submitted across a live cross-process session
- WHEN the connection terminates before the configured acknowledgement boundary
- THEN the terminal event reports uncertain delivery
- AND the transport shell does not repeat the frame without an extension-owned retry decision.

### Requirement: Distinct-process evidence is required for distributed transport claims
r[molten.fabric_transport.distinct_process_evidence] Aspen MUST require parent-observed separate listener and client process lifecycles, explicit endpoint handoff, distinct invocation identities, bounded readiness and teardown, matching child terminal statuses, and matching endpoint/profile/protocol/service-generation evidence before classifying a transport run as distinct-process live evidence. Child-authored separation claims, same-process loopback, structurally plausible receipts, shared hidden adapter state, or ambient socket exchange MUST NOT satisfy that classification. Evidence MUST exclude payload bytes, secrets, raw process ids, raw locators, and runtime handles.

#### Scenario: Receipt-first two-process run is classified correctly
- GIVEN the receipt-first harness launches listener and client roles as separate bounded child processes
- WHEN endpoint handoff, frame exchange, acknowledgement or failure classification, cancellation, and cleanup complete
- THEN the parent receipt binds both participant identities and canonical transport evidence
- AND offline verification can distinguish the run from same-process loopback.

#### Scenario: Same-process loopback cannot promote a live claim
- GIVEN the existing Iroh loopback fixture passes its canonical transport checks
- WHEN a consumer requests distinct-process transport evidence
- THEN admission denies the promotion
- AND reports that separate participant and endpoint-handoff evidence is missing.

#### Scenario: Child-only process claims are insufficient
- GIVEN listener and client artifacts claim distinct roles without matching parent-observed child starts, endpoint handoff, and terminal statuses
- WHEN offline verification classifies the run
- THEN distinct-process admission denies
- AND diagnostics identify the missing independent process observations.

### Requirement: Cross-process transport validation covers denial and cleanup paths
r[molten.fabric_transport.cross_process_validation] Aspen MUST run positive and negative pure-core, live-shell, and distinct-process tests for endpoint export and import, atomic readiness and publication, registration/capability/profile revocation, locator disclosure, protocol/profile/peer compatibility, generation fencing, listener replacement, framing, flow control, deadlines, acknowledgement, uncertain delivery, cancellation, drain, parent-observed child separation, child teardown, cleanup, identity separation, handle leakage, ambient fallback, and non-claims.

#### Scenario: Conforming separate-process adapter passes
- GIVEN a live listener and client shell implement the canonical contract with bounded resources and terminal cleanup
- WHEN shared and distinct-process conformance runs
- THEN the positive exchange and required negative paths pass
- AND the resulting evidence remains scoped to the exact run and profile.

#### Scenario: Leaked task or ambient fallback denies conformance
- GIVEN a shell leaves a listener or child alive after terminal cancellation, uses an undeclared ambient socket, bypasses endpoint admission, or leaks an adapter handle
- WHEN conformance and production admission run
- THEN admission denies with a specific failed invariant
- AND no distributed transport claim is emitted.

### Requirement: Exchanged IP hints have an explicit admitted domain
r[molten.fabric_transport.ip_hint_domain] IP connection hints exchanged between hosts MUST be limited to unicast IPv4 and unicast IPv6 with zero flow label and zero scope id, excluding unspecified, multicast and link-local addresses. Producers MUST NOT publish a hint outside that domain, consumers MUST reject one, and every admitted hint MUST round-trip its address, port, flow label and scope. Local bind configuration MAY follow a separate policy, and admitting a hint MUST NOT grant identity, membership or authority.

#### Scenario: A sender's scope does not select a receiver interface
- GIVEN a link-local IPv6 hint carrying the sender's numeric interface index
- WHEN the sender exports hints or the receiver imports that hint
- THEN the sender omits it and the receiver rejects it, naming the scope
- AND the receiver never dials through its own interface with that index.

#### Scenario: Admitted hints round-trip
- GIVEN a unicast IPv4 hint or an unscoped, flow-label-free unicast IPv6 hint
- WHEN it is exported as text and imported
- THEN its address, port, flow label and scope are unchanged.

### Requirement: Live Raft Iroh ingress authenticates actual peer identity and isolates remote connection failures
r[molten.fabric_transport.raft_peer_auth_and_isolation] The cross-process Iroh listener MUST derive `observed_peer_context_ref` from the actual authenticated remote `EndpointId` rather than echoing its own expected context, `received_event` MUST verify that the authenticated remote identity matches `envelope.from`, and per-connection handshake stalls or peer timeouts MUST be isolated without terminating `ReplicaIngressPump`.

#### Scenario: Spoofed envelope.from is rejected
- GIVEN an authenticated QUIC peer sends a Raft envelope whose `from` field names a different voter
- WHEN `received_event` validates the incoming message
- THEN the message MUST be rejected and counted as an authentication failure without reaching the Raft state machine.

#### Scenario: Stalled remote handshake does not kill replica ingress
- GIVEN an untrusted or partitioned peer opens a connection and stalls during handshake or close
- WHEN `ReplicaIngressPump` polls ingress
- THEN the stalled connection MUST time out and drop cleanly while the replica continues serving healthy peers.

### Requirement: Sans-I/O protocol and session state machines live in a no_std kernel
r[molten.fabric_transport.no_std_protocol_session_kernel] Protocol session transitions and sans-I/O protocol cores (`src/protocol/{session,sans/io}`) MUST live in a `#![no_std]` + `alloc` crate (`molten-protocol-session-core`) with zero socket, Tokio, or filesystem dependencies.

#### Scenario: Protocol session transitions run without std
- GIVEN a protocol session state and incoming canonical frame bytes
- WHEN `molten-protocol-session-core` steps the state machine under `#![no_std]`
- THEN it MUST emit deterministic next-state transitions and outbound frame buffers with zero live I/O.

### Requirement: Live-service unicast binds are explicitly admitted
r[molten.fabric_transport.live_service_unicast_bind] The default cross-process Iroh capability MUST bind only explicit loopback addresses. A non-test non-loopback bind MUST be admitted only through a typed unicast bind admission naming the exact socket (IP and nonzero listener port) and a content admission reference. The listener MUST bind only that socket, and clients only that IP. These MUST deny before any socket binds: unspecified, multicast, broadcast (255.255.255.255 only), link-local, loopback and IPv4-mapped IPs; any IPv6 scope id or flow label; port 0; a second unicast admission; a malformed reference. Listener and client bind evidence MUST record the bind class, derived from the bound address, and the admission reference in memory; it is not serialized into run evidence. EndpointId peer admission and `ip_hint_domain` export MUST NOT change. Non-claims: the bind is LAN-only, and relay, discovery, port mapping and WAN reachability MUST remain unsupported; admission makes no production-readiness claim; and it gives no protection against unauthenticated LAN handshake load on the listener's serial accept slot.

#### Scenario: Admitted unicast bind serves
- GIVEN a capability admitted for one unicast socket
- WHEN a listener binds that socket and an admitted client dials it
- THEN one frame is exchanged and both record `admitted-unicast` with the admission reference

#### Scenario: Unadmitted or scoped bind denies before binding
- GIVEN the default capability, one admitted for another IP or port, or a scoped socket
- WHEN a listener binds a non-loopback socket outside its admission
- THEN binding is denied before any socket opens

### Requirement: Direct-LAN streaming is explicitly admitted
r[molten.fabric_transport.direct_lan] The direct profile MUST bind actual authenticated EndpointId to peer context, exact service/protocol/ALPN, remote role and generation before payload or protected local resource opening. Current operation authority MUST be separately resolved. Relay/discovery MUST remain unsupported and early-data lifecycle mutation MUST deny.

#### Scenario: Wrong peer denies
- GIVEN an authenticated but unexpected peer
- WHEN admission runs
- THEN no protected socket opens or payload callback runs.

### Requirement: Receive admission precedes authority resolution
r[molten.fabric_transport.receive_gate] Direct inbound sessions MUST pass a deterministic bounded per-source time budget before expensive service authority resolution. Accepted handler input MUST have no public constructor. In-budget existing transition bytes MUST remain unchanged.

#### Scenario: Source budget is exhausted
- GIVEN the source consumed its injected-time budget
- WHEN another session arrives
- THEN a typed rate denial occurs before authority resolution.

### Requirement: Streaming preserves bounds and uncertainty
r[molten.fabric_transport.direct_stream_bounds] Direct streams MUST bound connection/stream counts, frame/total bytes, queued and in-flight memory, frame work, idle and total deadlines. Cancellation, half-close, reset, drain and cleanup MUST be explicit. Consumed bytes MUST NOT be silently replayed; failure without definitive ACK MUST remain uncertain. Same-host evidence MUST NOT become two-host or Kiln qualification.

#### Scenario: Acknowledgement is lost
- GIVEN bytes were consumed or submitted
- WHEN no definitive acknowledgement arrives
- THEN reconciliation evidence reports uncertainty without automatic retry.

#### Scenario: Protected opening is interrupted
- GIVEN the protected-service open future may already have performed an effect
- WHEN cancellation or a deadline drops it before it returns a socket
- THEN delivery remains uncertain despite zero transport byte counters, and cleanup observation is reported separately.

#### Scenario: The caller drops a running operation
- GIVEN a listener reservation or registered request has been consumed
- WHEN the caller drops the public operation future before terminal cleanup
- THEN no success receipt is manufactured, unobserved listener capacity is not reused, and the registered request cannot be replayed.

### Requirement: Continuity and workspace system-extension fabric ports register fail-closed
r[molten.fabric_transport.continuity_workspace_port_registry] Aspen MUST register four explicit, optional system-extension fabric ports in its canonical fabric port registry (`molten.fabric.port-descriptor.v1`, `molten.fabric.port-registry.v1`, `molten.fabric.port-binding.v1`): `onix.mesh.continuity.dataspace.v1`, `onix.mesh.drop.v1`, `onix.mesh.lease.v1`, and `onix.mesh.lens.v1`. Each port descriptor MUST bind exact version, mechanism class, canonical input and output schema refs, required authority and resource classes, determinism and replay classes, explicit non-claims, and default-off enablement (`enabled = false`). Frames traversing these four ports MUST carry canonical packed Preserves values (`molten-preserves-core::PackedValue`, without annotations or trailing bytes) identified by domain-separated lowercase BLAKE3 digests over multiplexed `IrohPeerMesh` (`molten/mesh-pool/2`). Port resolution MUST reject unknown, duplicate, disabled, incompatible, stale-generation, or over-authorizing bindings with zero silent fallback.

#### Scenario: Explicitly admitted Continuity port resolves and binds over IrohPeerMesh
- GIVEN a host policy that explicitly enables `onix.mesh.continuity.dataspace.v1` and an admitted system-extension manifest matching the exact descriptor version, schema refs, authority grants, and resource bounds
- WHEN fabric port resolution runs during system-extension activation
- THEN Aspen emits a canonical `molten.fabric.port-binding.v1` receipt binding the exact port descriptor to the active service generation
- AND routes framed canonical packed Preserves messages over `IrohPeerMesh` (`molten/mesh-pool/2`) after verifying strict canonical encoding and BLAKE3 digest identity.

#### Scenario: Noncanonical or oversized Preserves frame denies before delivery
- GIVEN an active `onix.mesh.drop.v1` or `onix.mesh.lens.v1` stream over `molten/mesh-pool/2`
- WHEN a remote peer sends a frame carrying annotated Preserves bytes, trailing bytes, non-minimal encodings, or a payload exceeding the descriptor's admitted byte, depth, or node ceiling
- THEN `molten-preserves-core` rejects the frame during strict preflight decoding
- AND Aspen emits canonical denial evidence without delivering the frame to the extension or dataspace.

#### Scenario: Version mismatch or duplicate registration denies without fallback
- GIVEN a system-extension manifest requesting `onix.mesh.lease.v2` or attempting to bind `onix.mesh.lease.v1` while another active generation owns it
- WHEN port resolution evaluates the registry
- THEN resolution denies the binding fail-closed
- AND leaves existing active port registrations and `molten/mesh-pool/2` routes unchanged.

### Requirement: Continuity and workspace ports preserve strict workload neutrality and default-off posture
r[molten.fabric_transport.continuity_workspace_workload_neutrality] Aspen MUST keep `molten-core`, `molten-node-host`, and transport adapters strictly workload-neutral when admitting `onix.mesh.continuity.dataspace.v1`, `onix.mesh.drop.v1`, `onix.mesh.lease.v1`, and `onix.mesh.lens.v1`. Aspen MUST NOT include UI widgets, Wayland protocol definitions, compositor layout engines, or desktop/mobile workload logic in any workspace crate. All four ports MUST remain disabled by default unless explicitly configured in host policy and bound to an admitted system-extension manifest, and a default-off node MUST NOT advertise them or accept unsolicited frames targeting them.

#### Scenario: Default host policy advertises no Continuity or workspace ports
- GIVEN a node starting with default host policy that does not enable any `onix.mesh.*` fabric port
- WHEN `molten-node-host` initializes the fabric port registry and `IrohPeerMesh` listener
- THEN none of `onix.mesh.continuity.dataspace.v1`, `onix.mesh.drop.v1`, `onix.mesh.lease.v1`, or `onix.mesh.lens.v1` is bound or advertised
- AND any unsolicited inbound frame targeting those port identifiers is denied before extension or dataspace dispatch.

#### Scenario: Core crates remain free of desktop or UI workload semantics
- GIVEN the `#![no_std]` kernel crates (`molten-core`, `molten-dataspace-core`, `molten-capability-authority-core`, `molten-retention-core`) and `molten-node-host`
- WHEN port admission, framing, and transport routing run in live or deterministic simulation mode
- THEN all decisions depend solely on canonical port descriptors, schema refs, authority contexts, resource bounds, and BLAKE3 identities
- AND no UI, Wayland, compositor, or application-specific payload interpretation occurs inside Aspen.
