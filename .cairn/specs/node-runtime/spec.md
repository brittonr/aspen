# Node Runtime Specification

## Purpose

Defines the `node-runtime` capability.

## Requirements

### Requirement: Production deployment profile
r[molten.prod_ops.deployment_profile] Molten MUST define an explicit production node deployment profile that records required adapters, state-root layout, source-gate evidence refs, resource limits, redaction/logging settings, live transport settings, and startup/shutdown expectations as canonical evidence.

#### Scenario: Node starts with production profile evidence
- GIVEN an operator starts a node under the production deployment profile
- WHEN startup receipts are emitted
- THEN the receipts bind the profile ref, required adapter refs, resource limits, source-gate refs, and redaction settings
- AND startup denies if required profile evidence is missing or stale.

### Requirement: Production profile scalar fields use domain contracts
r[molten.prod_ops.profile_domain_contracts.scalar_types] The production node deployment profile MUST validate evidence refs, profile names, state roots, and state layout directory fields with domain-specific Nickel contracts before exporting profile JSON.

#### Scenario: Valid scalar domains export
- GIVEN a production node profile whose refs use the supported BLAKE3 content-ref syntax, whose profile name is non-empty, whose state root is absolute, and whose layout directories are safe relative directory names
- WHEN the operator exports the profile through Nickel
- THEN the export succeeds and preserves the reviewed profile field names and values

#### Scenario: Malformed evidence ref fails early
- GIVEN a production node profile containing a malformed, uppercase, empty, or non-BLAKE3 source-gate ref
- WHEN the operator exports the profile through Nickel
- THEN the export fails before any production readiness receipt can bind that profile

#### Scenario: Unsafe state path fails early
- GIVEN a production node profile whose state root is relative or whose layout directory is absolute, empty, current-directory, parent-directory, or path-traversal shaped
- WHEN the operator exports the profile through Nickel
- THEN the export fails with a contract diagnostic for the path field

### Requirement: Production resource limits are positive integers
r[molten.prod_ops.profile_domain_contracts.positive_limits] Production profile resource limits MUST be positive integer values at the Nickel contract boundary.

#### Scenario: Positive integer limits export
- GIVEN a production profile whose queue, receipt, store, delivery-latency, and recovery-time limits are positive integers
- WHEN the operator exports the profile
- THEN the exported JSON contains numeric limit values accepted by production readiness evidence generation

#### Scenario: Non-positive or fractional limit fails
- GIVEN a production profile with a zero, negative, fractional, or non-numeric resource limit
- WHEN the operator exports the profile through Nickel
- THEN the export fails before startup or production-readiness evidence can treat the limit as reviewed

### Requirement: Production profile vocabularies are contract-bound
r[molten.prod_ops.profile_enum_contracts.allowed_vocabularies] Production profile arrays for required adapters, redaction settings, live transport settings, startup expectations, and shutdown expectations MUST accept only reviewed vocabulary values through Nickel contracts.

#### Scenario: Reviewed vocabulary values export
- GIVEN a production profile whose adapter, redaction, transport, startup, and shutdown arrays contain only reviewed vocabulary values
- WHEN the operator exports the profile through Nickel
- THEN the export succeeds and the exported values remain the reviewed strings

#### Scenario: Misspelled vocabulary value fails
- GIVEN a production profile with a misspelled or unreviewed adapter, redaction setting, transport setting, startup expectation, or shutdown expectation
- WHEN the operator exports the profile through Nickel
- THEN the export fails before the unreviewed string can be bound into production readiness evidence

### Requirement: Vocabulary growth is reviewed
r[molten.prod_ops.profile_enum_contracts.reviewed_growth] New production profile vocabulary values MUST be added through an explicit contract and documentation update rather than accepted as arbitrary text.

#### Scenario: New adapter requires contract update
- GIVEN an operator wants to require a new production adapter in the deployment profile
- WHEN the adapter name is not present in the reviewed vocabulary contract
- THEN Nickel export rejects the profile until the contract and operator documentation are updated

### Requirement: Production resource thresholds are named
r[molten.prod_ops.profile_named_units.named_thresholds] Production deployment profile resource limits MUST be expressed in Nickel through named unit and threshold constants rather than unexplained numeric literals in the concrete profile body.

#### Scenario: Named thresholds define profile limits
- GIVEN a reviewer inspects the production profile source
- WHEN they read queue, receipt, store, delivery-latency, and recovery-time limits
- THEN each limit is derived from a named Nickel constant that states the unit and reviewed threshold meaning

#### Scenario: Threshold change is review-visible
- GIVEN a production resource threshold changes
- WHEN the profile diff is reviewed
- THEN the diff names the threshold being changed rather than exposing only an unexplained numeric literal

### Requirement: Named units preserve exported profile values
r[molten.prod_ops.profile_named_units.export_stability] Replacing production profile numeric literals with named Nickel constants MUST preserve the reviewed exported JSON values unless the same change explicitly updates the threshold.

#### Scenario: Current profile export remains stable
- GIVEN the current production profile is rewritten to use named unit and threshold constants
- WHEN the operator exports the profile through Nickel
- THEN the exported resource-limit values match the previous reviewed profile export

#### Scenario: Unintended numeric drift is caught
- GIVEN a named unit or threshold edit changes an exported resource-limit value without an explicit threshold-review update
- WHEN profile fixture validation runs
- THEN validation fails and reports export drift before production readiness receipts are updated

### Requirement: Production profile requires startup evidence inputs
r[molten.prod_ops.profile_invariants.required_evidence] Production deployment profile export MUST fail unless required evidence arrays are non-empty and the required adapter list includes the reviewed core production adapter set.

#### Scenario: Complete startup evidence exports
- GIVEN a production profile with at least one source-gate input and all reviewed core production adapters listed
- WHEN the operator exports the profile through Nickel
- THEN the export succeeds and the startup receipt can bind the declared evidence and adapter refs

#### Scenario: Missing startup evidence fails
- GIVEN a production profile with no source-gate inputs or with a required core production adapter omitted
- WHEN the operator exports the profile through Nickel
- THEN the export fails before startup receipts can claim the profile is deployment-ready

### Requirement: Production state layout directories are distinct
r[molten.prod_ops.profile_invariants.layout_distinct] Production deployment profile export MUST fail when two logical state layout directories resolve to the same relative directory name.

#### Scenario: Distinct layout directories export
- GIVEN a production profile whose ledger, Redb, chunk, identity, retention, and inbox directories are distinct relative directory names
- WHEN the operator exports the profile
- THEN the exported state layout preserves each logical directory mapping

#### Scenario: Layout collision fails
- GIVEN a production profile that assigns the same relative directory name to two logical state layout entries
- WHEN the operator exports the profile through Nickel
- THEN the export fails before runtime state can be initialized with an ambiguous layout

### Requirement: Production resource limits are internally coherent
r[molten.prod_ops.profile_invariants.resource_relationships] Production deployment profile export MUST fail when resource limits contradict each other, including store capacity smaller than receipt capacity or timing limits that invert the reviewed delivery and recovery envelope.

#### Scenario: Coherent limits export
- GIVEN a production profile whose store capacity can contain the maximum receipt size and whose timing limits preserve the reviewed delivery and recovery envelope
- WHEN the operator exports the profile
- THEN the resource-limit block exports as reviewed production profile evidence

#### Scenario: Contradictory limits fail
- GIVEN a production profile whose store limit is smaller than the maximum receipt size or whose timing limits contradict the reviewed delivery and recovery envelope
- WHEN the operator exports the profile through Nickel
- THEN the export fails with a resource-limit invariant diagnostic

### Requirement: Production profile contracts are reusable
r[molten.prod_ops.profile_contract_library.reusable_module] Production deployment profile Nickel contracts and constants MUST live in a reusable module that can be imported by the checked-in profile and by validation fixtures.

#### Scenario: Profile and fixtures share one contract
- GIVEN the checked-in production profile and profile validation fixtures
- WHEN they are evaluated through Nickel
- THEN they import the same reusable production profile contract module rather than carrying copied schema definitions

#### Scenario: Contract update applies to all profiles
- GIVEN a production profile contract is tightened or extended
- WHEN profile instances and fixtures are exported
- THEN each import path observes the same reviewed contract behavior

### Requirement: Checked-in profile remains a concrete instance
r[molten.prod_ops.profile_contract_library.instance_profile] The operator-facing production profile file MUST remain a concrete deployment profile instance that applies the reusable contract to reviewed values.

#### Scenario: Operator exports concrete profile
- GIVEN an operator follows the production deployment runbook
- WHEN they export the checked-in production profile file
- THEN the exported JSON represents the concrete reviewed profile instance, not only the reusable contract module

### Requirement: Runtime does not evaluate Nickel for startup
r[molten.prod_ops.profile_contract_library.no_runtime_nickel] Node startup MUST continue to consume checked exported profile JSON and MUST NOT introduce runtime Nickel evaluation as part of production startup side effects.

#### Scenario: Startup uses exported profile evidence
- GIVEN a production node startup receives profile evidence
- WHEN startup validation runs
- THEN it validates the exported profile JSON and bound receipts without invoking a Nickel interpreter at runtime

### Requirement: Production profile contracts have positive and negative fixtures
r[molten.prod_ops.profile_contract_fixtures.positive_negative] Production profile Nickel contracts MUST be covered by positive fixtures for reviewed valid profiles and negative fixtures for malformed refs, missing evidence arrays, unsafe paths, vocabulary typos, invalid resource limits, cross-field invariant failures, and metadata errors.

#### Scenario: Reviewed profile fixture exports
- GIVEN the checked-in production profile fixture represents the reviewed valid profile
- WHEN fixture validation runs
- THEN Nickel export succeeds and the exported JSON matches the reviewed profile expectation

#### Scenario: Invalid profile fixtures fail
- GIVEN negative fixtures that each violate one production profile contract or invariant
- WHEN fixture validation runs
- THEN each negative fixture fails Nickel export and reports the expected failure class

### Requirement: Profile fixture validation is deterministic
r[molten.prod_ops.profile_contract_fixtures.validation_gate] Production profile fixture validation MUST run without live network, production credentials, mutable state roots, or ambient filesystem assumptions beyond reading source-controlled fixture files.

#### Scenario: Fixture gate runs locally
- GIVEN the repository checkout contains the profile contract and fixture files
- WHEN the profile fixture validation command runs
- THEN it deterministically reports valid positive exports and rejected negative exports using only source-controlled inputs

#### Scenario: Fixture regression blocks profile evidence update
- GIVEN a profile contract edit accidentally accepts an invalid fixture or changes the valid export unexpectedly
- WHEN the profile fixture validation command runs
- THEN validation fails before production readiness receipt expectations are updated

### Requirement: Profile fixtures are static-contract evidence only
r[molten.prod_ops.profile_contract_fixtures.evidence_boundary] Production profile fixture results MUST NOT replace runtime startup receipts, source-gate freshness checks, adapter conformance evidence, resource-pressure observations, or production drill receipts.

#### Scenario: Fixture pass does not grant runtime trust
- GIVEN all profile contract fixtures pass
- WHEN a production node startup or release gate needs live authority, source-gate, adapter, resource, or drill evidence
- THEN the normal subsystem receipts remain required and fixture results alone are insufficient

### Requirement: Production profile exports carry schema metadata
r[molten.prod_ops.profile_schema_metadata.root_identity] Production deployment profile exports MUST include explicit schema identity, schema version, source language, and stable profile identity metadata.

#### Scenario: Metadata identifies reviewed profile export
- GIVEN a production profile exported from the reviewed Nickel contract boundary
- WHEN the exported JSON is inspected or bound into evidence
- THEN it includes metadata naming the production profile schema, schema version, source language, and profile identity

#### Scenario: Missing metadata fails validation
- GIVEN an exported profile JSON document without required schema or source-language metadata
- WHEN deployment-profile or startup validation evaluates it
- THEN validation fails before accepting the profile as production evidence

### Requirement: Profile metadata is bound into receipts
r[molten.prod_ops.profile_schema_metadata.receipt_binding] Deployment-profile and startup receipts MUST bind production profile metadata together with the profile content ref and MUST reject stale, unsupported, or tampered metadata bindings.

#### Scenario: Receipt binds matching metadata
- GIVEN a production profile export with supported metadata and a matching content ref
- WHEN deployment-profile evidence is generated
- THEN the receipt records the schema, version, source language, profile identity, and profile ref consistently

#### Scenario: Tampered metadata denies
- GIVEN a profile receipt whose schema, version, source language, profile identity, or profile ref no longer matches the exported profile under review
- WHEN validation runs
- THEN validation denies the profile evidence before startup can rely on it

### Requirement: Profile metadata is evidence-only
r[molten.prod_ops.profile_schema_metadata.evidence_only] Production profile metadata MUST NOT grant authority, source-gate acceptance, adapter readiness, provenance trust, resource sufficiency, retention clearance, or live transport correctness.

#### Scenario: Metadata does not replace subsystem gates
- GIVEN a profile export with valid metadata
- WHEN a subsystem requires authority, source-gate, adapter, resource, retention, or transport evidence
- THEN that subsystem still requires its own matching gate receipts and MUST NOT rely on metadata alone

### Requirement: State backup and restore drill evidence
r[molten.prod_ops.state_backup_restore] Molten MUST provide backup and restore drill evidence for local ledgers, Redb stores, chunk-store state, retention pins, node identity metadata, and source-gate refs, and MUST verify restored refs before normal control operations resume.

#### Scenario: Tampered backup denies restore
- GIVEN a backup bundle with a missing or tampered ledger, chunk, Redb index, retention, or source-gate member
- WHEN a restore drill verifies the bundle
- THEN Molten emits a deny receipt and MUST NOT resume normal production control operations from that restored state.

### Requirement: Production observability and SLO evidence
r[molten.prod_ops.observability_slo] Molten MUST emit structured observability evidence for node health, adapter health, queue depth, control-loop liveness, resource pressure, source-gate freshness, retention drift, receipt import/export failures, and live transport delivery health.

#### Scenario: Observability snapshot reports degraded resource pressure
- GIVEN a running production-profile node with queue or resource pressure over its configured threshold
- WHEN an observability snapshot is emitted
- THEN the snapshot records the degraded status, relevant resource refs, and operator diagnostics without treating logs as canonical pass evidence.

### Requirement: Upgrade and rollback drills
r[molten.prod_ops.upgrade_rollback_drill] Molten MUST support upgrade and rollback drills that bind migration receipts, copied-state smoke or dogfood evidence, rollback eligibility, irreversible-operation exclusions, and post-rollback verification receipts.

#### Scenario: Irreversible migration blocks rollback claim
- GIVEN an upgrade plan includes an irreversible migration or destructive retention action without explicit rollback exclusion evidence
- WHEN rollback eligibility is evaluated
- THEN the rollback drill emits a deny receipt rather than claiming safe rollback.

### Requirement: Operator runbooks are evidence-backed
r[molten.prod_ops.operator_runbooks] Molten SHOULD provide operator runbooks for init, run, status, stop, evidence export, source-gate refresh, backup, restore, upgrade, rollback, and emergency stop, and MUST distinguish canonical receipts from auxiliary logs or summaries.

#### Scenario: Runbook points to canonical artifacts
- GIVEN an operator follows a production runbook
- WHEN the runbook references a successful operation
- THEN it names the canonical receipt, evidence bundle, or verification artifact required for review instead of relying on terminal output alone.

### Requirement: Runtime-managed Iroh protocol router
r[molten.node_runtime.iroh_protocol_router] Molten MUST provide a runtime-managed Iroh protocol router boundary that installs, replaces, removes, and shuts down ALPN protocol handlers only after explicit admission by authority, policy, resource, and evidence inputs.

#### Scenario: Admitted ALPN handler is installed
- GIVEN a node-control request to install an Iroh protocol handler with valid ALPN, authority refs, policy refs, resource refs, and supporting evidence refs
- WHEN the router admission core evaluates the request
- THEN it returns a pass decision with the installed handler descriptor and generation
- AND the live router shell advertises the ALPN only after the pass receipt is recorded.

#### Scenario: Unsupported ALPN denies before delivery
- GIVEN an incoming Iroh connection for an ALPN that is not registered or no longer registered
- WHEN the router evaluates the connection
- THEN Molten emits deny evidence for unsupported ALPN
- AND no envelope frame is delivered to node-control, protocol-session, plugin, dataspace, or service state.

#### Scenario: Replacement advances generation and shuts down prior handler
- GIVEN an existing registered ALPN handler
- WHEN an admitted replacement is applied
- THEN the router records the previous handler generation, advances the replacement generation, and binds shutdown evidence for the previous handler
- AND new connections use the replacement handler while existing connections follow the configured drain policy.

### Requirement: Iroh protocol router receipts
r[molten.node_runtime.iroh_protocol_router_receipts] Molten MUST emit canonical router receipts for protocol install, replacement, removal, shutdown, unsupported-ALPN denial, and stale-generation denial.

#### Scenario: Removed handler no longer advertises ALPN
- GIVEN a registered ALPN handler with a current generation
- WHEN an admitted remove request succeeds
- THEN the router receipt records decision `pass`, operation `remove`, the removed generation, and handler shutdown evidence
- AND subsequent connection attempts for that ALPN deny before frame delivery.

#### Scenario: Stale generation cannot replace handler
- GIVEN a replacement request that references a stale prior generation
- WHEN the router admission core evaluates the request
- THEN it emits a deny receipt with stale-generation diagnostics
- AND the live advertised ALPN map remains unchanged.

### Requirement: Framed canonical envelope stream over Iroh
r[molten.node_runtime.iroh_framed_envelope_stream] Molten MUST support a bounded framed-envelope stream over Iroh bidirectional connections where each frame carries canonical Preserves envelope bytes, declared envelope refs, peer/node ids, sequence, ALPN, and limit-profile evidence.

#### Scenario: Valid frame delivers canonical envelope
- GIVEN a framed stream session for an admitted ALPN and a frame whose canonical Preserves bytes hash to the declared envelope ref
- WHEN the framed-envelope validator checks the frame against configured byte and sequence limits
- THEN it emits a pass receipt binding the frame length, actual envelope ref, declared envelope ref, ALPN, peer, node, and sequence
- AND the envelope may be handed to the normal node-control or protocol-session admission path.

#### Scenario: Oversized frame denies before parsing payload
- GIVEN a frame whose declared length exceeds the configured max frame bytes
- WHEN the framed-envelope validator receives the frame
- THEN it emits a deny receipt for oversized frame
- AND the payload is not parsed, delivered, or written into runtime state.

#### Scenario: Declared envelope ref mismatch denies
- GIVEN a frame with canonical Preserves bytes whose hash differs from the declared envelope ref
- WHEN the framed-envelope validator checks the frame
- THEN it emits a deny receipt with declared and actual refs
- AND the frame is excluded from deterministic pass evidence and live delivery.

### Requirement: Iroh service-session streaming patterns
r[molten.node_runtime.iroh_service_session_streaming] Molten SHOULD model local and remote service interactions over admitted Iroh framed streams with explicit unary request/response, server-streaming, client-streaming, and bidirectional-streaming session descriptors while preserving canonical Preserves envelope identity for every remote frame.

#### Scenario: Unary request response binds same local and remote model
- GIVEN a service method that can run locally or over an admitted Iroh framed stream
- WHEN Molten records the request and response session
- THEN both local and remote paths bind the same service id, operation id, interaction kind, capability refs, policy refs, resource refs, request ref, and response ref
- AND the remote path additionally binds ALPN, peer, node, stream, and frame receipts.

#### Scenario: Streaming session applies per-frame admission
- GIVEN a server-streaming, client-streaming, or bidirectional service session over Iroh
- WHEN a stream update frame is received
- THEN each update is validated as a bounded canonical Preserves envelope with sequence and flow-control evidence
- AND malformed, oversized, stale, or unauthorized updates deny without mutating service state.

#### Scenario: Postcard-only IRPC wire format is not canonical Molten boundary
- GIVEN an IRPC-style Rust service interaction pattern
- WHEN Molten exposes that interaction across node or process boundaries
- THEN the canonical Molten boundary remains versioned Preserves envelope frames
- AND postcard or Rust-only message serialization may only be an internal implementation detail behind explicit conversion evidence.

### Requirement: Network diagnostics reports
r[molten.node_runtime.network_diagnostics_report] Molten MUST emit canonical network diagnostics reports that bind NAT classification, UDP reachability, direct-path status, relay latency observations, port-map protocol availability, interface or route snapshot refs, diagnostics, and explicit evidence-only caveats.

#### Scenario: Local diagnostics report is evidence-only
- GIVEN a node runs a local network diagnostics report
- WHEN the report is emitted
- THEN it records pass, deny, or degraded diagnostic checks for NAT, UDP, relay, direct path, and port-map protocol observations
- AND the report states that diagnostics do not grant authority, policy admission, resource rights, provenance trust, source-gate acceptance, retention clearance, transport correctness, or deterministic replay trust.

#### Scenario: Live-only observation is marked non-replayable
- GIVEN a diagnostics report includes unrecorded live network observations
- WHEN the report is used in review evidence
- THEN the report marks those observations as non-replayable diagnostics
- AND deterministic pass evidence must come from a separately recorded replay log or gate.

### Requirement: Connectivity probe receipts
r[molten.node_runtime.connectivity_probe_receipts] Molten MUST emit canonical receipts for diagnostic accept/connect probes between nodes, including direct path, relay path, timeout, denial, and degraded outcomes.

#### Scenario: Relay-only path reports degraded or scoped pass
- GIVEN two nodes can connect through relay but not through a direct path
- WHEN the connectivity probe completes
- THEN the receipt records the relay path, direct-path failure diagnostics, and a degraded or scoped pass decision
- AND it does not claim broad direct-connectivity support.

#### Scenario: Failed probe denies without state mutation
- GIVEN a diagnostic peer cannot authenticate, connect, or satisfy the expected endpoint identity
- WHEN the connectivity probe evaluates the attempt
- THEN it emits deny evidence
- AND node-control, protocol-session, dataspace, and service state remain unchanged.

### Requirement: Latest-state network watcher snapshots
r[molten.node_runtime.network_watcher_snapshot] Molten SHOULD maintain bounded latest-state snapshots for network interface, address, default-route, relay, endpoint-online, and transport health changes without requiring unbounded event queues.

#### Scenario: Watcher snapshot records latest route state
- GIVEN route or interface state changes several times before an observer reads it
- WHEN Molten emits a watcher snapshot
- THEN the snapshot records the latest observed state and bounded diagnostics
- AND it does not claim to preserve every intermediate route-change event.

### Requirement: Deny-by-default port mapping policy
r[molten.node_runtime.port_mapping_policy] Molten MUST treat UPnP, PCP, NAT-PMP, or equivalent port mapping attempts as network mutations that deny by default unless explicit requester, node identity, authority refs, policy refs, resource refs, port/protocol scope, duration bounds, and operator evidence are supplied.

#### Scenario: Port map attempt without authority denies
- GIVEN a node requests a port mapping without required authority, policy, resource, or operator evidence
- WHEN Molten evaluates the port-mapping decision
- THEN it emits a deny receipt before attempting the mapping
- AND no router or gateway state is mutated by Molten.

#### Scenario: Probe-only port-map report does not mutate network state
- GIVEN an operator asks whether port mapping protocols appear available
- WHEN Molten runs a probe-only diagnostics check
- THEN it emits availability diagnostics without creating, refreshing, or deleting a mapping
- AND the receipt distinguishes probe evidence from mutation evidence.

### Requirement: Metrics snapshots and OpenMetrics export
r[molten.node_runtime.metrics_snapshot] Molten SHOULD emit bounded metrics snapshot receipts and MAY expose an OpenMetrics-compatible read-only endpoint for operational counters, gauges, and histograms covering node-control, live transport, queue depth, delivery idempotency, chunk/artifact sync, and resource pressure.

#### Scenario: Metrics labels are bounded and redacted
- GIVEN a metrics snapshot includes peer, topic, route, ticket, path, or ref-like dimensions
- WHEN Molten validates the snapshot
- THEN labels are bounded and redacted according to policy
- AND raw secrets, tickets, full paths, high-cardinality user inputs, and hidden refs are not exposed.

#### Scenario: Metrics support observability but not admission
- GIVEN a passing metrics snapshot receipt
- WHEN a downstream operation attempts to use it as authority, policy, provenance, source-gate, retention, or execution evidence
- THEN the downstream gate denies unless the normal evidence for that operation is supplied independently.

### Requirement: Optional external diagnostics bridge
r[molten.node_runtime.external_diagnostics_bridge] Molten MAY support an explicit iroh-services-style external diagnostics bridge for pushing metrics or allowing remote diagnostic requests, but it MUST require operator configuration, redacted API-secret provenance, allowed capability scope, target service refs, and policy evidence.

#### Scenario: External bridge is disabled by default
- GIVEN no operator-approved external diagnostics profile is configured
- WHEN Molten starts a node
- THEN it does not push metrics to an external service and does not grant remote diagnostics capability.

#### Scenario: Remote diagnostics capability is scoped
- GIVEN an operator enables an external diagnostics bridge
- WHEN Molten grants remote diagnostic capability
- THEN the bridge receipt binds the target service identity, capability scope, redaction policy, upload or request mode, and expiry or revocation evidence
- AND inbound remote diagnostics requests still pass through normal protocol/router admission before any report is served.

### Requirement: Node live workflow lifecycle is ordered
r[molten.node_live_workflow_state_proof.ordered_lifecycle] Molten MUST prove that node live workflow bundle evidence advances only in the order bundle export, verify or gate, apply, optional send, receiver ingress or queue evidence, reconcile, ack, and import or protocol gate.

#### Scenario: Out-of-order apply denies
- GIVEN a live workflow bundle apply receipt without a matching passing bundle gate receipt
- WHEN Molten evaluates the workflow as enqueue or dispatch evidence
- THEN the workflow decision is `deny`
- AND no ingress, queue, dispatch, or import side effect is admitted from that apply receipt.

### Requirement: Node live workflow evidence binds operation identity
r[molten.node_live_workflow_state_proof.operation_binding] Molten MUST prove that live workflow reconcile, ack, import, and protocol-gate evidence bind the same bundle ref, request ref, operation ref, envelope ref, and expected receiver evidence before accepting a completed workflow.

#### Scenario: Ack for wrong operation denies
- GIVEN a passing reconcile receipt for one operation ref
- WHEN an ack bundle carries a different operation ref or request ref
- THEN the protocol gate or import receipt decision is `deny`
- AND diagnostics identify the mismatched workflow binding.

### Requirement: Live transport remains non-authorizing
r[molten.node_live_workflow_state_proof.transport_evidence_only] Molten MUST prove that live transport, neighbor, listener, send, and receive receipts do not replace peer admission, authority grant, provenance, policy, resource, source-gate, or operation evidence.

#### Scenario: Transport-only evidence cannot enqueue
- GIVEN a live send receipt and no imported peer admission or authority grant evidence
- WHEN node control evaluates ingress admission
- THEN the request is denied before enqueue
- AND diagnostics state which non-transport evidence is missing.

### Requirement: Node state stores peer session read model
r[molten.peer_session.node_state_table] Molten MUST store a bounded node-local peer read model that indexes peer sessions by peer id, node id, profile ref, ticket ref, admission ref, and admitted scope while preserving canonical receipts as the authority source.

#### Scenario: Status reads peer table without granting trust
- GIVEN a node state root contains a peer session read-model entry
- WHEN an operator runs peer status
- THEN the status output reports lifecycle state, refs, scopes, freshness, and diagnostics
- AND the read-model entry alone cannot satisfy authority, policy, provenance, source-gate, resource, retention, or execution gates.

### Requirement: Static peer config is contract-bound
r[molten.peer_session.nickel_config] Molten MUST validate static peer profile configuration through typed Nickel contracts before exporting runtime-consumed peer config, and runtime node operations MUST consume checked exports rather than evaluating Nickel live.

#### Scenario: Invalid peer config fails before runtime
- GIVEN a static peer profile uses an unsupported transport, malformed evidence ref, unsafe endpoint pattern, or contradictory resource bound
- WHEN the profile is exported through Nickel
- THEN export fails before node startup or peer connection can rely on that profile.

### Requirement: Live tickets bind into peer sessions
r[molten.peer_session.live_ticket_session_binding] Molten MUST bind existing live tickets, peer admissions, and imported authority grants into peer session records without changing their canonical receipt semantics or making imports authoritative by themselves.

#### Scenario: Ticket import updates session readback only
- GIVEN a sender imports a receiver live ticket and matching peer admission receipt
- WHEN the peer session read model updates
- THEN the session records the ticket and admission refs as bootstrap evidence
- AND operation authority remains absent until a matching authority grant is imported.

### Requirement: Peer lifecycle CLI wraps existing gates
r[molten.peer_session.peer_cli] Molten SHOULD expose peer invite, connect, status, revoke, and diagnose commands as thin shells over canonical peer-session, ticket, admission, authority, policy, resource, and replay evidence.

#### Scenario: Diagnose reports next missing live-send step
- GIVEN a sender has a receiver ticket but no matching peer admission in its state root
- WHEN `molten peer diagnose` runs for that peer and scope
- THEN it reports the missing peer admission import
- AND it does not attempt a live send or mutate authority state.

### Requirement: Peer lifecycle validation is reproducible
r[molten.peer_session.validation] Molten SHOULD validate peer-session lifecycle work with focused positive and negative tests, Nickel peer config fixtures, formatting, peer-related cargo tests, and Cairn validation before the change is archived.

#### Scenario: Validation catches stale ticket regression
- GIVEN a regression accepts an expired or wrong-topic peer ticket as an admitted session
- WHEN focused peer-session validation runs
- THEN the negative fixture fails
- AND the change cannot be marked complete until the denial is restored.

### Requirement: Node-control supports generic peer handoff bundles
r[molten.peer_handoff.node_control_compat] Molten MUST preserve existing node-control live workflow receipt semantics while allowing node-control handoff export, verify, gate, import, and apply flows to use the generic peer handoff bundle model.

#### Scenario: Existing node-control bundle remains readable
- GIVEN a node-control live workflow bundle produced before the generic handoff model
- WHEN the compatibility parser reads the bundle
- THEN it can summarize the existing ticket, peer admission, authority grant, and receipt refs
- AND it does not reinterpret the bundle as authority beyond the embedded grant artifacts.

### Requirement: Handoff validation covers subsystem consumers
r[molten.peer_handoff.consumer_scope_binding] Molten MUST require node-control, remote dataspace, job worker, retention clearance, and remote artifact sync consumers to check the handoff scope before using imported peer evidence.

#### Scenario: Job handoff cannot satisfy node-control scope
- GIVEN a peer handoff bundle is scoped to a job worker pool
- WHEN a node-control live send tries to use that handoff as peer bootstrap evidence
- THEN node-control preflight denies the scope mismatch
- AND diagnostics name the expected node-control topic or operation scope.

### Requirement: Peer handoff validation is reproducible
r[molten.peer_handoff.validation] Molten SHOULD validate generic handoff work with focused handoff tests, node-control bundle compatibility tests, remote dataspace/job/retention/sync consumer tests, formatting, and Cairn validation before the change is archived.

#### Scenario: Consumer regression is caught
- GIVEN a subsystem consumer accepts a handoff bundle whose declared scope does not match the operation
- WHEN focused peer handoff validation runs
- THEN the negative consumer fixture fails
- AND the change cannot complete until the scope denial is restored.

### Requirement: Node runtime applies promotions only after gates pass
r[molten.peer_promotion.node_apply_boundary] Molten MUST update node-local peer session read models for promoted or demoted capabilities only after promotion apply or demotion receipts pass all authority, policy, resource, expiry, revocation, and approval gates.

#### Scenario: Failed promotion leaves read model unchanged
- GIVEN a peer promotion apply operation fails because the issuer is revoked
- WHEN the node runtime updates peer-session state
- THEN the prior session capabilities remain unchanged
- AND the failed promotion receipt is stored only as denial evidence.

### Requirement: Promotion apply does not perform subsystem side effects
r[molten.peer_promotion.apply_no_subsystem_side_effects] Molten SHOULD limit promotion apply to capability/session state changes and MUST NOT automatically execute node-control operations, job work, retention actions, sync imports, relay publication, or Raft membership changes.

#### Scenario: Publisher promotion does not publish
- GIVEN a peer is promoted from subscriber to scoped publisher
- WHEN promotion apply passes
- THEN the session records the new publish capability
- AND no message is published until a separate publish operation passes its own gates.

### Requirement: Node daemon responsibilities are semantically separated
r[molten.node_runtime.modularity.daemon_modules] Node daemon implementation SHOULD be organized into semantic ownership boundaries for config, identity, locks, inbox, ingress, dispatch, supervision, live workflow, receipts, and shell orchestration.

#### Scenario: Node module name reveals responsibility
- GIVEN a node daemon behavior is moved during modularity cleanup
- WHEN reviewers inspect the new file or module name
- THEN the name identifies the daemon responsibility rather than an ordinal shard sequence

#### Scenario: Existing node API remains stable
- GIVEN a documented `molten node` command or compatibility module path
- WHEN daemon internals are reorganized
- THEN the command or path remains available unless a separate compatibility change owns the break

### Requirement: Node daemon decisions have pure cores
r[molten.node_runtime.modularity.pure_daemon_core] Node daemon decisions for locks, duplicate requests, ingress admission, dispatch routing, supervisor policy, and workflow gating SHOULD be expressed as pure functions over typed inputs.

#### Scenario: Duplicate enqueue decision is pure
- GIVEN an existing request ref and a new request input represented in memory
- WHEN the duplicate decision core evaluates the input
- THEN it returns enqueue, replay-prior, deny, or diagnostic output without reading the state root or writing queue files

#### Scenario: Supervisor denial is pure
- GIVEN restart history and supervisor policy represented in memory
- WHEN the supervisor decision core evaluates a failed service
- THEN it returns restart or deny output without reading clocks, sockets, files, or live transport state

### Requirement: Node shell owns IO and transport
r[molten.node_runtime.modularity.shell_boundary] Node daemon shells MUST own state-root filesystem IO, service locks, control sockets, live Iroh sessions, process lifecycle, and receipt file writes.

#### Scenario: Shell executes admitted node plan
- GIVEN a pure node decision returns an admitted plan
- WHEN the node shell executes it
- THEN filesystem, lock, or transport effects occur through the shell and canonical node evidence is recorded

#### Scenario: Denied node plan does not perform IO
- GIVEN a pure node decision returns deny
- WHEN the node shell receives the decision
- THEN no queue write, lock mutation, live send, or operation side effect is performed

### Requirement: Node daemon extraction has positive and negative tests
r[molten.node_runtime.modularity.tests] Node daemon boundary refactors SHOULD include positive and negative tests for the extracted decision or shell boundary.

#### Scenario: Node boundary tests cover pass and deny
- GIVEN a node daemon decision boundary is extracted
- WHEN reviewers inspect the tests
- THEN at least one admitted path and one denied or malformed path are covered

### Requirement: Iroh ALPN registry entries are canonical
r[molten.node_runtime.iroh_alpn_registry_model] Molten MUST define canonical registry entries for Molten-owned Iroh ALPN protocols, binding symbolic name, ALPN bytes or deterministic string encoding, owner namespace, handler profile, supported schema/profile versions, lifecycle state, limit profile refs, required admission evidence, and receipt schema refs.

#### Scenario: Registry entry binds handler ownership
- GIVEN a Molten-owned Iroh protocol handler is proposed for installation
- WHEN the router admission core evaluates it
- THEN the handler descriptor references a canonical registry entry with matching symbolic name, ALPN, owner namespace, and handler profile.

#### Scenario: Deprecated entry is explicit
- GIVEN an ALPN exists only for migration or diagnostic compatibility
- WHEN it appears in the registry
- THEN the registry marks its lifecycle state explicitly and prevents it from becoming a production default without a reviewed registry update.

### Requirement: ALPN registry validation fails closed
r[molten.node_runtime.iroh_alpn_registry_validation] Molten MUST validate ALPN registry entries for deterministic encoding, non-empty owner namespace, unique ALPN bytes within the active registry, supported lifecycle state, and compatible limit/profile refs before live router mutation.

#### Scenario: Duplicate ALPN denies registry admission
- GIVEN two active registry entries declare the same ALPN bytes
- WHEN registry validation runs
- THEN validation denies the registry and no live handler map is updated from it.

#### Scenario: Malformed ALPN denies before advertising
- GIVEN a proposed handler names an empty, malformed, or unsupported ALPN encoding
- WHEN router admission evaluates the handler
- THEN the admission denies before the endpoint advertises the ALPN.

### Requirement: Router handler ownership is enforced
r[molten.node_runtime.iroh_alpn_handler_ownership] Runtime router install, replacement, removal, and shutdown operations MUST check registry ownership, current generation, handler profile compatibility, and lifecycle state before mutating the live advertised ALPN map.

#### Scenario: Wrong owner cannot replace handler
- GIVEN an active handler owned by one protocol namespace
- WHEN a replacement request from a different owner namespace targets the same ALPN
- THEN router admission denies with an owner-mismatch diagnostic and the existing generation remains active.

#### Scenario: Replacement records registry generation
- GIVEN a valid replacement for an active handler
- WHEN router admission passes
- THEN the router receipt binds the registry entry ref, prior generation, new generation, handler profile, and prior-handler shutdown evidence.

### Requirement: ALPN routing evidence is not operation authority
r[molten.node_runtime.iroh_alpn_non_authority] Molten MUST NOT treat ALPN negotiation, endpoint identity, router registry entries, router receipts, stream sessions, or framed-envelope receipts as authority for node-control, protocol-session, artifact import, retention, execution, provenance, resource, policy, or source-gate side effects.

#### Scenario: Valid ALPN without authority denies operation
- GIVEN a peer opens a connection using a registered ALPN and sends a well-formed frame
- WHEN the downstream operation lacks matching authority, policy, resource, or subsystem evidence
- THEN operation admission denies before side effects and diagnostics state that ALPN routing is not authority.

#### Scenario: Unsupported ALPN denies before frame delivery
- GIVEN an incoming connection offers an ALPN that is absent, removed, or unsupported by the current registry generation
- WHEN the router evaluates the connection
- THEN the router emits deny evidence before delivering any frame to node-control, protocol-session, plugin, dataspace, or service state.

### Requirement: Deployment profiles declare review tier

r[molten.prod_ops.release_profile.tiers] Molten SHOULD distinguish development, pilot, and release deployment profile tiers so fixture evidence, pilot evidence, and release-candidate evidence carry different validation expectations.

#### Scenario: Pilot profile remains pilot scoped

- GIVEN a deployment profile intended for local or pilot review
- WHEN the profile is exported or bound into production-readiness receipts
- THEN the profile tier records that it is development or pilot scoped
- AND the profile cannot be presented as release-tier evidence without passing release-tier validation.

#### Scenario: Release profile requires release validation

- GIVEN an operator prepares a release-candidate deployment profile
- WHEN the profile is exported for release review
- THEN release-tier validation requires the stricter evidence fields and placeholder-ref denial rules.

### Requirement: Release profiles reject placeholder refs

r[molten.prod_ops.release_profile.no_placeholder_refs] Release-tier deployment profiles MUST reject all-zero BLAKE3 refs, repeated-character dummy refs, declared fixture placeholders, and other configured placeholder evidence refs before they can be bound into release-readiness receipts.

#### Scenario: Non-placeholder release refs pass

- GIVEN a release-tier profile whose source-gate, policy, Octet, Cairn, stack-provenance, and production-profile refs are reviewed non-placeholder BLAKE3 refs
- WHEN release profile validation runs
- THEN validation passes and records the accepted refs as release-review inputs.

#### Scenario: Zero source-gate ref denies release profile

- GIVEN a release-tier profile whose source-gate input is `blake3:0000000000000000000000000000000000000000000000000000000000000000`
- WHEN release profile validation runs
- THEN validation denies the profile before release-readiness evidence can treat it as current.

#### Scenario: Dummy repeated ref denies release profile

- GIVEN a release-tier profile whose evidence input uses an obvious repeated-character fixture ref
- WHEN release profile validation runs
- THEN validation denies with a placeholder-ref diagnostic naming the affected field.

### Requirement: Release profiles bind freshness evidence

r[molten.prod_ops.release_profile.freshness] Release-tier deployment profile validation MUST bind current source-gate, policy, Octet, Cairn, generated-export, and profile content refs and MUST deny stale or missing refs before promotion evidence treats the profile as release-ready.

#### Scenario: Fresh release profile validates

- GIVEN a release-tier profile whose generated export, source-gate evidence, Octet evidence, Cairn validation evidence, and policy refs match the source candidate under review
- WHEN release profile freshness validation runs
- THEN validation passes and records the matched refs.

#### Scenario: Stale generated profile denies

- GIVEN a release-tier profile export whose generated JSON ref no longer matches the reviewed Nickel source
- WHEN release profile freshness validation runs
- THEN validation denies with expected and actual profile refs.

### Requirement: Release profile behavior has fixtures

r[molten.prod_ops.release_profile.fixtures] Release profile hardening SHOULD include positive fixtures for development, pilot, and release tiers plus negative fixtures for zero refs, dummy refs, stale refs, missing required evidence, optional stack provenance in release mode, and unsupported tier values.

#### Scenario: Negative fixture denies placeholder release evidence

- GIVEN a negative release profile fixture containing placeholder source-gate or policy refs
- WHEN fixture validation runs
- THEN the fixture fails before generated release evidence can be refreshed.

#### Scenario: Positive pilot fixture remains diagnostic scoped

- GIVEN a pilot profile fixture with local or synthetic evidence refs
- WHEN fixture validation runs
- THEN it may pass as pilot evidence
- AND it is not counted as release-tier evidence.

### Requirement: Node lifecycle accepts profile-backed configuration
r[molten.node_runtime.profile_backed_config] Molten MUST allow node lifecycle commands to construct durable `node-config-v1` from a checked exported node profile or profile evidence ref. Runtime startup MUST consume checked profile artifacts and MUST NOT evaluate Nickel during node init, run, serve, or startup receipt generation.

#### Scenario: Profile-backed node config is written
- GIVEN a checked exported node profile with supported metadata, state layout, required adapter profiles, source-gate refs, policy refs, capability refs, resource refs, and effect-profile refs
- WHEN `molten node init` is run with that profile
- THEN the durable node config records the profile-selected values
- AND the config ref is derived from canonical Preserves bytes.

#### Scenario: Runtime Nickel evaluation is denied
- GIVEN a node startup command receives a Nickel source file instead of a checked exported profile artifact or profile ref
- WHEN startup validation runs
- THEN startup denies before side effects that depend on the profile
- AND diagnostics state that runtime startup consumes checked exports rather than evaluating Nickel.

### Requirement: Startup receipts bind effective profile evidence
r[molten.node_runtime.profile_startup_receipt_binding] Node startup receipts MUST bind the effective profile ref, profile schema metadata, selected adapter profile refs, state-layout ref, source-gate refs, policy refs, capability refs, resource refs, effect-profile refs, and profile-resolution diagnostics.

#### Scenario: Startup binds matching profile metadata
- GIVEN a node starts from a checked exported profile whose content ref matches the supplied profile ref
- WHEN startup emits a receipt
- THEN the receipt records the matching profile ref, schema id, schema version, source language, profile identity, selected adapters, and evidence refs
- AND downstream review can distinguish profile evidence from authority, source-gate, adapter, and transport receipts.

#### Scenario: Tampered profile ref denies startup
- GIVEN a supplied profile ref does not match the checked profile artifact bytes
- WHEN node startup validates the profile evidence
- THEN startup denies before adapter start receipts are accepted
- AND diagnostics name the profile-ref mismatch.

### Requirement: Profile and CLI overrides are explicit
r[molten.node_runtime.profile_override_policy] Molten MUST apply profile-to-CLI override rules through a deterministic core that records every accepted override and denies overrides that weaken required profile invariants, omit required evidence, or change a release-tier profile into a local fixture configuration.

#### Scenario: Allowed local override is recorded
- GIVEN a development profile marks a non-security path field as overrideable
- WHEN an operator supplies the corresponding CLI override
- THEN profile resolution records the override source and effective value in diagnostics or receipts
- AND the canonical node config uses the effective value.

#### Scenario: Production invariant override denies
- GIVEN a production or release-tier profile requires a source-gate ref, required adapter, or resource-limit invariant
- WHEN an operator supplies a CLI override that removes or weakens that invariant
- THEN profile resolution denies before writing durable node config
- AND diagnostics identify the denied override and profile rule.

### Requirement: Local default node config is fixture-scoped
r[molten.node_runtime.local_default_config_caveat] Molten MAY retain current no-profile local node defaults for development fixtures, but startup receipts emitted from those defaults MUST carry a local-fixture caveat and MUST NOT satisfy production or release profile evidence requirements.

#### Scenario: No-profile init remains usable for fixtures
- GIVEN an operator runs `molten node init` without a profile in a local test state root
- WHEN durable config and startup receipts are emitted
- THEN the command preserves the local development behavior
- AND the receipts record that the config came from local fixture defaults.

#### Scenario: Fixture config cannot pass release profile gate
- GIVEN a release gate requires profile-backed configuration evidence
- WHEN the gate receives only a startup receipt produced from local defaults
- THEN the gate denies or records the config as insufficient for release evidence.

### Requirement: Node-control service lifecycle is explicit
r[molten.node_runtime.service_fsm_model] Molten MUST model the node-control service lifecycle as a reviewed finite state machine over service state, event, startup evidence, service-lock evidence, supervisor-policy facts, heartbeat/tick facts, shutdown facts, and explicit shell intents.

#### Scenario: Service reaches serving through reviewed transitions
- GIVEN node initialization and startup evidence have passed and no active service lock exists
- WHEN the service acquires a lock and evaluates the serve event
- THEN Molten emits passing service lifecycle evidence
- AND the next state is serving with startup and service-lock refs bound.

#### Scenario: Serve cannot start from missing startup evidence
- GIVEN a state root has no current startup receipt
- WHEN the service serve event is evaluated
- THEN the transition decision is deny
- AND no service lock, live listener, run-loop, or shutdown side effect is authorized.

### Requirement: Node-control service receipts bind lifecycle state
r[molten.node_runtime.service_fsm_receipts] Node-control service-lock, heartbeat, supervisor, service-run, live-listener, run-loop, health, and shutdown receipts MUST bind the relevant service FSM prior state, event, next state or preserved state, startup ref, service-lock ref when present, supervisor policy ref when present, decision, diagnostics, and evidence-only caveats.

#### Scenario: Denied duplicate runner preserves service state
- GIVEN a service lock is already active for a startup receipt
- WHEN a second runner attempts to acquire service ownership
- THEN Molten emits a deny receipt bound to the preserved service state
- AND the existing service lock remains authoritative only as lifecycle evidence, not operation authority.

### Requirement: Stale lock recovery and restart bounds are transitions
r[molten.node_runtime.service_fsm_lock_recovery] Molten MUST model stale-lock recovery, duplicate-runner denial, heartbeat timeout, restart admission, restart denial, shutdown requested, shutdown drain, and drain completion as explicit node-control service FSM transitions that fail closed when policy or evidence is missing.

#### Scenario: Stale lock without recovery policy denies
- GIVEN a stale service lock is observed and no current supervisor policy permits stale-lock recovery
- WHEN recovery is evaluated
- THEN the transition decision is deny
- AND no lock replacement or service restart side effect occurs.

#### Scenario: Shutdown drain completes before stop
- GIVEN a running node-control service receives a shutdown request and pending inbox work is within the reviewed drain bound
- WHEN drain completion is evaluated
- THEN Molten emits passing service lifecycle evidence
- AND the next state permits stop and lock release.

### Requirement: Node-control service FSM tests cover positive and negative paths
r[molten.node_runtime.service_fsm_tests] Molten SHOULD test the node-control service FSM with positive startup, serve, heartbeat, drain, shutdown, and stop traces, and negative traces for missing startup evidence, duplicate runner, stale lock without recovery, stale startup binding, heartbeat timeout, restart bound exhaustion, and shutdown drain over limit.

#### Scenario: Generated service trace rejects illegal restart
- GIVEN a generated node-control service trace exceeds the configured restart bound
- WHEN the supervisor restart event is evaluated
- THEN the transition decision is deny
- AND the state remains unchanged until a reviewed recovery path is supplied.

### Requirement: HTTP3-over-Iroh readback adapter is optional and non-authority
r[molten.node_runtime.http3_iroh_readback_adapter] Molten MAY provide an optional HTTP3-over-Iroh adapter for operator readback, but the adapter MUST translate requests into canonical Molten gateway read, range, or index requests and MUST treat the gateway receipt as the normative evidence.

#### Scenario: HTTP readback delegates to canonical gateway request
- GIVEN an admitted HTTP3-over-Iroh session asks to read a visible artifact range
- WHEN the adapter handles the request
- THEN it builds the same canonical operator gateway range request used by non-HTTP paths
- AND the response is emitted only after the gateway range receipt passes.

#### Scenario: HTTP session does not grant authority
- GIVEN a remote client has an HTTP3-over-Iroh connection, route, header, or endpoint identity
- WHEN the client requests protected, hidden, destructive, or authority-scoped content
- THEN the adapter requires the normal capability, policy, resource, retention, redaction, and gateway visibility evidence
- AND the HTTP session evidence alone is insufficient.

#### Scenario: HTTP adapter cannot bypass Preserves identity
- GIVEN an HTTP route maps to a Molten artifact or chunk manifest
- WHEN Molten evaluates readback
- THEN canonical Preserves or chunk manifest refs remain the identity boundary
- AND HTTP paths, status codes, headers, and rendered MIME metadata are non-normative views.

### Requirement: HTTP3-over-Iroh adapter tests cover pass and denial
r[molten.node_runtime.http3_iroh_readback_tests] Molten SHOULD cover the optional HTTP3-over-Iroh adapter with positive tests for admitted read-only gateway requests and negative tests for unauthorized routes, hidden refs, unsupported methods, oversized requests, malformed ranges, and attempts to use HTTP transport as authority.

#### Scenario: Unauthorized HTTP route denies before read
- GIVEN an HTTP3-over-Iroh request targets a protected artifact without reveal or visibility evidence
- WHEN the adapter translates the request
- THEN the canonical gateway gate denies
- AND the adapter returns only diagnostic readback without exposing protected bytes.

#### Scenario: Unsupported method cannot mutate state
- GIVEN an HTTP3-over-Iroh request uses a method intended to pin, delete, install, execute, or mutate policy
- WHEN the optional readback adapter validates the request
- THEN it denies before invoking any destructive or privileged subsystem
- AND emits diagnostics that the adapter is read-only.

### Requirement: Node init rejects existing lifecycle state

r[molten.node_runtime.init_lifecycle_collision_guard] Molten MUST deny node initialization when the target explicit state root already contains initialized, running, stopped, or inconsistent node lifecycle evidence, unless a separate explicit reset has removed that state first.

#### Scenario: Empty root can initialize

- GIVEN an explicit node state root with no config, identity receipt, startup receipt, shutdown receipt, or active node lock
- WHEN node initialization runs
- THEN initialization writes fresh config and identity evidence.

#### Scenario: Existing lifecycle state denies reinitialization

- GIVEN an explicit node state root already contains initialized, running, stopped, or inconsistent lifecycle evidence
- WHEN node initialization runs again
- THEN initialization denies before writing replacement lifecycle artifacts.

### Requirement: Cluster init reset is explicit and scoped

r[molten.node_runtime.cluster_init_reset_guard] Molten MUST deny non-force cluster initialization when a cluster manifest already exists or any planned node root already contains node lifecycle evidence, and MUST require explicit force/reset intent before replacing planned node roots.

#### Scenario: Existing cluster manifest denies non-force init

- GIVEN a cluster state root already contains the cluster manifest
- WHEN cluster initialization runs without force
- THEN initialization denies before writing node lifecycle artifacts or replacing the manifest.

#### Scenario: Force resets only planned node roots

- GIVEN a cluster init command names planned nodes and force reset is enabled
- WHEN cluster initialization runs
- THEN only the planned node root directories are removed before fresh node initialization and manifest writing.

### Requirement: Cluster state roots reject ambient path syntax

r[molten.node_runtime.cluster_state_root_guard] Molten MUST reject cluster state roots that are empty, current-directory, or parent-directory syntax before planning node paths or mutating filesystem state.

#### Scenario: Ambient current directory is denied

- GIVEN an operator supplies `.` as the cluster state root
- WHEN cluster planning runs
- THEN planning denies before any node path is derived.

#### Scenario: Parent directory is denied

- GIVEN an operator supplies `..` as the cluster state root
- WHEN cluster planning runs
- THEN planning denies before any node path is derived.

### Requirement: Node state is rooted in one explicit capability
r[molten.node.cap_std_state_root] Molten MUST open or create an operator-selected node state root at the outer CLI or daemon shell and MUST represent descendant node-state filesystem authority with a typed capability root. Long-lived node operations MUST consume that authority rather than reopening the ambient state-root path.

#### Scenario: Node lifecycle reuses one root authority
- GIVEN an operator starts a node with an explicit state root
- WHEN initialization, startup, control, status, service, and shutdown operations access node state
- THEN those operations MUST use the bootstrapped node-state capability or a derived namespace view
- AND MUST NOT reacquire ambient authority for descendants.

#### Scenario: Replaced pathname does not redirect an open node root
- GIVEN the host pathname used to bootstrap a running node is renamed or replaced
- WHEN the node performs a later descendant operation
- THEN the operation MUST remain bound to its opened node-state authority or fail safely
- AND MUST NOT silently follow the replacement ambient path.

### Requirement: Node-state namespaces are capability-derived
r[molten.node.cap_std_namespaces] Molten MUST derive identity, secret, ledger, control inbox, control outbox, ingress, service, receipt, and nested-store authority from the node-state capability using fixed or validated relative locators. Peer ids, content refs, operation refs, ticket fields, and receipt fields MUST NOT become ambient paths.

#### Scenario: Valid namespace operation stays in its view
- GIVEN a validated control request ref and a node inbox namespace view
- WHEN the request is persisted
- THEN the leaf MUST be derived as a bounded relative locator and written through the inbox capability.

#### Scenario: Peer-derived locator is rejected
- GIVEN a peer-controlled identifier contains parent traversal, an absolute path, a platform prefix, separators outside its canonical encoding, or a remote locator
- WHEN node-state locator derivation runs
- THEN derivation MUST deny before filesystem access
- AND no other node namespace MUST be opened from that value.

### Requirement: Persisted endpoint secrets use capability-relative secure file operations
r[molten.node.cap_std_identity_secret] Molten MUST create, load, inspect, and rotate the fixed persisted endpoint-secret leaf through the node identity capability. On platforms with enforceable owner-only modes, creation MUST request the reviewed restricted mode and load MUST deny symlinks, non-regular files, or unsafe permission state before secret bytes are accepted.

#### Scenario: Restricted persisted secret is reused
- GIVEN a regular in-root secret file has the reviewed restricted permission state
- WHEN node identity resolution selects persisted-file loading
- THEN Molten MUST read it through the identity capability and bind only redacted source metadata into receipts.

#### Scenario: Secret substitution denies before load
- GIVEN the secret leaf or an intermediate component is a symlink, non-regular object, out-of-root target, or has unsafe permissions
- WHEN identity resolution attempts to load or rotate it
- THEN the operation MUST deny before accepting the secret bytes or replacing the file.

### Requirement: Control request lifecycle uses relative entry identity
r[molten.node.cap_std_request_lifecycle] Molten MUST represent pending control requests with bounded relative entry identities obtained from the inbox capability. Dispatch, archival, and removal MUST reopen the selected entry through that capability and MUST NOT authorize deletion with lexical host-path prefix checks.

#### Scenario: Pending request archives and removes safely
- GIVEN an inbox capability enumerates a valid pending request entry
- WHEN dispatch succeeds and the request is archived
- THEN Molten MUST write the archive through the outbox capability and remove the original through the inbox capability.

#### Scenario: Substituted request entry cannot delete an arbitrary file
- GIVEN a pending entry is replaced, renamed, symlinked, or presented from another root between discovery and mutation
- WHEN archival attempts cleanup
- THEN cleanup MUST fail safely or affect only the capability-relative inbox entry
- AND MUST NOT delete a host path selected by the substituted value.

### Requirement: Async node work carries authority objects
r[molten.node.cap_std_async_authority] Molten MUST pass node-state capability objects or narrow derived ports into live ingress, sender, listener, supervisor, and control-loop tasks. Ambient display paths MAY be retained only in the imperative shell and MUST NOT determine canonical receipt identity or descendant access.

#### Scenario: Live listener writes through supplied authority
- GIVEN a live listener receives a valid ingress envelope
- WHEN it persists envelope and transport evidence
- THEN it MUST use its supplied ingress and receipt authority views
- AND transport identifiers MUST NOT grant filesystem authority.

#### Scenario: Missing task authority fails closed
- GIVEN an async node task has identifiers but no matching node-state capability
- WHEN it needs descendant filesystem access
- THEN the task MUST fail before persistence rather than opening an ambient root from those identifiers.

### Requirement: Node-state adapters have a scoped ambient-filesystem regression gate
r[molten.node.cap_std_regression_gate] Molten MUST maintain a syntax-aware blocking gate for converted node-state modules that rejects direct ambient descendant filesystem calls and ambient root reacquisition. The gate MUST distinguish reviewed node-root bootstrap and separate explicit CLI input reads from node-state adapter effects.

#### Scenario: Ambient node-state mutation fails validation
- GIVEN a converted node module adds direct ambient read, write, list, metadata, or removal of a state-root descendant
- WHEN the node authority gate runs
- THEN the gate MUST fail with a scoped node-state diagnostic.

#### Scenario: Explicit external input remains a shell effect
- GIVEN a node CLI command reads a separately supplied request or policy artifact before passing parsed data inward
- WHEN the gate runs
- THEN the reviewed shell fixture MUST pass without permitting ambient access in reusable node-state logic.

### Requirement: Node-state capability conversion has positive and negative evidence
r[molten.node.cap_std_validation] Molten MUST verify node initialization, lifecycle, queue, lock, ledger, nested-store, endpoint identity, and live-ingress capability behavior with positive tests and negative tests for traversal, symlinks, non-regular files, unsafe permissions, root replacement, wrong-root handles, stale entries, and replacement races.

#### Scenario: Node capability suite passes
- GIVEN node-state APIs use capability-derived authority throughout the lifecycle
- WHEN focused positive and negative tests run
- THEN valid in-root workflows MUST pass and every declared escape or substitution class MUST deny before unauthorized access or mutation.

#### Scenario: Secret or destructive negative coverage is absent
- GIVEN ordinary node lifecycle tests pass but secret substitution or request-deletion negative coverage is missing
- WHEN the change is evaluated for archive
- THEN closeout MUST remain blocked and identify the uncovered authority class.

### Requirement: Capability-rooted node host has a crate boundary

r[molten.node_host.crate_boundary] Molten MUST define `molten-node-host` as the internal owner of the shared error type, capability-rooted node-state authority, and local-store authority. The crate MUST depend on `molten-core` and MUST NOT depend on the root `molten` package, Clap, operator presentation, test harnesses, NixOS validation, or release-policy code.

#### Scenario: Node host opens admitted local authority
- GIVEN an explicit operator-selected state root and valid relative state paths
- WHEN node state or a typed local store opens through `molten-node-host`
- THEN the operation uses capability-rooted filesystem authority and returns the existing public types.

#### Scenario: Forbidden host dependency enters the crate
- GIVEN a `molten-node-host` manifest that adds CLI, presentation, harness, NixOS, release-policy, or root-package dependencies
- WHEN the crate boundary gate runs
- THEN validation MUST deny before the dependency is accepted.

### Requirement: Root node host facades preserve compatibility

r[molten.node_host.facade_compatibility] Molten MUST preserve `molten::error`, `molten::node_state`, and `molten::local_store` as explicit compatibility re-exports of `molten-node-host`. Existing error variants, public types, path validation, namespace layout, constants, and capability behavior MUST remain unchanged.

#### Scenario: Existing root path is used
- GIVEN a caller compiled against an existing root module path
- WHEN it opens and uses node state or a local store
- THEN the caller observes the same type identity and behavior as the new crate path.

#### Scenario: Invalid state locator is used through either path
- GIVEN an absolute, parent-traversing, platform-prefixed, remote, or content-addressed locator
- WHEN either the new crate path or old root path parses it
- THEN both paths MUST deny with the same diagnostic class before filesystem mutation.

### Requirement: Compatibility bridges do not add ambient authority

r[molten.node_host.bridge_authority] Cross-crate compatibility bridges MUST consume already-open capability directories. They MUST NOT accept new ambient filesystem paths, parse CLI arguments, execute processes, contact networks, or make release decisions.

#### Scenario: Root internals derive a store from node state
- GIVEN an already-open `DirectoryRoot`
- WHEN root daemon code requests a ledger, artifact, chunk, or delivery store
- THEN the bridge derives the store from the existing capability without reopening the host path.

### Requirement: Release profile validation binds the reviewed candidate

r[molten.prod_ops.release_profile.candidate_binding] Release-tier profile validation MUST require one valid, non-placeholder candidate content reference and MUST record that reference with the reviewed evidence references.

#### Scenario: Candidate-bound release profile passes

- GIVEN a release-tier profile with a valid candidate reference and complete non-placeholder evidence
- WHEN release profile validation runs
- THEN the canonical validation value records the candidate and the accepted evidence references.

#### Scenario: Missing candidate denies release tier

- GIVEN a release-tier profile without a candidate reference
- WHEN release profile validation runs
- THEN validation denies with a missing-candidate diagnostic.

#### Scenario: Placeholder candidate denies release tier

- GIVEN a release-tier profile with an all-zero or fixture candidate reference
- WHEN release profile validation runs
- THEN validation denies before the profile can support release review.

### Requirement: Production profile export requires a candidate source input

r[molten.prod_ops.production_profile.candidate_input] The production node profile MUST require one explicit canonical non-placeholder candidate source reference at export. It MUST bind that same reference as the profile source-gate input.

#### Scenario: Reviewed candidate exports

- GIVEN an operator supplies a canonical non-placeholder candidate source reference
- WHEN Nickel exports the production node profile
- THEN the export records that reference at the root and as the only source-gate input.

#### Scenario: Missing candidate denies export

- GIVEN no candidate source reference
- WHEN Nickel exports the production node profile
- THEN evaluation fails before a profile artifact is produced.

#### Scenario: Placeholder candidate denies export

- GIVEN an all-zero or repeated dummy candidate source reference
- WHEN Nickel exports the production node profile
- THEN contract validation fails before a profile artifact is produced.

#### Scenario: Candidate and source-gate mismatch denies export

- GIVEN valid candidate and source-gate references that differ
- WHEN Nickel exports the production node profile
- THEN contract validation fails before a profile artifact is produced.

### Requirement: Candidate fixtures remain explicit non-claims

r[molten.prod_ops.production_profile.candidate_fixture_non_claim] Positive profile fixtures MUST name their deterministic candidate reference explicitly and MUST NOT serve as release evidence.

#### Scenario: Fixture profile exports

- GIVEN the positive fixture supplies its named non-placeholder test reference
- WHEN the fixture rail runs
- THEN the profile exports for conformance testing without claiming candidate readiness.

### Requirement: Shutdown admission precedes effects
r[molten.audit_f01.admission] Node shutdown MUST obtain a passing admission decision before adapter shutdown, successful shutdown receipt publication, or active-lock removal.

#### Scenario: Admitted shutdown executes
- GIVEN a current active node and valid shutdown evidence
- WHEN shutdown admission passes
- THEN the shell executes the admitted shutdown plan

#### Scenario: Missing authority denies
- GIVEN an active node and a shutdown request with `authority_refs=[]`
- WHEN dispatch evaluates admission
- THEN dispatch denies before any shutdown effect

### Requirement: Rejection preserves lifecycle state
r[molten.audit_f01.preserve_state] A denied shutdown MUST preserve the active lock, startup evidence, adapter state, and existing successful shutdown evidence.

#### Scenario: Separate denial evidence remains diagnostic
- GIVEN a denied shutdown request
- WHEN the shell records denial evidence
- THEN the evidence describes rejection without changing active lifecycle state

#### Scenario: Missing policy cannot stop the node
- GIVEN an active node and a shutdown request with empty policy or resource references
- WHEN admission denies
- THEN the active lock and successful lifecycle artifacts remain unchanged

### Requirement: Receipts distinguish plans from observations
r[molten.audit_f01.observed_effects] Shutdown receipts MUST distinguish admission, observed effect completion, and failed or uncertain effects without treating a plan as completed shutdown.

#### Scenario: Completed shutdown has observed evidence
- GIVEN an admitted shutdown whose required effects complete
- WHEN the shell publishes success
- THEN the receipt binds the request and observed shutdown effects

#### Scenario: Adapter error cannot become success
- GIVEN an admitted shutdown whose adapter reports an error
- WHEN the shell records the outcome
- THEN the outcome does not claim complete shutdown from admission alone

### Requirement: Validation preserves evidence limits
r[molten.audit_f01.validation] F01 validation MUST include normal repository regressions, rejection state comparisons, adapter ordering tests, and explicit executed-versus-static evidence labels.

#### Scenario: Executed regression supplies scoped evidence
- GIVEN accepted and rejected shutdown tests in the normal repository suite
- WHEN the implementation checks execute
- THEN their results identify the source revision and tested boundaries

#### Scenario: Static review is not execution evidence
- GIVEN only the original static F01 analysis
- WHEN a completion receipt describes validation
- THEN it does not claim an executed shutdown reproduction or live-node correctness

### Requirement: Duplicate results remain historical
r[molten.audit_f14.duplicate_scope] Shutdown duplicate suppression MUST remain separate from current stopped classification and MUST NOT automatically reexecute a historical request.

#### Scenario: Prior-run duplicate stays suppressed
- GIVEN shutdown request R completed in run A and run B is active
- WHEN run B receives exact request R
- THEN dispatch suppresses repeated shutdown effects and reports the historical result separately

#### Scenario: Historical success cannot stop the loop
- GIVEN run B retains its active lock after duplicate suppression
- WHEN the control loop reads the passing receipt from run A
- THEN that receipt alone does not set `has_stopped=true` or terminate the loop as stopped

### Requirement: Stopped observations bind the current run
r[molten.audit_f14.current_binding] Current stopped classification MUST require matching current-run shutdown observations and MUST distinguish separate runs with identical startup content.

#### Scenario: Current shutdown establishes stopped state
- GIVEN a newly admitted request completes shutdown for the current run
- WHEN the shell supplies matching lifecycle observations
- THEN the core can classify the current run as stopped

#### Scenario: Equal startup content does not merge runs
- GIVEN separate runs with identical canonical startup inputs
- WHEN a shutdown observation belongs only to the earlier run
- THEN the later run cannot use that observation as its own stopped evidence

### Requirement: Incomplete observations preserve state
r[molten.audit_f14.preserve_state] Missing, conflicting, or unreadable current-run observations MUST produce an unresolved or rejected classification without shutdown effects or active-lock mutation.

#### Scenario: Consistent active observations stay active
- GIVEN a current active lock and no current shutdown observation
- WHEN the core classifies a historical duplicate
- THEN current lifecycle status remains active

#### Scenario: Observation error cannot prove shutdown
- GIVEN an unreadable shutdown artifact or conflicting run binding
- WHEN the shell requests lifecycle classification
- THEN the result does not claim stopped state and preserves current lifecycle state

### Requirement: Compatibility and validation retain evidence scope
r[molten.audit_f14.validation] F14 validation MUST cover restart duplicates, current shutdown, legacy receipt interpretation, and adapter rejection while preserving executed-versus-static claim boundaries.

#### Scenario: Repository regression records bounded behavior
- GIVEN a normal repository test for shutdown R, restart, and duplicate R
- WHEN the test executes
- THEN it records duplicate suppression, current active state, and no false stopped observation

#### Scenario: Legacy receipt cannot gain a run binding
- GIVEN a historical receipt without sufficient current-run evidence
- WHEN compatibility or replay code reads it
- THEN it remains historical evidence and does not gain current shutdown or execution claims

### Requirement: Deletion gate facts are admitted before diagnostic construction

r[molten.lifecycle.gc_cleanup_gates.bounded_facts] Molten MUST reject a resource deletion-gate input with more than 64 owner refs, more than 64 finalizers, or more than 256 facts in any cleanup-receipt, live-owner, pin, retention-policy, or deletion-authority collection. It MUST reject any resource, owner, finalizer, cleanup, live-owner, pin, retention, or authority fact longer than 4096 UTF-8 bytes. These checks MUST occur before formatting or cloning any deletion-gate diagnostic. Inputs at the exact count and byte limits MUST retain the same blocker decisions and clearing transitions as smaller inputs. Out-of-bound input MUST NOT yield a deletion-ready or blocked decision.

#### Scenario: Exact-bound pin facts still block cleanup
- GIVEN 256 admitted pin refs and valid deletion authority
- WHEN the deletion gate evaluates the resource
- THEN the decision is blocked with those pins as unresolved blockers.

#### Scenario: Clearing bounded blockers restores readiness
- GIVEN an exact-bound admitted owner or finalizer set and valid deletion authority
- WHEN a live owner or unresolved finalizer clears
- THEN the deletion gate returns deletion-ready without changing the remaining in-bound facts.

#### Scenario: One extra fact is denied before diagnostics
- GIVEN 257 pin refs or 65 owner refs
- WHEN the deletion gate admits the input
- THEN it returns an error before producing any decision or formatting a corresponding diagnostic.

#### Scenario: One oversized fact is denied before formatting
- GIVEN a finalizer or pin fact of 4097 UTF-8 bytes
- WHEN the deletion gate admits the input
- THEN it returns an error before constructing that fact's diagnostic.

### Requirement: Dedup acceptance does not prove publication
r[molten.audit_f03.recover_publication] Ingress MUST reconcile dedup acceptance with exact publication observations before it reports successful enqueue or requests recovery publication.

#### Scenario: Known incomplete publication recovers
- GIVEN committed dedup intent and authoritative absence of both queue publication and dispatch
- WHEN reconciliation admits recovery for the same request
- THEN the shell publishes that request through the normal queue boundary

#### Scenario: Missing evidence cannot become silent success
- GIVEN an exact duplicate with no available queue receipt
- WHEN reconciliation lacks sufficient publication observations
- THEN ingress reports an unresolved outcome instead of successful enqueue

### Requirement: Recovery suppresses repeated effects
r[molten.audit_f03.no_blind_replay] Recovery MUST inspect exact inbox and dispatch observations and MUST NOT infer permission to repeat effects from a missing receipt.

#### Scenario: Inbox publication survives receipt loss
- GIVEN the exact inbox request exists after a crash before queue receipt publication
- WHEN recovery validates its identity
- THEN recovery reuses the publication without another enqueue or automatic dispatch

#### Scenario: Dispatched request is not enqueued again
- GIVEN matching dispatch evidence and an absent inbox and queue receipt
- WHEN the same ingress envelope returns
- THEN recovery suppresses enqueue and preserves the historical dispatch result

### Requirement: Uncertainty blocks mutation
r[molten.audit_f03.uncertainty] Ingress recovery MUST preserve unknown outcomes and block normal effects after ambiguous persistence, conflicting identity, or unavailable required observations.

#### Scenario: Reconciled observations permit a bounded result
- GIVEN healthy reopened storage and consistent exact operation observations
- WHEN reconciliation evaluates those facts
- THEN it returns the supported publication result without changing operation identity

#### Scenario: Commit error does not prove absence
- GIVEN an ambiguous commit or synchronization error
- WHEN ingress recovery evaluates the request
- THEN it preserves uncertainty and performs no blind replay or successful acknowledgement

### Requirement: Rejection preserves prior state
r[molten.audit_f03.preserve_state] Rejected ingress recovery MUST preserve prior dedup, inbox, and dispatch state and MUST NOT rewrite conflicting evidence as success.

#### Scenario: Exact duplicate preserves identity
- GIVEN matching durable publication and dedup evidence
- WHEN duplicate reconciliation completes
- THEN the existing request identity and publication remain unchanged

#### Scenario: Conflicting payload denies recovery
- GIVEN queue evidence whose payload does not match the dedup request reference
- WHEN recovery evaluates the conflict
- THEN recovery denies mutation and retains the conflicting observations for diagnosis

### Requirement: Recovery validation states its limits
r[molten.audit_f03.validation] F03 validation MUST include normal repository publication-boundary tests and distinguish static evidence, simulated faults, and executed persistence observations.

#### Scenario: Reopen tests cover both publication windows
- GIVEN tests for crashes after dedup and after enqueue before receipt publication
- WHEN those tests reopen controlled durable state
- THEN results identify observed recovery behavior and exact tested boundaries

#### Scenario: Local tests do not prove consensus
- GIVEN passing local recovery tests or the original static finding
- WHEN completion receipts state their claims
- THEN they do not claim power-loss durability, exactly-once external effects, or consensus recovery

### Requirement: Producer measures exact executed build into a runtime binding and a build attestation
r[molten.startup_binding.producer] The producer MUST execute a reviewed same-source Nix candidate and Octet build profile in one hermetic derivation with two outputs. The build attestation MUST bind measured compiled executable bytes, source, the complete build input closure with a BLAKE3 NAR identity for every path, actual toolchain, policy, profile and the candidate derivation. The runtime binding MUST bind the same executable, policy, profile and complete retained gate cohorts, the measured candidate runtime closure, and the attestation's `build-closure` bytes by content as `provenance_ref`. The runtime binding MUST NOT reference the attestation or any derivation or build-time path. The producer MUST NOT substitute package version or matching caller references for those measurements.

#### Scenario: Executed candidate produces a runtime binding and its attestation
- GIVEN one immutable source selected for both actual candidate compilation and real Octet runs
- WHEN the producer executes its strict gate and measures the realized outputs
- THEN the runtime output holds a versioned detached binding that identifies exact bytes without embedding an executable selfhash
- AND the attestation output holds the measured build closure that the binding's `provenance_ref` names.

#### Scenario: Runtime output stays free of build paths
- GIVEN the produced runtime output
- WHEN Nix registers its references and the closure-bound check reads its closure
- THEN the closure is the measured runtime listing plus the output, contains no derivation and no attestation, and stays under the declared bound.

#### Scenario: Strict gate does not pass
- GIVEN real Octet artifacts whose strict gate denies or whose files cannot be read
- WHEN the producer runs
- THEN no admissible passing producer output is emitted.

### Requirement: Independent producer authentication of the runtime binding
r[molten.startup_binding.authentication] Fresh startup MUST authenticate the selected runtime output against an independently selected full public key authorized for the reviewed producer profile, verify actual content and the actual executing candidate, and MUST reject unsigned, synthetic, stale, tampered, wrong-candidate and evidence-self-trusted output. Nix local-build or content-addressed trust alone MUST NOT suffice. Startup MUST NOT need, read or measure the build closure.

#### Scenario: Experimental real positive control
- GIVEN an actual successfully executed producer runtime output and a separately provisioned explicitly experimental signer selected independently of evidence
- WHEN normal startup authenticates and measures that exact executable and its declared runtime closure
- THEN source admission can pass without claiming production operator approval or compiler correctness.

#### Scenario: Self-trust is not authority
- GIVEN a binding carrying its own key or only local-build/content-addressed trust
- WHEN fresh startup evaluates authentication
- THEN startup rejects before destructive restart preparation, lifecycle writes or activation and preserves lock and prior evidence.

#### Scenario: A signature named like the selected key is not enough
- GIVEN a runtime output whose only signature carries the selected key's name but was made by a different secret key, and a gate running as an unprivileged, non-trusted Nix user
- WHEN fresh startup authenticates the output
- THEN the signature is verified against the selected public key in the verifier client, not by the daemon's configuration, and startup rejects.

### Requirement: Versioned replay and operator refresh
r[molten.startup_binding.refresh] Incompatible binding or cohort rules MUST require a new version. Historical receipts MUST remain historical and MUST NOT acquire fresh producer authenticity during replay. Operator documentation MUST explain refresh, independent trust selection and explicit nonclaims.

#### Scenario: Candidate changes
- GIVEN executable, source, dependency, toolchain, policy, profile or gate artifact bytes have changed
- WHEN an operator requests fresh startup
- THEN the operator must obtain a new real producer output and independently select its authenticated binding instead of relabeling old evidence

### Requirement: Normal startup consumes real gate evidence
r[molten.audit_f02.real_evidence] Normal node startup MUST consume independently validated source-gate artifacts and MUST NOT substitute synthetic passing evidence.

#### Scenario: Exact gate artifacts admit startup
- GIVEN complete real gate artifacts for the selected candidate and policy
- WHEN normal startup validates them
- THEN source-gate admission passes with their exact references

#### Scenario: Missing artifacts deny startup
- GIVEN no independently validated source-gate artifacts
- WHEN normal startup evaluates admission
- THEN startup denies without a synthetic fallback

### Requirement: Gate evidence binds the candidate
r[molten.audit_f02.candidate_binding] Startup admission MUST validate candidate identity, policy, profile, toolchain, and required gate artifact linkage before activation.

#### Scenario: Matching candidate evidence remains bound
- GIVEN valid gate artifacts with matching candidate and policy bindings
- WHEN startup records acceptance
- THEN its receipt preserves those bindings

#### Scenario: Stale or tampered evidence denies
- GIVEN stale, malformed, tampered, or wrong-candidate gate artifacts
- WHEN startup evaluates the artifacts
- THEN startup denies and preserves prior lifecycle state

### Requirement: Fixture composition stays test-only
r[molten.audit_f02.fixture_isolation] Synthetic source-gate fixtures MUST remain limited to explicit test-only composition and unavailable as normal startup acceptance evidence.

#### Scenario: Explicit fixture tests remain possible
- GIVEN an explicit test-only composition for pure gate decisions
- WHEN the test supplies a synthetic gate value
- THEN the test can exercise that decision without claiming real Octet execution

#### Scenario: Compatibility wrapper cannot bypass validation
- GIVEN a normal startup compatibility wrapper and a synthetic gate value
- WHEN the wrapper reaches startup admission
- THEN admission rejects the value rather than treating fixture metadata as execution evidence

### Requirement: Startup evidence checks have bounded claims
r[molten.audit_f02.validation] F02 validation MUST cover normal-path artifact adapters, rejected-state preservation, and fixture isolation without presenting static analysis as executed startup evidence.

#### Scenario: Normal-path regressions record their scope
- GIVEN normal repository tests for real artifacts and rejected inputs
- WHEN those tests execute
- THEN the evidence identifies the candidate, tested adapter boundary, and results

#### Scenario: Fixture pass cannot replace gates
- GIVEN only a passing synthetic fixture test or the original static finding
- WHEN startup or completion needs real gate evidence
- THEN that evidence remains insufficient

### Requirement: The v2 runtime profile binds its attestation by content
r[molten.startup_binding.runtime_profile] Startup-binding admission MUST accept only binding schema `molten-node-source-binding-v2` with producer profile `molten-nix-source-binding-v2`, and MUST require `provenance_ref` to be a BLAKE3 content ref. A binding without `provenance_ref`, with a malformed one, or with producer `molten-nix-source-binding-v1` or `molten-nix-guest-runtime-binding-v1` MUST be refused. The profile MUST declare which measured closure a node checks, and the v2 profile MUST declare the `candidate-runtime` role only. Cohort and grant source-binding refs MUST name the runtime binding's content, never a store path.

#### Scenario: v2 admits
- GIVEN a v2 runtime binding with a content-ref `provenance_ref` and otherwise valid identities
- WHEN admission runs
- THEN it accepts and selects the runtime closure profile.

#### Scenario: Retired or incomplete bindings are refused
- GIVEN a binding with a v1 or guest producer profile, or with a missing or malformed `provenance_ref`
- WHEN admission runs
- THEN it refuses as an unsupported producer, an invalid identity or an unparseable binding.

### Requirement: Nodes measure exactly the declared runtime closure
r[molten.startup_binding.runtime_closure] Startup MUST read the runtime binding's measured runtime closure, require its graph to match the retained graph bytes, require the output's signed Nix closure to equal that listing plus the output itself, and NAR-measure every listed path. A closure path the listing omits, a reference to the build attestation, and any derivation MUST be refused. A cohort-local cache MAY skip only the repeated NAR rehash of an exact, previously measured runtime closure.

#### Scenario: Exact runtime closure admits
- GIVEN a signed runtime output whose Nix closure is its listing plus itself and whose listed NAR identities match
- WHEN startup measures it
- THEN the runtime closure check passes.

#### Scenario: Omitted, attestation or derivation references are refused
- GIVEN a signed runtime output whose closure contains a loaded path missing from the listing, the attestation output, or a `.drv`
- WHEN startup measures it
- THEN startup refuses with `UnlistedReference` or `DerivationPath`.

### Requirement: The validation record names its provenance
r[molten.startup_binding.validation_record] Accepted source admission MUST record `node-source-binding-validation-v2` with the binding schema, the producer profile, the binding, executing and gate refs, and `provenance_ref`.

#### Scenario: Record names producer and provenance
- GIVEN an admitted v2 runtime binding
- WHEN startup records its validation
- THEN the record names `molten-nix-source-binding-v2` and the binding's `provenance_ref`.

### Requirement: The approval host verifies the build attestation
r[molten.startup_binding.attestation_verification] An operator command on the approval host MUST authenticate both the runtime output and the attestation by the selected key. It MUST require `provenance_ref` and the attestation manifest to name the BLAKE3 of the attestation's `build-closure` bytes, and require the attested candidate, source, toolchain, policy, profile, derivation and runtime listing to match the binding. It MUST check both executables against the binding, and NAR-measure every runtime and build path. When asked, it MUST rebuild the candidate derivation and require bit-identical outputs. Its record MUST be approval evidence only, granting no startup admission or production authority, and a denied verification MUST write no record.

#### Scenario: A good pair verifies
- GIVEN a signed runtime output and its signed attestation whose identities agree
- WHEN the approval host runs the verifier, with and without a rebuild
- THEN it writes a verification record that names the binding, `provenance_ref` and the rebuild outcome.

#### Scenario: A mismatched or tampered attestation is rejected
- GIVEN a binding whose `provenance_ref` names other bytes, a tampered `build-closure` entry, a store copy whose NAR differs, an unsigned attestation, a runtime output that names its attestation, or a rebuild that differs
- WHEN the approval host runs the verifier
- THEN it rejects and writes no record.

### Requirement: The node control service is paced
r[molten.node.control_service_pacing] `node serve` MUST accept a tick interval within 1..=60000 milliseconds and refuse any other value, and a stop marker that is a state-root-relative path, before any effect. After a tick that delivered no ingress and processed no request, and that is not the run's last tick, the service MUST wait until one interval after that tick began, polling at most every 100 ms through an injectable clock port, and MUST end the wait early on pending ingress, a pending control request or the stop marker. A tick that did work MUST NOT wait. When the stop marker is present at a tick boundary or during a wait, the run MUST end there with `has_stopped` and the diagnostic `node control service stop marker observed`, writing no further heartbeat. Every heartbeat, every service-run receipt and the supervisor run key MUST bind the interval.

#### Scenario: An idle run waits one interval between ticks
- GIVEN an idle node and a fake clock that advances only when the service sleeps
- WHEN a run of N ticks is served
- THEN the clock advances exactly N-1 intervals
- AND each of the N heartbeats binds the interval.

#### Scenario: Work and the stop marker end a wait early
- GIVEN a run waiting after an idle tick
- WHEN an ingress envelope arrives or the stop marker appears
- THEN the envelope is delivered on the next tick within one poll
- AND the stop marker ends the run with `has_stopped` and no further heartbeat.

#### Scenario: Out-of-range pacing is refused before any effect
- GIVEN a running node
- WHEN serve is asked for an interval of 0 or 60001 ms, or a stop marker outside the state root
- THEN it refuses and the state root is byte-identical.

### Requirement: The NixOS service stops in order around the serve run
r[molten.node.nixos_service_lifecycle] `nixosModules.molten` MUST pass `tickIntervalMs` (default 5000) and the stop marker to every serve run and `uncleanRestart` (default `deny`) to `node run`. The unit MUST be ordered after `nix-daemon.socket` and `nix-daemon.service` without requiring them. A serve run that fails while the stop marker exists MUST end the loop successfully. The stop script MUST write the stop marker and wait, bounded to 20 seconds inside the 30-second stop budget, for the main process to exit before running `node stop`; under `classify` it MUST NOT run `node stop` while the main process is still alive or the control-service lock remains. An orderly stop at the marker MUST record the run's decision as `pass`.

#### Scenario: The module evaluates with ordered stop and pacing
- GIVEN the exported module with package and trust selected
- WHEN it is evaluated
- THEN the unit is after both nix-daemon units, the serve command carries the interval and the stop marker, and the stop script waits for the main process before `node stop`
- AND an interval of 0 or 60001 and an unknown restart mode are refused.

### Requirement: An unclean prior run is classified with a receipt
r[molten.node.unclean_run_classification] `node run` MUST default to refusing a previous startup that has no clean shutdown receipt, unchanged and without writing. With `classify` it MUST gather evidence from the state root only and MUST recover only when the previous startup and current-run binding parse and agree on an active run, no control request is pending, a leftover control-service lock binds that startup, the last health receipt records no open job, and every started adapter has a declared crash class of `stateless` or `durable-local`, where native hosting recorded by the interrupted serve run's lock or selected in the root makes `services` unknown. A recovery MUST write and import `node-unclean-run-classification-v1` naming the previous startup, the run, the evidence refs, the decision `recovered-after-unclean-stop` and the classifier's source binding, record it as the run's terminal observation, retire the checked service lock, and write a restart health receipt bound to it that is not replay-eligible. A failed check MUST write only a denial receipt, keep the lock, and return the refusal with its ref. Classification MUST NOT write a shutdown receipt on any path.

#### Scenario: Classify recovers a cleanly interruptible run
- GIVEN a running node with its startup and lock, no shutdown receipt, an empty inbox and stateless or durable-local adapters
- WHEN `node run --unclean-restart classify` runs
- THEN the classification receipt, a successor run and a restart health bound to the classification exist
- AND there is still no shutdown receipt.

#### Scenario: Classify denies and changes only its denial receipt
- GIVEN an interrupted run with a pending request, an open job, an adapter of unknown class, a startup/current-run mismatch or a tampered startup
- WHEN `classify` runs
- THEN it returns the refusal naming the denial receipt and the root differs only by that receipt
- AND under `deny` the root is byte-identical.

#### Scenario: A later restart after a clean stop is ordinary
- GIVEN a node recovered by classification and then stopped cleanly
- WHEN it restarts
- THEN the restart health binds the shutdown receipt and no classification is written.

### Requirement: A local serve run that ends early and idle is paced
r[molten.node.control_service_denied_run_pacing] A local `node serve` run that returns its service-run receipt before using all its ticks, having delivered no ingress and processed no request, and not at the stop marker or a shutdown, MUST NOT return sooner than one tick interval after it began. This includes a denial before ticking because a control-service lock exists or a supervisor's restart bound is spent, a failed stop-marker scan, and a run whose ingress scan or control loop fails on a tick. The wait MUST go through the injectable clock port, MUST poll the stop marker at most every 100 ms and end on it, MUST treat an unreadable marker as absent, and MUST NOT end on pending ingress or a pending control request. A stop marker present when the wait begins MUST end it at once. The run MUST still write its receipts and keep its exit status; a lock denial MUST keep the same receipt ref for the same inputs. A run that did work or ran all its ticks MUST NOT gain any wait. A run that returns an error and the live listener's single drain tick are not held.

#### Scenario: A lock bound to another startup denies each run after one interval
- GIVEN a running node whose control-service lock binds an earlier startup and a fake clock that advances only when the service sleeps
- WHEN two serve runs are served back to back
- THEN each is denied with zero ticks and the clock advances exactly one interval per run
- AND both runs write the same deny receipt ref, and the lock remains.

#### Scenario: Pending work does not end the wait, and a restart-bound denial is paced
- GIVEN a lock denial with a pending ingress envelope or a pending control request, or a supervisor policy whose restart bound is spent
- WHEN the run is served
- THEN it is denied with zero ticks, delivers nothing, and the clock advances exactly one interval.

#### Scenario: A run that fails on a tick or cannot read its marker is paced
- GIVEN an unparsable envelope in the ingress topic, or a stop marker path whose parent is a regular file
- WHEN a run of many ticks is served
- THEN it is denied after one tick (ingress) or zero ticks (marker) and the clock advances exactly one interval.

#### Scenario: The stop marker ends the wait
- GIVEN a denied run with a stop marker that appears 300 ms into the wait
- WHEN the run is served
- THEN it returns at 300 ms.

#### Scenario: A marker present at start does not wait
- GIVEN a denied run whose stop marker already exists
- WHEN the run is served
- THEN it returns without sleeping.

#### Scenario: A run that did work or ran all its ticks is unchanged
- GIVEN an idle node
- WHEN a one-tick run is served
- THEN it passes without sleeping, and the idle and busy pacing tests of the paced control service hold unchanged.

### Requirement: Records a later start reads survive a power cut whole
r[molten.node.restart_record_publication] The node daemon MUST write every record a later start or serve run reads to admit a restart, classify the previous run or bound a supervised serve run (the init configuration, profile resolution, identity receipt and identity; the startup receipt; the current-run binding; the node lock; the health receipt, whether written by `node status`, a clean restart or a classified restart; the run's classification and shutdown observations; the shutdown receipt; the control-service lock; the control-service run receipts; and the control ingress envelopes) through a synchronized stage committed by rename or, for the control-service lock, by a link that never replaces an existing lock, followed by a directory synchronization, so that a power cut leaves each record absent, previous or new and whole, never empty or partial. Removing the node lock, the control-service lock, the shutdown receipt or a terminal observation MUST synchronize the parent directory. A permission-denied open of such a publication's lock, stage or leaf MUST be reported as the typed `NodeStateWriteOpenDenied` naming the record, so `node status` on a read-only state root still fails with `NodeStatusHealthOpenDenied` and changes nothing. A start MUST keep denying a second start while the first run's startup has no clean shutdown receipt, and a serve run MUST keep denying a second serve run while a control-service lock exists. A record that is empty or does not decode MUST still be denied, by the classification, the supervised-run count or the ingress scan, with a diagnostic naming the record as torn (empty, or undecodable with its length) that differs from the diagnostic of a record that decodes to a conflicting value.

#### Scenario: A cut during the startup publication keeps the previous run classifiable
- GIVEN an interrupted run with its startup, current-run binding and node lock
- WHEN a classified restart is cut after its new startup stage is synchronized and before it is committed
- THEN the previous startup receipt is unchanged and whole
- AND the next classified start recovers the previous run instead of denying with `Unexpected(Eof)`, and leaves no stage behind.

#### Scenario: A cut during the control-service lock publication leaves no lock
- GIVEN an interrupted run
- WHEN a serve run is cut while publishing its control-service lock
- THEN no control-service lock exists, empty or otherwise
- AND the next classified start recovers the previous run.

#### Scenario: The locks still exclude a second run
- GIVEN a running node whose startup has no shutdown receipt, or whose control-service lock is held
- WHEN a second start under `deny` or a second serve run is attempted
- THEN the start is refused with the unchanged restart denial and the root is unchanged, or the serve run is denied with zero ticks and the lock unchanged
- AND a control-service lock created by another run between the absence check and the commit is never replaced: the publication fails and that lock is unchanged.

#### Scenario: A record torn by an older binary is denied by name
- GIVEN an interrupted run whose node lock, startup receipt or control-service lock is zero-length, or whose control-service lock does not decode
- WHEN a classified start runs
- THEN it is denied and only its denial receipt is written
- AND the diagnostics name `torn node-state record <path>: empty (0 bytes)` or `undecodable (<n> bytes)` for that record, while a lock that binds another startup is reported without the torn diagnostic.

#### Scenario: A cut during the status health publication keeps the previous run classifiable
- GIVEN an interrupted run whose `node status` wrote a health receipt
- WHEN a later `node status` is cut after its health stage is synchronized and before it is committed
- THEN the previous health receipt is unchanged and whole
- AND the next classified start recovers the previous run.

#### Scenario: A read-only state root still denies the status health write with the typed failure
- GIVEN a running node whose state root has mode 0500 and no health receipt
- WHEN `node status` runs as the root's owner
- THEN it fails with `NodeStatusHealthOpenDenied` naming `health-receipt.preserves` with errno 13
- AND the state root is unchanged, with no lock, stage or leaf left.

#### Scenario: A cut service-run receipt does not wedge supervised serve runs
- GIVEN a supervised serve run cut while publishing its service-run receipt
- WHEN the next supervised serve run starts
- THEN no service-run receipt exists, empty or otherwise, and the run passes.

#### Scenario: A torn service-run receipt or ingress envelope is named
- GIVEN a zero-length service-run receipt or ingress envelope left by an older binary
- WHEN a supervised serve run counts its prior runs, or a serve run scans its ingress topic
- THEN the run fails, naming `torn node-state record <path>: empty (0 bytes)` for that record.
