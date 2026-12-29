# Consensus Specification

## Purpose

Defines the `consensus` capability.

## Requirements

### Requirement: Raft-backed control-plane scope
r[molten.consensus.scope] Molten MUST use consensus only for explicitly declared strongly consistent state owned by an admitted control-plane application or system extension. Each use MUST bind a consistency-group manifest, application state-machine manifest, engine profile, membership/config refs, placement refs, authority, resources, and non-claims. Molten MUST NOT require consensus for normal actor messages, ordinary choreography step traffic, gossip fanout, blob transfer, local-only dataspace assertions, or extension state that selected another admitted consistency mechanism.

#### Scenario: Ordinary actor message bypasses consensus
- GIVEN a normal actor-to-actor envelope that does not mutate an explicitly declared consistency group
- WHEN the runtime routes the envelope
- THEN the envelope may use local dataspace or remote transport without creating a consensus log entry.

#### Scenario: System extension owns a scoped group
- GIVEN an admitted system extension declares a consistency group and deterministic application state machine
- WHEN the group is activated through a compatible consistency port
- THEN the engine may order canonical commands for that group
- AND the extension's application semantics remain outside the engine and node core.

#### Scenario: Undeclared extension state bypasses consensus authority
- GIVEN extension code has not attached state to an admitted consistency group
- WHEN it mutates local or otherwise admitted extension state
- THEN consensus evidence is neither required nor fabricated for that mutation.

### Requirement: Raft group manifest
r[molten.consensus.group_manifest] Molten MUST define a Raft group manifest that identifies group id, static members, state-machine kind, command schemas, read mode, snapshot policy, persistence/resource policy, and policy references.

#### Scenario: Manifest declares consensus group
- GIVEN a Raft group manifest for a control-plane registry
- WHEN Molten loads the manifest
- THEN it identifies the group id, initial members, state-machine schema, allowed command kinds, read mode, snapshot policy, resource refs, and policy refs.

### Requirement: Canonical command envelopes
r[molten.consensus.command_envelope] Molten MUST represent replicated control-plane commands as canonical Molten command envelopes with stable hashes, client session ids, sequence numbers, capabilities, resource refs, policy refs, and evidence refs.

#### Scenario: Equivalent commands hash identically
- GIVEN two equivalent command envelopes constructed through different code paths
- WHEN each command is encoded at the canonical boundary
- THEN both command envelopes produce the same command hash and log-entry identity.

### Requirement: Deterministic replicated state machine
r[molten.consensus.deterministic_state_machine] The replicated state-machine boundary MUST be deterministic and MUST NOT perform filesystem, network, process, clock, scripting, runtime scheduling, or adapter side effects during pure apply, read, snapshot, or restore operations.

#### Scenario: Apply returns deterministic state and outputs
- GIVEN the same prior state and committed command envelope
- WHEN two nodes apply the command through the state-machine boundary
- THEN both nodes produce the same next state and declared output records without external side effects during apply.

### Requirement: Transport-neutral Raft messages
r[molten.consensus.transport_neutral_messages] Consensus command and control-plane records MUST be canonical envelopes whose admission semantics are independent of whether a future transport uses local dataspace, Iroh, direct test channels, or another admitted carrier.

#### Scenario: Same command over different transports
- GIVEN the same command envelope delivered through two admitted carriers
- WHEN the receiving consensus boundary validates the envelope content
- THEN both deliveries produce the same admission result for the same local state.

### Requirement: In-process control registry admission receipts
r[molten.consensus.trellis_raft_core] The in-process control registry MUST bind append consistency, local commit, commit advancement, committed reads and snapshot restore to bounded predicate receipts named for the property the registry computes, each carrying the `in-process-registry` evaluator check. A registry receipt MUST NOT claim Trellis evaluation, quorum commitment, quorum membership or read-index freshness that the registry did not compute, and receipt families whose meaning changes MUST change version.

#### Scenario: Append admission names its evaluator
- GIVEN an append request for the control registry
- WHEN Molten admits the request
- THEN the decision binds a `registry-append-consistency` predicate receipt over the command envelope with the `in-process-registry` and prior-log-binding checks
- AND the receipt names no Trellis predicate.

#### Scenario: Local commit names no quorum
- GIVEN an admitted control-registry command
- WHEN the in-process registry commits it
- THEN the commit predicate is `registry-local-commit` bound to the log entry
- AND neither the predicate nor the commit receipt lists quorum members or a quorum-commit check.

#### Scenario: Version-one registry receipt is rejected
- GIVEN a version-one registry predicate, read or commit receipt
- WHEN Molten parses it
- THEN the parser rejects it.

### Requirement: Log-entry admission
r[molten.consensus.log_admission] Molten MUST admit log updates only when term/index ordering, append consistency, commit advancement, and command hash integrity checks pass.

#### Scenario: Conflicting append is rejected
- GIVEN a follower log or recovery input whose previous term or index does not match a log entry
- WHEN the consensus boundary evaluates the update
- THEN the update is rejected before changing committed state.

#### Scenario: Committed command hash is checked
- GIVEN a proposed log entry carrying a command envelope and declared command hash
- WHEN the consensus layer admits the entry
- THEN the declared hash must match the canonical command envelope hash before the entry can be committed or applied.

### Requirement: Client session idempotency
r[molten.consensus.client_sessions] Molten MUST track client sessions and sequence numbers so committed control-plane command application is idempotent at the replicated state-machine boundary.

#### Scenario: Duplicate client sequence is not applied twice
- GIVEN a committed command with client session `S` and sequence number `7` that has already been applied
- WHEN the same client session and sequence number appears again
- THEN the state machine returns the prior recorded result or rejects the duplicate without applying the command a second time.

### Requirement: Linearizable read admission
r[molten.consensus.linearizable_reads] The replicated consensus service MUST support linearizable control-plane reads through read-index admission by default and MUST deny lease-read semantics unless explicit future manifest timing assumptions and policy admission are implemented. A leader MUST NOT take a read index until its commit index covers every entry an earlier leader may have committed: the entry at its commit index belongs to its current term, or its commit index reaches the last entry in its log. Until then a linearizable read MUST be reported retryable rather than served. The in-process control registry has no replicated read index and MUST deny a linearizable read with an explicit diagnostic rather than serve it.

#### Scenario: Read-index admits current read
- GIVEN a leader that has satisfied the configured read-index condition
- WHEN a client requests a linearizable read
- THEN the read can be served from state that is at least as recent as the admitted read index.

#### Scenario: Lease read without lease policy is denied
- GIVEN a group manifest that does not admit lease-read timing assumptions
- WHEN a node attempts to serve a read as a lease read
- THEN the runtime denies the lease-read path and requires read-index or another admitted linearizable read path.

#### Scenario: New leader has not committed a current-term entry
- GIVEN a previous leader committed and acknowledged a write that the new leader holds above its commit index
- WHEN a client requests a linearizable read from the new leader before any current-term entry commits
- THEN the leader reports the read retryable and registers no pending read
- AND after a current-term entry commits, the read index covers the acknowledged write.

#### Scenario: New leader already holds only committed entries
- GIVEN a new leader whose commit index reaches the last entry in its log, with no current-term entry committed
- WHEN a client requests a linearizable read
- THEN the leader takes its commit index as the read index, which covers every write an earlier leader acknowledged.

#### Scenario: In-process registry denies a linearizable read
- GIVEN an in-process control registry holding the requested entry
- WHEN a client requests a linearizable read from it
- THEN the read receipt is denied with the diagnostic that the in-process registry has no replicated read index
- AND the receipt binds no committed-read predicate.

### Requirement: Membership change admission
r[molten.consensus.membership_changes] Molten MUST validate static group membership in the current manifest and MUST treat dynamic voter, learner, joint-consensus, and leadership-transfer changes as denied or future explicit extensions unless represented by an admitted replicated command and policy evidence.

#### Scenario: Unauthorized member add is rejected
- GIVEN a request to add a new voter to a Raft group without an implemented admitted membership-change command path
- WHEN the request reaches the consensus boundary
- THEN the membership change is rejected before it is committed as group configuration.

### Requirement: Snapshot integrity and recovery
r[molten.consensus.snapshot_integrity] Molten MUST bind snapshots to group id, last included term/index, state-machine schema/state, canonical content hash, log refs, session refs, and receipt evidence, and MUST verify those bindings before install or restore.

#### Scenario: Tampered snapshot is rejected
- GIVEN a snapshot artifact whose bytes or content reference do not match the declared snapshot hash
- WHEN a node attempts to parse or install the snapshot
- THEN the snapshot is rejected before replacing local state.

#### Scenario: Recovery replays after admitted snapshot
- GIVEN an admitted snapshot at index `N` and durable committed log entries after `N`
- WHEN a node recovers
- THEN it restores the snapshot and deterministically checks the later committed entries to reconstruct state.

### Requirement: Consensus policy boundary
r[molten.consensus.policy_boundary] Molten MUST gate group installation, command proposal, membership change, linearizable read, and snapshot operations through explicit policy, authority, resource, Trellis-style predicate, or Cairn receipt boundaries before side effects.

#### Scenario: Command proposal without capability is denied
- GIVEN a client command that would mutate Raft-backed control-plane state
- WHEN the command lacks required authority or resource evidence
- THEN the runtime denies the proposal before appending it to the log.

### Requirement: Cairn consensus receipts
r[molten.consensus.cairn_receipts] Molten MUST validate group, command, registry, read, snapshot, recovery, and predicate receipts through canonical parsers before treating those receipts as evidence for later admission or inspection.

#### Scenario: Invalid consensus receipt is excluded
- GIVEN a committed command envelope that references a malformed admission receipt
- WHEN the consensus layer evaluates command evidence
- THEN the malformed receipt is excluded and cannot satisfy policy or audit requirements.

### Requirement: Durable consensus store boundary
r[molten.consensus.durable_store] Molten MUST define a durable storage boundary for logs, snapshots, client-session records, and receipt indexes while keeping filesystem effects outside pure state-machine logic.

#### Scenario: Store persists committed log and session result
- GIVEN a committed command applied to the state machine
- WHEN the store adapter persists consensus metadata
- THEN it records log entries, snapshots, client-session results, and receipt refs without changing pure apply semantics.

### Requirement: Consensus observability
r[molten.consensus.observability] Molten MUST emit or classify structured evidence for consensus operations including group id/ref, term, index, node/member refs, message or command kind, admission decision, commit state, and receipt reference.

#### Scenario: Commit emits trace event
- GIVEN a log entry that becomes committed
- WHEN observability evidence is recorded
- THEN the record identifies group id/ref, term, index, member refs, admission decision, and receipt reference.

### Requirement: Consensus recovery
r[molten.consensus.recovery] Molten MUST recover Raft-backed state by restoring the latest admitted snapshot, checking durable committed log entries, restoring client-session idempotency records, and validating receipt indexes.

#### Scenario: Restart reconstructs state
- GIVEN a node with a durable snapshot, log suffix, client-session table, and receipt index
- WHEN the node restarts
- THEN it reconstructs the same committed state-machine value and does not reapply already recorded client-session commands.

### Requirement: Consensus integration tests
r[molten.consensus.integration_tests] Molten MUST include tests for group manifest validation, command proposal/commit/apply, read-index behavior, duplicate client sequence rejection, static membership bounds, snapshot restore, durable store status, and receipt validation.

#### Scenario: Control-plane command commits
- GIVEN a Raft-backed control-registry fixture with admitted policy
- WHEN a client proposes a valid registry command
- THEN the command commits, applies once, emits receipt evidence, and becomes visible through an admitted read.

### Requirement: Consensus property tests
r[molten.consensus.property_tests] Molten MUST use bounded Hegel property tests for generated finite logs, sessions, snapshots, and control-registry commands within supported bounds.

#### Scenario: Generated duplicate sessions remain idempotent
- GIVEN a generated sequence of client-session commands with possible duplicate sequence numbers
- WHEN the model applies admitted committed commands
- THEN each unique client session sequence mutates state at most once.

### Requirement: Consensus transport tests
r[molten.consensus.transport_tests] Molten MUST test that canonical consensus command envelopes are interpreted identically when passed through the local test boundary and dataspace/control-plane integration layers.

#### Scenario: Control command has identical interpretation
- GIVEN the same command envelope and the same local control-registry state
- WHEN the request is delivered through a local test path and through a coordination/dataspace-facing path
- THEN both paths produce the same admission decision.

### Requirement: First Raft-backed choreography registry
r[molten.consensus.choreography_registry] Molten SHOULD demonstrate the first Raft-backed control-plane state machine by replicating installed choreography protocol artifacts or another explicitly selected control-plane registry.

#### Scenario: Choreography protocol artifact becomes replicated control-plane state
- GIVEN an admitted protocol artifact or another selected control-plane record
- WHEN the registry install command commits
- THEN nodes that apply the committed command expose the same artifact hash, registry namespace/name, and receipt reference.

### Requirement: Control-registry command logs are deterministic
r[molten.consensus_state_machine_proof.registry_log_determinism] Molten MUST prove that independent control-registry runtimes applying the same admitted command log produce identical state refs, registry receipt refs, log entry refs, and commit receipt refs after each committed command.

#### Scenario: Matching logs converge
- GIVEN two independent control-registry runtimes with the same manifest
- WHEN both apply the same bounded admitted command log
- THEN their registry state refs match after every committed command
- AND their emitted registry and commit receipt refs match.

### Requirement: Duplicate client sequences do not apply twice
r[molten.consensus_state_machine_proof.duplicate_client_sequence] Molten MUST prove that duplicate client-session and sequence-number commands return prior result evidence or deny without applying the state-machine mutation a second time.

#### Scenario: Duplicate command preserves state
- GIVEN a committed control-registry command for a client session and sequence number
- WHEN the same client session and sequence number is submitted again
- THEN Molten returns prior result evidence or a denial receipt
- AND the registry state ref does not advance a second time.

### Requirement: Control-registry snapshots restore equivalent state
r[molten.consensus_state_machine_proof.snapshot_restore_equivalence] Molten MUST prove that control-registry snapshots and restore receipts preserve canonical registry state refs and fail closed for missing, stale, or tampered snapshot evidence.

#### Scenario: Snapshot restore preserves registry ref
- GIVEN a control-registry runtime with committed commands and a canonical snapshot
- WHEN Molten restores a fresh runtime from the snapshot
- THEN the restored registry state ref equals the snapshotted state ref
- AND restore evidence binds the snapshot ref and checks.

### Requirement: Generic capability tokens do not replace membership admission
r[molten.capability_token.no_generic_membership] Molten MUST NOT allow generic capability tokens or proofsets to replace Raft membership preflight, quorum-safety predicate receipts, read-index evidence, or membership commit receipts.

#### Scenario: Membership token supports request only
- GIVEN a peer presents a capability token permitting it to request Raft membership preflight
- WHEN membership admission evaluates the peer
- THEN the token can satisfy only the request authority input
- AND separate membership preflight, quorum-safety, and commit evidence remain required before membership changes.

### Requirement: Subscriber peers are not Raft members
r[molten.peer_subscriber.raft_boundary] Molten MUST NOT treat subscriber, observer, or read-only peer roles as Raft voters, non-voters, learners, or linearizable read replicas without separate membership admission and read-index/read-capability evidence.

#### Scenario: Subscriber cannot serve linearizable read by role alone
- GIVEN a peer has a read-only subscription grant for control-plane status summaries
- WHEN a client asks that peer to serve a linearizable control-plane read
- THEN Molten denies unless separate read-index and read-capability evidence is present
- AND the subscriber role is not recorded as Raft membership.

### Requirement: Raft membership changes have canonical records
r[molten.raft_membership_admission.model] Molten MUST define canonical Raft membership-change request, preflight receipt, and commit receipt records that bind group id, target peer/node, requested role, prior configuration ref, proposed configuration ref, authority refs, policy refs, resource refs, peer/session refs, source-gate/provenance refs, readiness refs, and diagnostics.

#### Scenario: Preflight receipt binds target and config
- GIVEN an operator requests adding a node to a Raft-backed control-plane group
- WHEN Molten emits a membership preflight receipt
- THEN the receipt names the group, target node, requested role, prior config ref, proposed config ref, evidence refs, decision, and diagnostics
- AND the receipt ref is derived from canonical Preserves bytes.

### Requirement: Raft membership is stronger than peer connectivity
r[molten.raft_membership_admission.stronger_than_peer] Molten MUST NOT admit Raft/control-plane membership from connected peer state, transport observations, gossip topic joins, docs namespace joins, protocol sessions, or job-pool joins alone.

#### Scenario: Connected peer cannot become voter implicitly
- GIVEN a peer session is connected and admitted for a gossip topic
- WHEN a Raft group membership check evaluates the peer
- THEN membership admission denies without a dedicated membership-change request and preflight receipt
- AND no Raft configuration entry is appended.

### Requirement: Membership preflight checks control-plane readiness
r[molten.raft_membership_admission.preflight_checks] Molten MUST require membership preflight to validate peer session scope, membership authority, policy, resources, source-gate/provenance, state-machine/schema compatibility, transport support, replay support, snapshot/log catch-up readiness, and operator evidence before mutation.

#### Scenario: Missing source-gate denies membership
- GIVEN a peer has valid transport and peer-session evidence but lacks current source-gate or provenance evidence for the control-plane artifact set
- WHEN membership preflight runs
- THEN the preflight decision is deny
- AND diagnostics identify source-gate or provenance evidence as missing.

### Requirement: Membership transitions preserve quorum safety
r[molten.raft_membership_admission.quorum_safety] Molten MUST bind Trellis/Raft predicate receipts for quorum preservation and configuration transition safety before any Raft membership change can commit.

#### Scenario: Unsafe removal denies before commit
- GIVEN a proposed membership change would remove voters without preserving quorum under the configured transition rule
- WHEN membership preflight or commit validation runs
- THEN the decision is deny
- AND no membership commit receipt claims the unsafe configuration.

### Requirement: Membership diagnostics distinguish evidence classes
r[molten.raft_membership_admission.diagnostics] Molten SHOULD diagnose peer connectivity, membership preflight, committed membership state, readiness evidence, and linearizable read evidence as separate state classes.

#### Scenario: Status shows connected but not member
- GIVEN a peer is connected but has no passing membership preflight or commit receipt
- WHEN membership diagnostics render status
- THEN they report the peer as connected but not a Raft member
- AND they name the missing membership evidence.

### Requirement: Membership CLI starts with dry-run preflight
r[molten.raft_membership_admission.cli_preflight] Molten SHOULD provide an operator dry-run membership preflight and readback summary before enabling or executing mutating membership changes.

#### Scenario: Dry-run does not mutate group
- GIVEN an operator runs membership preflight for a candidate node
- WHEN the command completes
- THEN it emits a preflight receipt and readback summary
- AND it does not append a Raft configuration entry or change group membership.

### Requirement: Membership tests cover positive and negative paths
r[molten.raft_membership_admission.positive_negative_tests] Molten SHOULD include positive membership preflight fixtures and negative tests for connected-peer-only, missing authority, missing source-gate, incompatible state-machine, stale snapshot, revoked peer, and quorum-safety denial.

#### Scenario: Connected-peer-only fixture denies
- GIVEN a fixture contains a connected peer session and live transport evidence but no membership-change request
- WHEN membership admission validates the fixture
- THEN admission denies
- AND diagnostics state that peer connectivity is not Raft membership.

### Requirement: Generic peer promotion cannot grant Raft membership
r[molten.peer_promotion.raft_boundary] Molten MUST NOT allow generic peer capability promotion to grant Raft voter, non-voter, learner, control-plane membership, or linearizable-read roles without the separate Raft membership admission and read-index/read-capability gates.

#### Scenario: Promotion to learner denies outside membership path
- GIVEN a peer promotion grant requests promotion to a Raft learner role
- WHEN generic peer promotion validates the request
- THEN validation denies the generic promotion path
- AND diagnostics direct the operator to the Raft membership admission preflight.

### Requirement: Consensus manifests declare algorithm profiles
r[molten.consensus.algorithm_profile_manifest] Molten MUST represent each consistency group with an explicit algorithm profile, admitted profile version, implementation profile, read-consistency support, quorum rule, membership policy refs, placement refs, failure-model caveats, environment scope, and required evidence refs. A Raft algorithm profile MAY be the default only when its selected implementation profile has accepted live distributed-service, transport, durability, recovery, membership, placement, simulation, policy, and operator evidence for the requested environment. An in-process or modeled implementation MUST remain simulation, model, or diagnostic only and MUST NOT become a production fallback. If no implementation satisfies production admission, Molten MUST report that no production engine is available.

#### Scenario: Live admitted Raft profile becomes the default
- GIVEN a live Raft implementation profile has complete accepted production evidence for the requested environment
- WHEN a consistency-group manifest selects the environment's default admitted behavior
- THEN the manifest resolves to that exact Raft algorithm and live implementation profile
- AND the group still requires Raft membership, read-currentness, commit, snapshot, recovery, and evidence boundaries.

#### Scenario: In-process control-registry model denies production selection
- GIVEN the `in-process-raft-control-registry-v1` implementation has only in-process model or fixture evidence
- WHEN a production group resolves an engine
- THEN runtime construction denies that implementation
- AND diagnostics identify it as model or simulation only.

#### Scenario: Unknown algorithm or implementation profile denies
- GIVEN a group manifest names an unknown, unsupported, disabled, or misspelled algorithm or implementation profile
- WHEN group installation or readback validates the manifest
- THEN Molten denies the group before installation
- AND diagnostics identify the unsupported profile without falling back to another engine.

### Requirement: Leaderless quorum profile is experimental and gated
r[molten.consensus.leaderless_profile_boundary] Molten MAY define a Meerkat/QuePaxa-inspired leaderless quorum profile only as an explicit experimental control-plane profile. The profile MUST deny production admission unless policy, proof/model evidence, deterministic simulation evidence, placement evidence, membership evidence, and operator caveat receipts all pass.

#### Scenario: Experimental profile requires evidence
- GIVEN a manifest requests the experimental leaderless quorum profile
- WHEN required proof, simulation, placement, membership, or policy evidence is missing
- THEN Molten denies production admission
- AND the profile can be inspected only as experimental or diagnostic evidence.

#### Scenario: Any-replica proposal is profile-scoped
- GIVEN the experimental profile is admitted for a deterministic simulation run
- WHEN a majority-connected non-leader replica proposes a control-plane command
- THEN the command can progress only through the profile's quorum rule
- AND the emitted commit receipt names the proposing replica, quorum evidence, and experimental caveat.

### Requirement: Consensus reads declare consistency mode
r[molten.consensus.read_consistency_modes] Molten MUST classify every control-plane read request and read receipt as `linearizable`, `local-committed` or `local-stale`. Linearizable reads MUST bind read-index evidence or admitted algorithm-specific quorum evidence. A `local-committed` read MUST be served only by the in-process control registry, MUST bind that instance's committed state, term, index and group manifest, and is authoritative only inside that instance: it carries no replication or quorum read-index evidence. Local-stale reads MAY expose local diagnostics but MUST NOT satisfy mutation guards, release gates, policy currentness checks, membership admission, or production pass evidence.

#### Scenario: Linearizable read has quorum-backed freshness
- GIVEN a client requests a linearizable control-plane read from the replicated consensus service
- WHEN Molten serves the read
- THEN the receipt binds read-index or algorithm-specific quorum freshness evidence
- AND the returned state ref is at least as fresh as the admitted read evidence.

#### Scenario: Local-committed read binds the registry's committed state
- GIVEN an in-process control registry that has committed an entry
- WHEN a client requests a `local-committed` read of that entry
- THEN the receipt passes and binds the registry's current committed state, term, index and a `registry-committed-read` predicate
- AND after a further commit, a new read binds the new state and index.

#### Scenario: Local-stale read is visibly non-authoritative
- GIVEN a client requests a local-stale control-plane read from a replica that may lag
- WHEN Molten serves the read
- THEN the receipt marks the response as local-stale and binds no committed-read predicate
- AND downstream gates reject that receipt wherever linearizable currentness is required.

### Requirement: Consensus placement evidence is explicit
r[molten.consensus.replica_placement_evidence] Molten SHOULD emit canonical placement reports for consensus groups that bind group id, candidate members, admitted members, fault-domain policy, membership refs, placement policy refs, expected majority-reachability assumptions, latency diagnostics, denied candidates, and refresh requirements.

#### Scenario: Placement report binds selected members
- GIVEN an operator plans a control-plane consensus group
- WHEN placement evaluation runs
- THEN the placement report names the selected members, policy refs, membership evidence, fault-domain diagnostics, and majority-reachability assumptions
- AND the report ref is available to the group manifest or install receipt.

#### Scenario: Unsafe placement denies installation
- GIVEN a candidate placement concentrates members in a disallowed fault domain or lacks required placement evidence
- WHEN group installation validates the placement refs
- THEN Molten denies installation before consensus state is created
- AND diagnostics identify the missing or unsafe placement condition.

### Requirement: Consensus applications use deterministic canonical logs
r[molten.consensus.canonical_log_applications] Molten MUST model control-plane applications as deterministic state machines over canonical command/log envelopes. Application code MUST NOT infer consensus semantics from transport, leader identity, replica locality, or local cache state outside the admitted log/read evidence.

#### Scenario: Same log gives same application state
- GIVEN two replicas have the same admitted command log and application manifest
- WHEN each replica applies the log through the pure state-machine boundary
- THEN they produce the same state ref, application receipt refs, and status assertion refs.

#### Scenario: Local cache cannot bypass log evidence
- GIVEN a replica has local cached control-plane state but no admitted commit or read evidence for a requested current value
- WHEN a mutation guard or release gate evaluates the cache result
- THEN the gate denies the cache result as insufficient evidence
- AND requires the relevant log, commit, or linearizable read receipt.

### Requirement: Consensus non-claim boundaries are recorded
r[molten.consensus.non_claim_boundaries] Molten MUST record explicit non-claim boundaries for consensus groups: no Byzantine tolerance, no general-purpose database guarantee, no ordinary actor-message ordering, no global dataspace, no blob/gossip/job transport ordering, no lease-read semantics without accepted timing assumptions, and no production leaderless profile without accepted evidence.

#### Scenario: Unsupported use is diagnostic-only
- GIVEN a report tries to use consensus evidence as proof of Byzantine tolerance, general database correctness, ordinary actor ordering, global dataspace consistency, or transport delivery correctness
- WHEN evidence gates evaluate the report
- THEN the report cannot satisfy those claims
- AND diagnostics name the consensus non-claim boundary that applies.

#### Scenario: Lease read remains denied without timing policy
- GIVEN a group manifest lacks accepted lease timing assumptions and policy evidence
- WHEN a replica attempts to serve a control-plane read as a lease read
- THEN Molten denies the lease-read path
- AND requires linearizable read evidence or a visibly local-stale receipt.

### Requirement: Consensus engines are registered by explicit profile identity
r[molten.consensus.engine_registry] Molten MUST maintain an explicit consensus engine registry keyed by algorithm profile id and admitted profile version. Each registry entry MUST declare implementation id, supported read consistency modes, currentness evidence classes, membership/config capabilities, production-admission status, required evidence refs, conformance receipt refs, and operator caveats. Supported modes and currentness classes MUST describe the selected implementation, not unimplemented algorithm guarantees. The in-process registry MUST declare `local-committed` and `local-stale` modes with local committed-state currentness and MUST NOT advertise linearizable reads or quorum read-index evidence.

#### Scenario: Registered Raft profile resolves
- GIVEN a control-plane group manifest names the admitted Raft algorithm profile and profile version
- WHEN runtime construction resolves the manifest through the consensus engine registry
- THEN the registry returns the selected engine descriptor
- AND the descriptor binds implemented read modes, currentness classes, membership capability, conformance refs, and production-admission status.

#### Scenario: Unknown engine profile denies
- GIVEN a control-plane group manifest names an unknown, disabled, or misspelled algorithm profile
- WHEN runtime construction resolves the manifest through the consensus engine registry
- THEN Molten denies runtime construction before opening control-plane state
- AND diagnostics name the unsupported profile without falling back to another engine.

#### Scenario: Local registry cannot be admitted for linearizable reads
- GIVEN the in-process registry engine and a model-environment admission request
- WHEN the request requires linearizable mode or capability
- THEN admission denies the unsupported mode or capability
- AND local-committed admission remains available without claiming quorum evidence.

### Requirement: Consensus engines implement a common control-plane interface
r[molten.consensus.engine_interface] Molten MUST define a common control-plane consensus engine boundary for proposals, linearizable reads, local-stale reads, snapshots, recovery, membership/config transitions, placement validation, and readback summaries. Engine implementations MUST return canonical commit, denial, read, snapshot, recovery, and diagnostic receipts that preserve common evidence fields while allowing engine-specific evidence refs.

#### Scenario: Proposal uses normalized commit receipt
- GIVEN a valid control-plane command and an admitted engine descriptor
- WHEN Molten proposes the command through the engine interface
- THEN the engine returns a normalized commit or denial receipt
- AND the receipt binds operation id, state-machine id, engine profile, quorum/currentness evidence, command ref, and resulting state ref.

#### Scenario: Engine-specific evidence stays attached
- GIVEN an admitted engine requires algorithm-specific evidence such as term/index, quorum certificate, ballot, view, or proof ref
- WHEN the engine emits a normalized receipt
- THEN common receipt fields remain stable for coordination and policy gates
- AND engine-specific evidence is attached as opaque evidence refs without being interpreted by engine-agnostic callers.

### Requirement: Runtime engine selection is manifest-driven and fail-closed
r[molten.consensus.runtime_engine_selection] Molten MUST construct control-plane runtimes by resolving the group manifest's algorithm profile through the consensus engine registry rather than hard-coding a single Raft-only runtime path. Runtime construction MUST deny profiles that are not registered, not policy-admitted for the requested environment, or missing required evidence refs.

#### Scenario: Manifest selects admitted production engine
- GIVEN a group manifest names a registered production-admitted engine profile with complete evidence refs
- WHEN Molten constructs the control-plane runtime
- THEN runtime construction selects the matching engine implementation
- AND readback reports the selected engine, profile version, production status, and evidence refs.

#### Scenario: Experimental engine cannot start as production
- GIVEN a group manifest requests an experimental leaderless engine profile for production use
- WHEN runtime construction checks policy and evidence admission
- THEN construction denies unless the profile has accepted production-admission policy and all required proof, simulation, placement, membership, and operator evidence
- AND diagnostics identify each missing admission class.

### Requirement: Engine admission policy is auditable
r[molten.consensus.engine_admission_policy] Molten MUST require auditable policy evidence before a consensus engine registry entry can be marked production-admitted. Admission evidence MUST include implementation identity, profile version, supported consistency modes, failure model, non-claim boundaries, conformance receipts, placement requirements, membership requirements, and proof/model or simulation evidence appropriate to the algorithm.

#### Scenario: Complete admission evidence admits engine
- GIVEN an engine registry entry has accepted implementation identity, policy refs, conformance receipts, placement requirements, membership requirements, and proof or simulation evidence
- WHEN engine admission policy evaluates the entry
- THEN the entry may be marked production-admitted for the declared environment
- AND readback includes the evidence refs used for that admission.

#### Scenario: Missing conformance evidence denies admission
- GIVEN an engine registry entry omits required conformance or proof/model evidence
- WHEN engine admission policy evaluates the entry
- THEN production admission denies
- AND diagnostics name the missing evidence class and profile id.

### Requirement: Consensus application state is engine-portable
r[molten.consensus.engine_portable_state] Molten MUST keep control-plane application state machines independent from consensus engine internals. Application state transitions MUST consume canonical command/log envelopes and normalized commit/read evidence, and MUST NOT infer application semantics from engine-specific leader identity, term, view, ballot, transport path, replica locality, or local cache state.

#### Scenario: Same canonical commands produce same state across engines
- GIVEN two admitted engine simulations apply the same canonical control-plane command sequence to the same application manifest
- WHEN each engine emits normalized commit receipts for the sequence
- THEN Molten derives the same application state ref and application receipt refs
- AND any engine-specific evidence remains outside the application-state hash.

#### Scenario: Engine internals cannot authorize application mutation
- GIVEN an engine-specific local observation lacks a normalized commit or linearizable read receipt
- WHEN a control-plane application mutation guard evaluates the observation
- THEN the mutation guard denies the observation as insufficient evidence
- AND diagnostics require normalized consensus evidence.

### Requirement: Consensus engine switchover requires canonical receipts
r[molten.consensus.engine_switchover_receipts] Molten MUST require a canonical switchover plan and receipt before changing an existing control-plane group from one consensus engine/profile to another. The receipt MUST bind source profile, target profile, source state ref, target bootstrap state ref, membership/config refs, placement refs, fencing epoch, replay/conformance evidence, currentness evidence, operator approval refs, rollback posture, decision, and diagnostics.

#### Scenario: Safe switchover emits committed transition receipt
- GIVEN an existing control-plane group has current linearizable source-state evidence and a target engine profile with admitted policy, placement, membership, and conformance evidence
- WHEN the operator executes an approved switchover plan
- THEN Molten emits a committed switchover receipt
- AND the receipt binds source state, target bootstrap state, fencing epoch, replay evidence, and rollback posture.

#### Scenario: Unsafe switchover denies before target activation
- GIVEN a switchover plan has stale source-state evidence, missing target admission, incompatible membership, missing placement evidence, or failed replay/conformance evidence
- WHEN Molten evaluates the plan
- THEN Molten denies target activation before accepting new writes through the target engine
- AND diagnostics name each failed switchover precondition.

### Requirement: Engine switchover fences stale writers and readers
r[molten.consensus.engine_switchover_fencing] Molten MUST fence stale source-engine writers and stale target-engine readers during and after a consensus engine switchover. Mutation and linearizable-read receipts MUST bind the active engine epoch so downstream gates can reject receipts from inactive or superseded epochs.

#### Scenario: Old engine write is fenced after switchover
- GIVEN a switchover receipt has activated a target engine epoch
- WHEN a delayed source-engine proposal receipt arrives for the prior epoch
- THEN Molten rejects the receipt for current mutation authority
- AND diagnostics identify the stale engine epoch.

#### Scenario: Target read waits for activated epoch
- GIVEN a target engine has bootstrap state but the switchover receipt is not committed
- WHEN a client requests a linearizable control-plane read from the target engine
- THEN Molten denies the read as production currentness evidence
- AND diagnostics require the committed switchover epoch.

### Requirement: Consensus engine capabilities are trait-separated
r[molten.consensus_engine_traits.capability_traits] Molten SHOULD expose consensus engine behavior through separate capability traits for descriptor/readback, proposal transitions, reads, snapshots, and recovery rather than requiring one monolithic trait for every operation.

#### Scenario: Engine declares only supported capabilities
- GIVEN a consensus engine descriptor for an engine that supports reads but not snapshots
- WHEN production admission evaluates the engine
- THEN supported capabilities are explicit
- AND unsupported snapshot behavior cannot be inferred from a no-op trait method.

### Requirement: Proposal transitions have a pure core
r[molten.consensus_engine_traits.pure_transition_core] Consensus proposal admission and state-machine transition logic MUST be testable as a deterministic pure core that performs no filesystem, network, process, clock, scripting, runtime scheduling, or durable-store mutation.

#### Scenario: Invalid command does not mutate runtime
- GIVEN an invalid command envelope and a cloned prior control-registry state
- WHEN the pure transition core evaluates the input
- THEN it returns a denial result
- AND the prior state remains unchanged.

### Requirement: Runtime mutation is a thin consensus shell
r[molten.consensus_engine_traits.imperative_shell] Consensus runtime shells MUST apply mutations, persistence, and receipt storage only after the pure transition core returns an admitted transition result.

#### Scenario: Passing transition updates shell after core
- GIVEN a pure proposal transition result with decision `pass`
- WHEN the runtime shell applies the result
- THEN it updates runtime state and receipt indexes according to the returned canonical values
- AND it does not recompute divergent transition semantics.

### Requirement: Unsupported engine capabilities deny explicitly
r[molten.consensus_engine_traits.unsupported_denials] Molten MUST deny unsupported consensus engine capabilities with canonical diagnostics rather than silently treating missing trait support as success.

#### Scenario: Unsupported recovery denies
- GIVEN an engine descriptor that does not admit recovery
- WHEN recovery is requested for that engine
- THEN Molten emits a deny receipt or error diagnostic before any state replacement.

### Requirement: Trait refactors preserve canonical consensus evidence
r[molten.consensus_engine_traits.hash_stability] Refactoring consensus traits MUST preserve canonical command, registry, commit, read, snapshot, and recovery refs for equivalent semantic inputs unless the change records an explicit schema migration.

#### Scenario: Duplicate proposal ref remains stable
- GIVEN a duplicate client-sequence fixture before trait decomposition
- WHEN the same fixture runs through the decomposed traits
- THEN the duplicate denial or replay receipt ref is unchanged or the migration note records the intentional difference.

### Requirement: Consensus conformance binds declared capabilities
r[molten.consensus_engine_traits.conformance] Consensus conformance receipts or tests SHOULD assert that declared engine capabilities match the implemented trait support for descriptor/readback, proposal transitions, reads, snapshots, and recovery.

#### Scenario: Declared capability is implemented
- GIVEN a consensus engine descriptor that declares a proposal capability
- WHEN conformance checks exercise the engine through the decomposed trait surface
- THEN the proposal transition trait is implemented and returns canonical transition evidence
- AND unsupported capabilities still deny explicitly.

### Requirement: Cluster config selects consensus profile
r[molten.consensus.cluster_config_selection] Molten MUST allow cluster configuration to select the control-plane consensus algorithm profile and admitted profile version before group manifest construction. Omitted selection MUST preserve the current Raft production profile default. Selected profiles MUST still pass manifest validation and consensus engine registry admission before runtime construction, and configuration MUST NOT promote experimental, disabled, unknown, or evidence-incomplete engines into production by itself.

#### Scenario: Configured Raft profile starts runtime
- GIVEN cluster config selects the admitted Raft consensus profile and profile version
- WHEN Molten builds the control-plane group manifest from that config
- THEN the manifest records the selected profile and version
- AND runtime construction resolves the matching production-admitted engine through the registry.

#### Scenario: Experimental profile is manifestable but denied for production
- GIVEN cluster config selects an experimental leaderless consensus profile with required manifest refs
- WHEN Molten builds the control-plane group manifest from that config
- THEN the manifest records the selected experimental profile
- AND production runtime construction denies the profile unless separate admission evidence and policy promote it.

#### Scenario: Unknown configured profile is rejected
- GIVEN cluster config names an unknown or misspelled consensus profile
- WHEN Molten validates the config or builds the group manifest
- THEN validation fails before runtime construction
- AND diagnostics identify the unsupported configured profile without falling back to Raft.

### Requirement: System extensions consume consistency through a typed port
r[molten.fabric_consistency.extension_port] Molten MUST expose canonical system-extension operations for consistency-group creation or attachment, proposal, declared read modes, snapshot, recovery, supported membership or configuration transition, health, drain, removal, and bounded status. Unsupported operations MUST deny explicitly. Extension code MUST NOT receive engine-internal replica objects, transport handles, durable-store handles, timers, leader pointers, terms, ballots, or runtime executors.

#### Scenario: Extension proposes a canonical command
- GIVEN a running extension generation is attached to an admitted group and holds proposal authority
- WHEN it submits a canonical command matching the application manifest
- THEN the port returns a normalized commit, denial, retryable, cancelled, or uncertain outcome with engine-specific evidence refs kept opaque.

#### Scenario: Unsupported read mode denies
- GIVEN a group profile supports local-stale and linearizable reads but not lease reads
- WHEN the extension requests a lease read
- THEN the port denies before serving state
- AND it does not silently downgrade or upgrade the read mode.

### Requirement: Consistency groups are isolated and extension-owned
r[molten.fabric_consistency.group_isolation] Molten MUST bind every consistency group to group identity, owning extension and service identity, active service generation, application state-machine manifest, engine algorithm and implementation profiles, membership/config epoch, placement ref, fencing epoch, resource envelope, policy refs, and non-claims. Commands, reads, callbacks, snapshots, or receipts from another group, extension, generation, or inactive epoch MUST NOT authorize mutation or currentness.

#### Scenario: Two extensions use independent groups
- GIVEN two system extensions attach different state machines to separate admitted groups
- WHEN both propose commands
- THEN each group orders and applies only its own canonical command schema and resource envelope.

#### Scenario: Cross-group receipt is rejected
- GIVEN a commit receipt belongs to another group or inactive engine epoch
- WHEN an extension uses it as mutation or read-currentness evidence
- THEN validation denies with a group or epoch mismatch.

### Requirement: Live engines execute over admitted fabric ports
r[molten.fabric_consistency.live_service_ports] Molten MUST run a live consensus engine as a supervised service whose peer traffic, durable log, snapshots, timers, entropy, membership, placement, fencing, resources, cancellation, and lifecycle use admitted fabric ports. The engine MUST NOT use ambient sockets, files, clocks, randomness, membership, or untracked process state as substitutes for those bindings.

#### Scenario: Live replica starts with complete bindings
- GIVEN a replica has compatible admitted transport, durable-state, time, membership, placement, fencing, policy, and resource bindings
- WHEN the supervisor starts it
- THEN it registers its protocol and reconstructs or initializes state under the selected engine and group epochs.

#### Scenario: Missing durable-log binding denies startup
- GIVEN a live profile requires durable log persistence but no compatible binding is admitted
- WHEN runtime construction runs
- THEN startup denies before protocol activation
- AND it does not substitute an in-memory log.

### Requirement: The first live Raft profile demonstrates real quorum behavior
r[molten.fabric_consistency.live_raft] Molten MUST implement the first live Raft service profile with distinct replica processes, extension-neutral canonical command application, admitted peer protocol transport, durable log and snapshots, election timers and entropy, quorum commit, declared reads, recovery, static admitted membership, and bounded status. Unsupported dynamic membership, leadership transfer, lease reads, or other optional capabilities MUST deny until separately implemented and evidenced.

#### Scenario: Majority commits while minority cannot
- GIVEN a live group has distinct admitted replicas and a partition separates a majority from a minority
- WHEN equivalent valid proposals reach both sides
- THEN only the side satisfying the profile's quorum and leadership rules can emit admitted commit evidence
- AND the minority reports unavailable, redirected, retryable, or denied outcomes without fabricating commit.

#### Scenario: Restarted replica catches up
- GIVEN a replica restarts from durable state behind the current committed boundary
- WHEN it reconnects to an admitted quorum
- THEN it catches up through log or snapshot recovery before serving current reads or acknowledging current mutations.

### Requirement: Production admission requires live distributed evidence
r[molten.fabric_consistency.production_admission] Molten MUST deny production admission for an engine implementation profile until accepted evidence demonstrates separate process identity, separate durable namespaces, admitted live transport, quorum formation and loss, elections or equivalent progress, commit, supported read currentness, process crash and restart, durable recovery, snapshot catch-up where supported, stale-epoch fencing, placement and membership checks, bounded resources, and operator recovery within the exact declared environment and failure model. Structurally valid or fabricated receipts, pure transition tests, and same-process replicas are insufficient.

#### Scenario: Complete environment-scoped evidence admits
- GIVEN a live engine profile has passing conformance and distributed failure evidence plus policy and operator approval for a declared environment
- WHEN production admission evaluates the exact implementation identity and profile version
- THEN the registry may mark it production-admitted only for that scope.

#### Scenario: Same-process fixture cannot prove production quorum
- GIVEN an engine fixture models several replicas inside one process and emits structurally valid quorum receipts
- WHEN production admission runs
- THEN it denies live production status
- AND retains the fixture only as model, simulation, or diagnostic evidence.

### Requirement: Consistency evidence remains off protocol hot paths
r[molten.fabric_consistency.evidence_granularity] Molten MUST emit canonical evidence for group admission, implementation and configuration epochs, selected semantic commit boundaries, quorum-backed reads, snapshots, recovery, material failures, fencing changes, and aggregate health. The default production profile MUST NOT require a heavyweight authority receipt for every heartbeat, vote request, append message, replication acknowledgement, timer tick, or local log read.

#### Scenario: Batched commit evidence remains verifiable
- GIVEN an engine replicates many internal protocol messages to establish one or more committed application boundaries
- WHEN its selected evidence profile emits a commit-range or checkpoint receipt
- THEN the receipt binds the group, engine epoch, command or range refs, quorum/currentness evidence, resulting state ref, and non-claims
- AND individual protocol packets need not each have standalone receipts.

#### Scenario: Diagnostic tracing is opt-in
- GIVEN an operator selects a bounded diagnostic profile with detailed protocol tracing
- WHEN the profile is activated
- THEN its additional resource budget and retention are explicit
- AND it does not become the production default.

### Requirement: Consistency service status is bounded and honest
r[molten.fabric_consistency.operator_readback] Molten MUST expose bounded authorized readback for group and owner identity, engine algorithm and implementation profile, production-admission scope, service and engine epochs, local replica role, membership/config ref, placement ref, fencing ref, durable and applied boundaries, supported read modes, health, quorum observation, snapshot/recovery state, resource use, evidence refs, and non-claims. A local observation MUST be labeled local unless supported by admitted quorum or currentness evidence.

#### Scenario: Minority status remains local
- GIVEN a replica is partitioned from quorum
- WHEN an operator reads its status
- THEN the report labels role, log, and peer observations as local or stale
- AND does not claim current leadership, commit, or cluster health without quorum evidence.

### Requirement: Live consistency validation covers success and failure
r[molten.fabric_consistency.final_validation] Molten MUST include shared engine conformance, deterministic simulation, and multi-process live tests covering extension isolation, protocol binding, election, commit, reads, quorum loss, partitions, process crash, durable restart, snapshot catch-up, stale leader and generation fencing, resource exhaustion, cancellation, drain, cleanup, model-profile production denial, evidence granularity, and non-claims.

#### Scenario: Live profile passes its declared fault matrix
- GIVEN distinct processes, endpoints, durable namespaces, and a deterministic fault plan
- WHEN the live profile suite executes
- THEN observed commits, denials, reads, recovery, fencing, status, and offline evidence satisfy the declared engine contract.

#### Scenario: False quorum evidence fails validation
- GIVEN a fixture emits commit or current-read evidence without the required distinct admitted replica acknowledgements
- WHEN offline validation runs
- THEN validation denies with a quorum-evidence diagnostic.

### Requirement: Fast-path hazard models are explicit and model-only
r[molten.consensus.fast_path_model.profile] Molten MUST represent a consensus fast-path hazard model with an explicit profile identity, source-reference cohort, base-engine model identity, crash-fault assumptions, node and proposer bounds, derived majority and superquorum rules, command/conflict profile, view and recovery bounds, invariant set, evidence profile, and non-claims. The profile MUST remain pure-model or deterministic-simulation only and MUST deny live or production engine selection.

#### Scenario: Complete three-replica model is admitted
- GIVEN a bounded three-replica crash-fault profile with a pinned source cohort, compatible base model, derived quorum rules, conflict contract, invariants, and model-only claim profile
- WHEN model preflight runs
- THEN it produces a canonical admitted model plan
- AND reports that the fast-path superquorum contains every replica.

#### Scenario: Model profile cannot select production
- GIVEN a structurally valid fast-path model has no distinct-process live evidence
- WHEN a live or production group attempts to select it
- THEN selection denies before runtime construction
- AND diagnostics preserve the pure-model claim boundary.

### Requirement: Base models declare fast-path ordering prerequisites
r[molten.consensus.fast_path_model.base_prerequisites] A fast-path model MUST bind evidence that the base model preserves proposal order in log and execution order for conflicting commands proposed by one proposer and preserves proposer receive order in proposal order. A model whose buffering can reorder receive and proposal MAY remain compatible only when fast acknowledgement waits for equivalent proposal-order evidence. A model that can reorder conflicting proposals at execution MUST deny transparent fast-path compatibility.

#### Scenario: Ordered proposer model is compatible
- GIVEN a base model appends conflicting commands in proposal order and executes them in log order
- WHEN fast-path compatibility validates its declared proposer contract
- THEN the ordering prerequisite may pass subject to the remaining quorum, conflict, view, and recovery requirements.

#### Scenario: Buffered reorder requires a later acknowledgement boundary
- GIVEN a base proposer may receive command A before command B but buffer and propose B first
- WHEN the acceleration layer can observe only receive order
- THEN transparent receive-time acknowledgement denies
- AND compatibility requires proposal-order evidence or original-path fallback.

#### Scenario: Execution reorder is incompatible
- GIVEN a base model may propose conflicting command A before command B but execute B first
- WHEN compatibility admission runs
- THEN the transparent fast-path profile denies
- AND does not treat model-checking of the base protocol alone as sufficient.

### Requirement: Conflict classification is pure, versioned, and conservative
r[molten.consensus.fast_path_model.conflict_contract] A modeled fast path MUST bind a versioned extension-owned conflict contract to exact command and state-machine schemas. The conflict function MUST be deterministic and side-effect free and MUST report conflict whenever command order can affect application state or either command response. Unknown schemas, aliases, ranges, predicates, preconditions, analysis failures, and unsupported operations MUST conservatively conflict and use the original path.

#### Scenario: Independent keys can use the fast path
- GIVEN two key-value commands address distinct canonical keys and their responses do not depend on shared state
- WHEN the bound conflict contract evaluates them
- THEN it may classify them as non-conflicting for fast-path modeling.

#### Scenario: Unknown dependency falls back safely
- GIVEN a command contains an unsupported range predicate or unresolved alias
- WHEN conflict classification cannot establish independence
- THEN it classifies the command as conflicting
- AND the command remains eligible for the original path rather than being rejected or fast-committed.

### Requirement: Stable-view fast commit requires one view and all proposer promises
r[molten.consensus.fast_path_model.stable_view] A modeled fast commit MUST bind one acceleration view and one matching base-engine view, obtain acknowledgements from the derived same-view fast superquorum, and include a compatible ordering promise from every active original-path proposer in that view. Acknowledgements or promises from different views MUST NOT combine into a fast commit.

#### Scenario: Same-view superquorum commits
- GIVEN a command is conflict-free, both paths are in the same normal view, the fast superquorum acknowledges that view, and every active proposer promises compatible ordering
- WHEN the client evaluates the attempt
- THEN the model may classify the command as fast-committed.

#### Scenario: View-straddled acknowledgements fail
- GIVEN individually valid acknowledgements were issued across two acceleration or base-engine views
- WHEN their union would meet the numeric superquorum size
- THEN the fast commit still fails
- AND the original path remains available for fallback.

### Requirement: Both paths converge on one canonical operation
r[molten.consensus.fast_path_model.fallback_identity] The modeled fast and original paths MUST carry the same canonical command ref, client session and sequence, group, extension generation, application schema, policy/authority/resource cohort, and engine epoch. Fast-path failure MUST fall back to the original path without changing operation identity. Convergence MUST apply and reply to the operation at most once.

#### Scenario: Conflict falls back without changing identity
- GIVEN a fast attempt encounters an in-flight conflicting command
- WHEN the fast superquorum cannot form
- THEN the original path continues with the same canonical operation identity
- AND a later commit applies the operation once.

#### Scenario: Duplicate path completion does not duplicate effects
- GIVEN the client observed a fast commit and the original path later reaches the same command
- WHEN the state machine processes the converged record
- THEN client-session and command identity suppress duplicate application and duplicate authoritative reply.

### Requirement: View changes recover and order prior fast commits first
r[molten.consensus.fast_path_model.view_change_recovery] The modeled acceleration layer MUST track a view independently from the base engine. After a base-engine view change, it MUST pause new fast admission, agree on the last normal view's recoverable fast-command set, carry any previously accepted recovery set forward, commit the recovery set or an explicit no-op recovery marker through the original path, and only then admit commands in the new normal view. Recovered commands MUST precede every conflicting uncommitted command admitted by the new view.

#### Scenario: Leader fails after fast reply
- GIVEN a client received a valid fast reply and the original-path proposer fails before canonical commit
- WHEN a new proposer recovers the last normal view
- THEN the acknowledged command appears in the agreed recovery set
- AND commits through the original path before conflicting new-view commands.

#### Scenario: Empty recovery still creates a boundary
- GIVEN recovery finds no possibly fast-committed command in the last normal view
- WHEN the new proposer completes recovery
- THEN it commits an explicit no-op recovery marker before accepting normal new-view work.

### Requirement: The fault corpus checks fast-path composition invariants
r[molten.consensus.fast_path_model.fault_corpus] Molten MUST provide bounded positive and negative schedules for three-replica and five-replica profiles covering non-conflicting fast commit, conflict fallback, original-only operation, view-straddled acknowledgements, missing proposer promises, leader failure after fast reply, stale conflicting entries, partitions, quorum loss, interrupted and cascading recovery, restart, convergence, and duplicate suppression. The model MUST check recoverability, no conflicting predecessor, committed-order agreement, execution agreement, linearizable conflicting-command order, and at-most-once application.

The authoritative TLA+ source MUST map all six consensus profile invariant names to executable named properties, explicitly expose abstraction assumptions, and preserve finite-model nonclaims. Admission evidence MUST describe the fast-commit boundary, not later acknowledgement state. Properties that are derived projections of another checked property MUST be identified as derived rather than presented as independent evidence. Baseline configurations MUST use the derived majority and superquorum unless they are explicitly marked as a non-derived quorum-intersection exercise; such an exercise MUST state that its quorum sizes differ from the derived rules and why. A model condition the Rust API does not enforce MUST be documented as a model assumption and tracked as a source discrepancy.

#### Scenario: Missing promise
- **GIVEN** the same admitted finite source and configuration are selected for all three semantic checkers with the proposer-promise guard enabled
- **WHEN** the campaign disables only the proposer-promise guard
- **THEN** every semantic checker MUST report `CommittedOrderAgreement` with a causal counterexample trace of more than one state, in which the original engine decides a different command at a fast-committed position.

#### Scenario: Insufficient quorum breaks unique recovery selection
- **GIVEN** a configuration in which `QuorumSize + 2 * SuperQuorumSize <= 2 * N`, so the commands held by `QuorumSize + SuperQuorumSize - N` recovery reports are not unique (three replicas with a two-replica superquorum, or the non-derived four-replica exercise with a two-replica recovery quorum)
- **WHEN** all three semantic checkers run it
- **THEN** each MUST report `CommittedOrderAgreement` with a causal counterexample trace through view-change recovery.

#### Scenario: Stale conflicting predecessor is detected
- GIVEN a new proposer carries an uncommitted conflicting command from an older view ahead of a recovered fast-committed command
- WHEN invariant evaluation examines the candidate execution order
- THEN the run fails with a no-conflicting-predecessor counterexample.

#### Scenario: Three-replica failure preserves only the original path
- GIVEN a three-replica profile loses one replica
- WHEN the remaining majority can run the base protocol but the fast superquorum requires every replica
- THEN the model reports fast-path unavailable and original-path availability separately
- AND does not promote fallback latency to fast-path success.

### Requirement: Model evidence is replayable and bounded
r[molten.consensus.fast_path_model.evidence] Molten MUST emit canonical model profile, source cohort, run, transition trace, fault, recovery, invariant, coverage, first-divergence, minimized-counterexample, and final-state evidence under explicit finite bounds. Exported repro bundles MUST identify the model/runtime inputs needed for deterministic replay and MUST NOT contain live-engine or measured-performance claims.

The pinned TLC and unchanged TLA-ts publication MUST execute the same finite source and configuration. Successful exhaustive runs MUST agree on verdict and state counts. Parse-only success, timeout, exception, missing checker, incomplete search and unsupported operators MUST fail closed. The campaign MUST retain raw output, timing, counts, configuration and counterexample evidence without declaring unexecuted campaigns successful.

#### Scenario: State-count divergence
- **GIVEN** pinned TLC and the unchanged TLA-ts publication have executed the same finite source and configuration to exhaustive completion
- **WHEN** successful exhaustive checker runs disagree on distinct or generated state counts
- **THEN** the parity rail MUST fail and retain both observations for investigation.

#### Scenario: Counterexample replays from canonical inputs
- GIVEN bounded exploration finds a recovery-order violation and minimizes its causal schedule
- WHEN the repro bundle is replayed with the same canonical model inputs
- THEN it reaches the same failure class and first violating boundary.

#### Scenario: Unexplored state space remains visible
- GIVEN configured bounds stop exploration before all eligible alternatives are visited
- WHEN evidence is finalized
- THEN coverage reports the unexplored alternatives
- AND the run cannot claim exhaustive verification.

### Requirement: External reference conformance does not transfer proof
r[molten.consensus.fast_path_model.reference_conformance] Molten SHOULD compare independently expressed named scenarios, assumptions, and invariant outcomes against the pinned Jetpack paper and artifact cohort. Reference conformance MUST record source identity, compared behavior, mismatches, unsupported assumptions, and license posture, and MUST NOT treat external TLA+ success, tests, or benchmarks as proof of Molten code or performance.

#### Scenario: Reference mismatch blocks conformance
- GIVEN a Molten recovery scenario permits new-view work before the recovery marker while the pinned reference requires recovery priority
- WHEN reference conformance runs
- THEN it reports the semantic mismatch
- AND does not issue a passing conformance decision.

### Requirement: Fast-path model claims remain bounded
r[molten.consensus.fast_path_model.nonclaims] Fast-path model evidence MUST state that it does not prove the external artifact, a live Molten base engine, real transport, durability, timing, production linearizability, throughput, latency improvement, Byzantine tolerance, interactive transactions, arbitrary conflict predicates, or release readiness. A stronger profile MUST require its own implementation and environment evidence.

Quint-to-Rust traces and optional Veil checks MUST NOT substitute for TLA+/TLC/TLA-ts acceptance. Missing toolchain/dependency integration or unexecuted evidence MUST remain explicit, and model agreement MUST NOT grant runtime or release authority.

#### Scenario: Benchmark citation cannot admit production
- GIVEN the source cohort reports lower latency in an external geo-distributed benchmark
- WHEN Molten production admission evaluates only model and citation evidence
- THEN admission denies
- AND identifies missing live implementation, environment, failure, and performance evidence.

### Requirement: Fast-path model validation covers success and failure
r[molten.consensus.fast_path_model.validation] Molten MUST include positive and negative tests for profile admission, quorum derivation, conflict classification, stable-view promises, fallback identity, duplicate suppression, view-change recovery, recovery ordering, fault schedules, invariants, deterministic replay, minimization, source-reference conformance, bounded evidence, non-claims, and live/production denial.

The dev-only Quint Driver MUST call transition_recovery for all four recovery variants, evaluate_stable_view for fast admission, and ApplicationLedger::converge for convergence. State MUST compare phase, views, recovery sets and applied commands after every step, including rejected actions. Missing or drifting Quint MUST fail, not skip. A retained deterministic causal fixture MUST cause divergence when the real Rust mixed-view guard is removed in an isolated source copy. No runtime dependency or production guard weakening is permitted.

#### Scenario: Mutated mixed-view guard
- **GIVEN** a retained deterministic causal fixture exercises mixed-view acknowledgement rejection through the real Rust admission transition
- **WHEN** the isolated Rust mutation removes mixed-view acknowledgement rejection
- **THEN** the same deterministic replay MUST reject the divergent admission result and retain its generated trace and replay log.

#### Scenario: Valid bounded model suite passes
- GIVEN admitted three-replica and five-replica profiles and their complete positive and negative fixture cohorts
- WHEN focused validation runs
- THEN expected safe traces pass, expected hazards produce the named counterexamples, and model-only evidence validates offline.

#### Scenario: False non-conflict fixture fails
- GIVEN a fixture deliberately classifies two response-dependent commands as non-conflicting
- WHEN exploration finds an execution that changes state or response order
- THEN the semantic invariant fails
- AND the fixture cannot satisfy conflict-contract or production evidence gates.

### Requirement: Public placement reports preflight actual admitted members

r[molten.consensus.placement_admitted_member_preflight] The public `consensus_placement_report` producer MUST reject more than the existing `MAX_RAFT_MEMBERS = 32` actual admitted members before formatting a per-unrecognized-member diagnostic or cloning members into the report. It MUST retain the existing result/error shape, successful and invalid-ref validation behavior at exactly 32, and duplicate-member behavior for admitted input. The candidate pool remains subject to its existing generic `MAX_RAFT_REFS = 4,096` validation; this change MUST NOT impose the membership cap on candidates.

#### Scenario: Exact admitted member bound remains eligible

- GIVEN 32 canonical admitted members matching 32 placement candidates, sufficient distinct fault domains, and valid policy evidence
- WHEN the public producer evaluates placement
- THEN the decision passes and the report contains those 32 admitted members without extra diagnostics.

#### Scenario: Admitted invalid refs retain validation precedence

- GIVEN exactly 32 admitted members and either a malformed candidate ref or a malformed admitted ref
- WHEN the public producer evaluates placement
- THEN the existing corresponding canonical-ref error is returned, not a count error.

#### Scenario: Admitted duplicate membership remains unchanged

- GIVEN exactly 32 admitted entries including a duplicate candidate ref and otherwise safe placement evidence
- WHEN the public producer evaluates placement
- THEN it retains the existing duplicate-entry report behavior; the new check is cardinality, not uniqueness validation.

#### Scenario: Thirty-third admitted member is denied before expansion

- GIVEN 33 valid admitted refs including one ref not in the candidate pool
- WHEN the public producer evaluates placement
- THEN it returns `consensus placement admitted members count 33 exceeds maximum 32` before formatting unmatched-member diagnostics or cloning report members.

#### Scenario: Thirty-third candidate is not a thirty-third admitted member

- GIVEN 33 valid candidate refs but only 32 actual admitted refs
- WHEN the public producer evaluates placement
- THEN the existing generic candidate-ref validation and successful admitted-member decision remain eligible.

### Requirement: Protocol-aware storage recovery
r[molten.consensus.storage_fault_recovery] Molten MUST reconcile missing or faulty Raft state with protocol facts before it truncates, replaces, or admits that state.

#### Scenario: Quorum establishes an uncommitted entry
- GIVEN a local faulty entry and bounded peer responses for the same term and index
- WHEN a quorum establishes that the entry was not committed
- THEN the pure recovery core can plan its removal or replacement

#### Scenario: Commitment remains unknown
- GIVEN incomplete or conflicting peer responses
- WHEN no quorum establishes committed or uncommitted status
- THEN the recovery core returns a wait decision and preserves the local evidence

#### Scenario: Committed entry is missing
- GIVEN peer evidence that identifies one committed entry
- WHEN recovery plans a repair
- THEN it never plans committed-entry truncation

### Requirement: Storage recovery progress is participant-scoped
r[molten.consensus.storage_fault_recovery_progress] Molten MUST evaluate recovery progress for each affected participant. The result MUST bind the required item, local sufficiency facts, admitted peer set, disruptive faults, observation completeness, and a finite virtual progress horizon. The result MUST be pass, fail, not-evaluated, or incomplete. Molten MUST NOT request remote repair when admitted local durable state is sufficient. It MUST NOT report global unavailability unless complete observations show that every permitted source lacks the exact required item.

#### Scenario: Local durable state is sufficient
- GIVEN an affected participant has admitted local durable state that contains every required item
- WHEN the pure recovery core plans the next action
- THEN it does not request remote repair.

#### Scenario: An admitted peer has the missing committed item
- GIVEN a stable recovery window and one admitted peer with the exact required committed item
- WHEN the affected participant does not repair that item within the declared virtual horizon
- THEN its recovery progress result fails.

#### Scenario: Every permitted source lacks the item
- GIVEN complete observations from every permitted source show that each source lacks the exact required item
- WHEN recovery progress is evaluated
- THEN the result can report bounded global unavailability.

#### Scenario: Peer observation is incomplete
- GIVEN at least one required peer observation or final-drain fact is missing
- WHEN recovery progress is evaluated
- THEN it returns incomplete and does not report pass, failure, or global absence.

### Requirement: Repair admission before voting
r[molten.consensus.repair_admission] A node with repaired, corrupt, or uncertain persistent consensus state MUST NOT vote, lead, or serve durable operations until recovery admission succeeds.

#### Scenario: Local database repair completes
- GIVEN Redb reports a local repair
- WHEN the node restarts
- THEN Molten keeps voting readiness disabled pending protocol recovery

#### Scenario: Recovery admission succeeds
- GIVEN storage reopened, protocol reconciliation completed, and current membership facts match
- WHEN the pure admission core evaluates the observations
- THEN it can admit the node for its permitted role

### Requirement: Storage-fault claim boundary
r[molten.consensus.storage_fault_claim_boundary] Consensus receipts MUST bind exact storage and campaign cohorts and MUST state that local repair, checksums, and passing campaigns do not prove arbitrary cluster safety.

#### Scenario: Receipt omits a required cohort identity
- GIVEN a storage-fault campaign receipt without its candidate, kernel, filesystem, device, or fault-profile identity
- WHEN Molten validates the receipt
- THEN validation fails closed

### Requirement: Consensus storage-fault validation
r[molten.consensus.storage_fault_validation] Molten MUST include positive and negative persistent-node campaigns for corruption, lost stable state, restart, lagging replicas, unavailable peers, and protocol-aware repair.

#### Scenario: Quorum-intersection node loses state
- GIVEN one faulty quorum-intersection node, one unavailable correct node, and one lagging node
- WHEN the persistent-Raft campaign attempts recovery and election
- THEN the oracle rejects unsafe voting, committed-entry loss, or unsupported truncation

### Requirement: Long-running Raft services use rate, concurrency and retention bounds
r[molten.consensus.long_running_service_bounds] Reliability and collaboration Raft services MUST be long-running services. Their peer ingress MUST admit at most a configured number of deliveries per non-zero window and pause polling while that budget is spent; a frame whose payload fails to decode MUST be dropped, counted and logged without ending ingress, while a transport or listener failure MUST end ingress with its error. A public host's connection bound MUST limit simultaneously served connections, not connections over its lifetime. A service MUST stop only on operator stop or teardown, cancellation, a failed replica effect, or an ingress transport failure.

#### Scenario: Ingress budget refills after its window
- GIVEN an ingress pump admits two deliveries per window and three frames are waiting
- WHEN two are delivered
- THEN the pump polls nothing until the window ends
- AND then delivers the third frame.

#### Scenario: Undecodable frame does not stop ingress
- GIVEN a peer sends a frame whose payload does not decode and then a valid frame
- WHEN ingress polls them
- THEN the first is dropped and counted and the second is delivered.

#### Scenario: Connections beyond the bound wait
- GIVEN a host serves at most one connection at a time and one connection is open
- WHEN a second client connects and sends a request
- THEN the second request is served after the first completes and the host keeps serving.

### Requirement: Hosts snapshot at a validated threshold
r[molten.consensus.snapshot_threshold] A replica profile MUST declare a snapshot threshold greater than zero and less than its log-entry bound. When a running voter retains at least that many applied entries above its snapshot, its hosting service MUST issue a snapshot with the application's state ref, persisting the snapshot before the log is compacted. A denied or failed snapshot MUST be reported through the host's failure path and MUST NOT be ignored.

#### Scenario: Writes continue past the log bound
- GIVEN a group whose log holds four entries and whose threshold is two
- WHEN ten writes are proposed and hosts snapshot at the threshold
- THEN every write commits.

#### Scenario: Without snapshots the log bound denies
- GIVEN the same group without snapshots
- WHEN the log is full
- THEN the next proposal is denied.

### Requirement: Duplicate requests are recognized within a deterministic window
r[molten.consensus.bounded_request_dedup] A replica profile MUST declare a duplicate-request window W. After applying index i, a replica MUST retain exactly the request refs committed at indices in (i - W, i], independent of when it snapshotted. A retry MUST be recognized as a duplicate, returning the prior committed index without a new append, only while its original commit is within the last W applied entries; an older retry MUST be treated as a new request. Snapshots MUST carry the window at their boundary, installation MUST restore it, and validation MUST reject a snapshot whose retained refs fall outside (boundary - W, boundary] or share an index.

#### Scenario: Retry within the window
- GIVEN a request committed at index i and the replica has applied fewer than W further entries
- WHEN the request is proposed again
- THEN the leader reports it committed at i and appends nothing.

#### Scenario: Snapshot timing does not change the window
- GIVEN one replica snapshots at every threshold and another never does
- WHEN both have applied the same index
- THEN their retained request refs are identical.

#### Scenario: Malformed window is rejected
- GIVEN an installed snapshot retains a request ref above its boundary or at or below boundary - W
- WHEN a replica installs it
- THEN the installation is rejected.

### Requirement: Raft durable logs compact behind durable snapshots
r[molten.consensus.durable_log_compaction] When its durable namespace declares retention authority and the port is given that authority, a Raft durability port MUST, after persisting and synchronizing a snapshot, write a compaction base holding the hard state and the entries above the snapshot boundary, then retire superseded snapshots, then truncate only records the snapshot covers. Recovery after a crash between any two steps MUST rebuild the newest valid snapshot plus the hard state and entries above it. Recovery MUST accept retained records starting after sequence zero only when a snapshot covers every earlier record, and MUST reject a compacted record stream that does not begin with that snapshot's compaction base. Without retention authority, the port MUST NOT remove records or snapshots, and the namespace limits bound the service.

#### Scenario: Compaction stays within namespace limits
- GIVEN a namespace that holds at most N snapshots and the threshold is t
- WHEN more than N × t writes commit with snapshots
- THEN one snapshot remains and the record count stays below the namespace limit.

#### Scenario: Crash between compaction steps
- GIVEN a crash after the snapshot, the compaction base or snapshot retirement
- WHEN the replica recovers
- THEN its snapshot, log, commit index, retained request refs and term equal the compacted state.

### Requirement: Dive independently corroborates consensus fast-path model parity
r[molten.consensus.fast_path_model.dive_parity] The x86_64 Linux consensus fast-path model parity check MUST run pinned Dive 0.1.0 in addition to the existing TLC and TLA-ts runs, using the same unchanged model and configurations for every configured baseline and mutant. TLC MUST remain authoritative. The campaign MUST preserve the 180 second checker/config and 720 second total limits across all of its sequential checker runs.

#### Scenario: Three exhaustive baseline results agree
- GIVEN each configured finite baseline with its temporal property: three replicas with the derived quorums, and an explicitly non-derived four-replica quorum-intersection exercise (superquorum 3 and recovery quorum 3, where the derived four-replica superquorum is 4)
- WHEN all three pinned checkers run within the agreed limits
- THEN all MUST report success with an empty queue and the same generated and distinct counts
- AND Dive MUST report a completed, exhausted temporal check.

#### Scenario: Three bounded mutant results agree
- GIVEN each configured mutant (missing promise, three-replica insufficient superquorum, four-replica small recovery quorum)
- WHEN the checkers exercise the mutant
- THEN each MUST report `CommittedOrderAgreement` with a causal trace of more than one state
- AND early-stop counts MUST remain observations, not parity assertions.

#### Scenario: Unqualified observations fail closed
- GIVEN archive or version drift, an unknown schema, a refusal, a stop, a malformed or incomplete report, a timeout, or a parity mismatch
- WHEN the campaign evaluates the checker observations
- THEN it MUST fail with the named cause and MUST NOT claim parity.

#### Scenario: Evidence remains finite-model-only
- GIVEN retained campaign evidence
- WHEN a reader inspects the result
- THEN it MUST identify the Dive pin, options and durations and bind the raw checker outputs and reports with BLAKE3
- AND agreement with TLC MUST NOT be presented as proof of Aspen's Rust implementation.

### Requirement: Replicated Raft transitions and reliability workload models execute as no_std kernels
r[molten.consensus.no_std_raft_and_reliability_kernels] Replicated Raft state transitions (`molten-raft-core`), fast-path transitions (`molten-fastpath-core`, if retained), and reliability workload/history/fault-profile models (`molten-reliability-model-core`) MUST live in `#![no_std]` + `alloc` crates with zero Tokio, Iroh, Redb, wall-clock, or `preserves::IOValue` dependencies, invoked by thin shells in `molten`.

#### Scenario: Raft transitions execute deterministically without std
- GIVEN serialized replica state and a sequence of election, replication, read-probe, snapshot, and rejoin events
- WHEN `molten-raft-core` processes the events under `#![no_std]`
- THEN identical inputs MUST emit identical next states and typed effect plans without OS clocks, randomness, or sockets.

#### Scenario: Impure I/O import cannot enter molten-raft-core
- GIVEN an attempt to import `tokio`, `iroh`, `redb`, or `std::time` inside `crates/molten-raft-core`
- WHEN the hermetic `no_std` CI check runs
- THEN compilation MUST fail closed.

### Requirement: Live Raft timer races and role transitions do not terminate healthy replicas
r[molten.consensus.raft_timer_lifecycle_safety] `TokioReplicaPort` MUST cancel the election timer when arming heartbeats and cancel the heartbeat timer when arming elections. Raft transition handling and `Host::serve_bound` MUST treat stale or role-mismatched queued timer events as benign no-ops rather than fatal `Denied` errors.

#### Scenario: Leader survives past prior election timeout
- GIVEN a candidate wins election and transitions to leader
- WHEN a duration exceeding the election timeout elapses or a previously queued `ElectionTimeout` drains from the timer channel
- THEN the leader MUST remain alive and continue serving heartbeats and client operations.

#### Scenario: Follower survives step-down past heartbeat interval
- GIVEN a leader steps down to follower upon observing a higher term
- WHEN a previously armed or queued `HeartbeatTimeout` arrives
- THEN the follower MUST ignore it cleanly without terminating the host.

### Requirement: Raft ReadProbe, AppendEntries reconciliation, commit chunking, and recovery snapshots preserve liveness and monotonicity
r[molten.consensus.raft_replication_and_recovery_liveness] Lagging followers MUST confirm current-term leadership on `ReadProbe` without requiring `last_log_index >= required_index`. `AppendEntries` duplicate `request_ref` validation MUST exclude uncommitted conflicting suffix entries scheduled for truncation. Leader commit advancement MUST chunk within `max_effects_per_step`. Recovery snapshot installation MUST verify boundary term equality before retaining local suffix entries.

#### Scenario: ReadProbe succeeds while one follower lags commit_index
- GIVEN a 3-node cluster where a write committed on nodes A and B while follower C lags by one entry
- WHEN the leader broadcasts `ReadProbe` for a linearizable read
- THEN follower C MUST NOT reject or crash and MUST acknowledge current-term leadership.

#### Scenario: Partitioned follower reconciles retried request_ref
- GIVEN an isolated former leader holds uncommitted `(index 2, term 1, R1)` and the new leader commits `(index 1, term 2, R1)`
- WHEN the partition heals and `AppendEntries` arrives
- THEN the follower MUST truncate the conflicting suffix and accept `(index 1, term 2, R1)` without duplicate-window rejection.

#### Scenario: Large catch-up commit chunks within effect bounds
- GIVEN 128 uncommitted entries become quorum-replicated in one step with `max_effects_per_step = 128`
- WHEN `advance_leader_commit` runs
- THEN commit advancement MUST chunk within the effect budget rather than failing closed permanently.

#### Scenario: Recovery snapshot drops conflicting term suffix
- GIVEN a recovering replica holds uncommitted `(index 2, term 1)` and receives a snapshot at `(last_included_index = 1, last_included_term = 2)`
- WHEN `rejoin::repair::install_snapshot` runs
- THEN it MUST discard the conflicting suffix rather than retaining a term-monotonicity violation.

### Requirement: Reliability service prevents cross-node Teardown/Write replay and enforces fail-stop quarantine
r[molten.consensus.reliability_replay_and_failstop] Local operator operations (`Teardown`) MUST be accepted only when `request.endpoint` matches the local node's endpoint. Signed writes MUST remain replay-protected across leader failover and snapshot compaction. `Host::perform` and `Host::wait` MUST honor fail-stop termination when the replica enters `ReplicaExecutionOutcome::Failed` quarantine.

#### Scenario: Signed Teardown for Node A denies on Node B
- GIVEN a valid signed `Teardown` request addressed to Node A
- WHEN the same signed request is replayed to Node B
- THEN Node B MUST deny the request without shutting down.

#### Scenario: Quarantine failure stops the reliability host
- GIVEN `handle_event` returns `ReplicaExecutionOutcome::Failed` inside `Host::perform`
- WHEN the operation completes
- THEN the host MUST exit fail-stop rather than continuing to serve a stopped replica.

### Requirement: Production Raft has non-tautological CI model checking
r[molten.consensus.production_raft_formal_model] Production replicated Raft (`fabric_consistency::raft`) MUST be backed by a CI-executed formal model covering leader election, log replication, conflicting-suffix truncation, compaction, and `ReadIndex` confirmation without assuming Leader Completeness in `Init`. Fast-path models MUST genuinely model `Quorum` intersection and per-replica state rather than centralized guard tautologies.

#### Scenario: Missing election or truncation safety violates model invariant
- GIVEN a production Raft model mutation that permits committing a previous-term entry directly or truncating committed entries
- WHEN TLC or Quint checks the model
- THEN the model checker MUST emit a counterexample trace and fail CI.

#### Scenario: Fast-path model exercises quorum intersection
- GIVEN competing superquorums and message reordering in `ConsensusFastPath.tla`
- WHEN the model runs with an insufficient quorum size
- THEN the safety invariant MUST fail rather than passing vacuously with an unused `Quorum` constant.

### Requirement: Live service binds only its admitted unicast socket
r[molten.consensus.live_service_unicast_bind] A live coordination service MUST bind a non-test non-loopback peer transport socket only when its operator-signed transport configuration carries a unicast bind admission. That admission MUST equal the configured listener socket and share the client bind IP, and recipe validation MUST deny an unsound admission before any grant is signed. A configuration without one MUST stay loopback-only. Non-claims: LAN-only, with no relay, discovery, port mapping or WAN; no production-readiness claim; no protection against unauthenticated LAN handshake load on the serial accept slot; broadcast covers only 255.255.255.255.

#### Scenario: Mismatched admission denies
- GIVEN a signed admission whose socket differs from the configured listener socket
- WHEN the service opens its transport
- THEN it denies before binding

### Requirement: The live register profile is exact and bounded
r[molten.consensus.live_register_profile] Molten MUST define a versioned live service-registry register profile. It MUST bind group, service, key, initial value, value corpus, generator identity, seed, operation weights, clients, concurrency, operation bounds, consistency model, recovery conditions, and evidence limits. Missing or unbounded required inputs MUST deny execution.

#### Scenario: Complete register profile is admitted
- GIVEN the profile binds one admitted service-registry key and every required finite bound
- WHEN workload admission runs
- THEN it MUST produce a deterministic pre-effect workload plan and profile ref.

#### Scenario: Several keys are supplied
- GIVEN the initial profile names more than one service-registry key
- WHEN workload admission runs
- THEN it MUST reject the profile instead of implying a cross-key model.

### Requirement: The live operation generator is pure and reproducible
r[molten.consensus.live_operation_generator] Molten MUST generate bounded read and write plans from the admitted profile. Equal profile and seed inputs MUST produce equal operation plans and choice records. Generation MUST NOT perform service, network, filesystem, process, clock, random-source, fault, or checker effects.

#### Scenario: Equal generator inputs match
- GIVEN two planners receive the same admitted profile and seed
- WHEN live operation generation runs
- THEN both operation plans and complete choice records MUST match.

#### Scenario: Generated concurrency exceeds the profile
- GIVEN a generated plan exceeds the admitted client or concurrency bound
- WHEN plan validation runs
- THEN it MUST reject the plan before public client effects.

### Requirement: Live operation histories preserve client uncertainty
r[molten.consensus.live_operation_history] Molten MUST map public writes and reads to paired semantic-history events. Logical operation identity MUST survive retries. Attempts MUST have distinct identities. Acknowledged results MUST map to `ok`, definite pre-effect denials to `fail`, and timeout, disconnect, or lost response to `info`.

#### Scenario: Commit precedes lost response
- GIVEN a write commits before its client connection fails
- WHEN the adapter records the client outcome
- THEN it MUST use `info` and preserve the operation identity across retry.

#### Scenario: Transport error becomes definite failure
- GIVEN the adapter cannot prove that a transport error occurred before service admission
- WHEN it maps the outcome
- THEN it MUST NOT classify the operation as `fail`.

### Requirement: The live adapter uses public coordination paths
r[molten.consensus.live_public_adapter] The product adapter MUST perform setup, writes, reads, recovery, final reads, and teardown through admitted public coordination and node-service endpoints. It MUST NOT read consensus internals, replica storage, process memory, or private receipts to decide model outcomes.

#### Scenario: Write uses public coordination request
- GIVEN an admitted service-registry update request
- WHEN the live adapter invokes the write
- THEN it MUST use the public control-plane path and record only the client-visible result in semantic history.

#### Scenario: Adapter checks a replica log
- GIVEN an adapter uses a local replica log to decide that a public read is current
- WHEN black-box adapter conformance runs
- THEN it MUST reject the adapter for live semantic evidence.

### Requirement: The initial live fault profile is bounded
r[molten.consensus.live_fault_profile] Molten MUST declare a no-fault control and bounded process-restart, temporary-partition, heal, and recovery profiles. Clock, durability, Byzantine, queue, lock, and transaction faults or models MUST remain unsupported until separate admitted profiles define their semantics.

#### Scenario: Temporary partition heals
- GIVEN a profile declares exact partition sides, effect observations, heal conditions, and recovery bounds
- WHEN the live fault profile runs
- THEN its evidence MUST retain selected, applied, observed, healed, and recovery facts.

#### Scenario: Durability fault is requested
- GIVEN the initial profile requests unflushed-write loss
- WHEN Molten workload admission runs
- THEN it MUST reject the unsupported profile without claiming durability coverage.

### Requirement: Live recovery requires final public reads
r[molten.consensus.live_recovery] After disruptive faults heal, Molten MUST require declared service readiness and stable membership facts. The adapter MUST then read the selected key through every admitted public endpoint. Missing, conflicting, or over-bound observations MUST block a valid verdict.

#### Scenario: Replicas converge after heal
- GIVEN every endpoint becomes ready after a temporary partition
- WHEN final public reads run
- THEN every read MUST enter the semantic history for model evaluation.

#### Scenario: One endpoint remains unavailable
- GIVEN one admitted endpoint cannot complete its required final read
- WHEN the recovery bound expires
- THEN the result MUST report incomplete recovery and MUST NOT report valid linearizability.

### Requirement: Live register histories receive bounded linearizability verdicts
r[molten.consensus.live_linearizability] Molten MUST evaluate complete admitted live histories with the pinned register model and checker. It MUST retain `valid`, `invalid`, or `unknown` without promotion. A reference-checker disagreement MUST block promotion and preserve both reports.

#### Scenario: Stale public read violates the model
- GIVEN a complete history contains a read that cannot appear in any legal real-time register order
- WHEN linearizability evaluation runs
- THEN it MUST retain an invalid verdict and bounded witness.

#### Scenario: Checker search is incomplete
- GIVEN the checker exhausts an admitted search bound
- WHEN Molten classifies the result
- THEN it MUST retain `unknown` and MUST NOT report a valid service history.

### Requirement: Committed transitions expose a chain observation
r[molten.consensus.chaoscontrol_chain_observation] Molten MUST bind a canonical initial-state ref and project bounded chain observations from committed application transitions. Each observation MUST bind group, replica, command index, operation, command, prior digest, next digest, state ref, and lifecycle generation. Projection MUST use the exact admitted ChaosControl hash contract. Accepted conformance MUST use lossless observation mode and bounded dropped-event accounting.

#### Scenario: Replicas apply the same command
- GIVEN two admitted replicas have the same prior digest and commit the same canonical command at the same index
- WHEN each projects its chain observation
- THEN both next digests match and each observation retains its own replica and state refs.

#### Scenario: Observation bypasses committed apply
- GIVEN a test adapter fabricates a chain digest without invoking the committed Molten application path
- WHEN observer-path conformance runs
- THEN the observation is rejected and cannot support external conformance evidence.

#### Scenario: Lossless observer drops a transition
- GIVEN the conformance profile requires lossless observations and dropped-event accounting reports a gap
- WHEN observer-path conformance runs
- THEN external conformance is blocked as an observer failure
- AND the gap is not relabeled as a consensus-safety violation.

### Requirement: Logical operation identity survives uncertain outcomes
r[molten.consensus.chaoscontrol_operation_identity] Molten MUST preserve the client-session and sequence identity of one logical command across acknowledgement, definite rejection, timeout, disconnect, retry, and recovery. Timeout or disconnect MUST remain an indefinite execution outcome until committed history resolves it.

#### Scenario: Lost acknowledgement follows commit
- GIVEN a command commits before the client connection fails
- WHEN the client records an indefinite result and retries
- THEN the retry keeps the same logical operation identity
- AND committed application occurs at most once.

#### Scenario: Retry changes sequence identity
- GIVEN a client retries one logical operation with a different session or sequence identity
- WHEN workload admission evaluates the trace
- THEN it rejects the trace as an invalid idempotency input.

### Requirement: The KVM fault profile is explicit and bounded
r[molten.consensus.chaoscontrol_fault_profile] Molten MUST declare a no-fault control and finite supported fault profiles for external consensus campaigns. The initial profiles MAY cover message loss, reorder, partition, quorum loss, node crash, restart, and snapshot catch-up. Unsupported disk, clock, or Byzantine faults MUST remain explicit.

#### Scenario: Supported partition profile runs
- GIVEN a profile declares a temporary partition, recovery condition, finite bounds, and expected observation path
- WHEN the external campaign runs
- THEN its receipt identifies selected, applied, and observed fault outcomes plus the recovery boundary.

#### Scenario: Unsupported fault is requested
- GIVEN a profile requests Byzantine behavior or an undefined durability fault
- WHEN Molten or ChaosControl preflight evaluates the profile
- THEN execution denies or records unsupported
- AND no receipt claims that the fault affected consensus.

### Requirement: Chain safety remains continuous
r[molten.consensus.chaoscontrol_safety] Molten MUST require equal chain digests and canonical application-state refs for every shared command index. It MUST also require stable prior observations, monotonic commit, apply-once operation identity, and deterministic recovered state refs.

#### Scenario: Digests diverge at one index
- GIVEN two replicas report different chain digests at the same command index
- WHEN later observations match at a higher index
- THEN the original safety violation remains failed.

#### Scenario: Restart preserves committed state
- GIVEN a replica restarts from an admitted snapshot and log suffix
- WHEN it catches up to an observed command index
- THEN its chain digest and application state ref match the other correct replicas at that index.

### Requirement: External liveness is conditional
r[molten.consensus.chaoscontrol_liveness] Molten MUST evaluate external progress only after a declared stable quorum, inactive disruptive faults, admitted lifecycle state, and named virtual progress horizon. Quorum-loss intervals MUST NOT become unconditional liveness failures.

#### Scenario: Stable quorum resumes progress
- GIVEN a temporary partition heals and an admitted quorum becomes ready
- WHEN a valid command commits within the named virtual progress horizon
- THEN the bounded liveness condition passes.

#### Scenario: Majority remains unavailable
- GIVEN the active fault profile still denies majority communication
- WHEN no command commits
- THEN the result records expected unavailability for that interval
- AND it does not report a chain-safety failure.

### Requirement: Coordination control documents are published atomically and read tolerantly
r[molten.consensus.coordination_stop_publication] The coordination service's control documents in its state root (the operator stop request, the host's active state and its endpoint descriptor) MUST be published by atomic replacement, so that a concurrent reader observes either the previous or the new complete document and never a truncated or partly written one. The serving host's stop-request poll MUST treat a request that does not parse as no request for that poll instead of failing, MUST honor a complete request only when it names the host's own process instance under the current grant, and MUST report a request that stays unparseable for a bounded number of consecutive polls.

#### Scenario: A reader holding the previous document keeps it whole
- GIVEN a stop request published in the state root and a reader that opened it
- WHEN the request is replaced
- THEN the reader reads the whole previous request, and the leaf holds the whole new one.

#### Scenario: A torn stop request does not stop or fail the host
- GIVEN a host polling for a stop request
- WHEN it finds the request empty or partly written, and then complete for its own instance
- THEN the torn polls report no request without an error, and the complete request stops the host.

#### Scenario: Another instance's request is ignored
- GIVEN a complete stop request for an earlier process instance under the same grant
- WHEN the current host polls
- THEN it keeps serving.

#### Scenario: A request that stays unparseable is reported
- GIVEN a stop request that does not parse
- WHEN the host polls it for the bounded number of consecutive polls
- THEN the last poll fails with the parse error, and an absent request in between starts the count again.

### Requirement: A stopped peer costs a live Raft send round at most its dial bound
r[molten.consensus.raft_unreachable_peer_send_bound] The live Raft Iroh transport MUST bind its local client endpoint before dialling, and MUST bound each send's dial (connect and handshake, excluding the local bind) by a dial bound derived from the admitted transport timeout and below it. Each peer's part of a send round MUST stay within the whole transport timeout. A peer that does not complete its dial within the dial bound MUST fail that send as a tolerated transport failure, recorded in effect order, without holding the round longer. A connected peer's exchange MUST keep the whole transport timeout. A peer whose dials failed twice in a row MUST NOT be dialled again until a declared redial interval has passed; its sends meanwhile fail as tolerated transport failures. Once the interval has passed, the peer MUST be dialled again. A single failed dial MUST NOT skip a peer, a completed dial MUST reset its count, and a local bind failure MUST NOT count against any peer. Reliability admission MUST deny a configuration whose redial interval plus dial bound plus heartbeat period reaches the minimum election timeout.

#### Scenario: A peer that never completes its dial ends the round at the dial bound
- GIVEN a leader whose heartbeat addresses a peer that never completes its dial and a live peer
- WHEN the executor runs the heartbeat's send round
- THEN the live peer's dial starts with the round, the round ends at the dial bound, before the transport timeout, the stopped peer's send is the one tolerated transport failure, and the live peer's send is delivered and observed.

#### Scenario: A connected peer with a slow large exchange is not cut
- GIVEN a round in which one peer dials at once but takes longer than the dial bound and less than the transport timeout to exchange
- WHEN the round runs
- THEN both sends are delivered and the slow peer is dialled again on the next round.

#### Scenario: Only two failed dials in a row skip a peer
- GIVEN a peer whose dial fails once, then completes, then fails twice in a row
- WHEN a round runs after each of those dials
- THEN every one of those rounds dials the peer, and only the round after the second consecutive failure skips it without a dial.

#### Scenario: A skipped peer is dialled again once its redial interval ends and recovers
- GIVEN a peer skipped after two failed dials
- WHEN rounds run just before its redial interval ends, and then after it, once the peer answers again
- THEN the round just before still skips it, and the later rounds dial and deliver to it.

#### Scenario: A local bind failure skips no peer
- GIVEN a peer with one failed dial and a client endpoint whose local bind then fails for two rounds
- WHEN those rounds run and the bind then succeeds
- THEN the two rounds fail their sends without dialling, and the next round dials and delivers to both peers.

#### Scenario: Admission bounds a skipped follower's silence
- GIVEN the recipe's configuration with a 10-tick transport timeout and a 20-tick election minimum
- WHEN its heartbeat is 7 ticks, and when it is 8 ticks
- THEN admission accepts the first (19.5 ticks of silence) and denies the second as `redial-not-below-election-timeout`.

### Requirement: Only the snapshot catch-up restart may declare a whole-fault-phase heal deadline
r[molten.consensus.live_catch_up_heal_deadline] The live fault profile MUST identify the snapshot catch-up run on its process-restart mechanism (`snapshot_catch_up`), so that campaign admission, intake and evidence import all see the same identity. Fault admission MUST admit a catch-up restart's heal deadline up to `MAX_CATCH_UP_HEAL_DEADLINE_MS` (3,600,000 ms, the register profile's recovery-timeout cap). It MUST keep every other process restart's heal deadline within the generic 120,000 ms bound, and the catch-up restart's hold (`down_ms`) and recovery, stable-membership and final-read bounds within that same bound. Only a process restart MAY carry the catch-up mark. Campaign admission, the campaign driver and evidence import MUST admit a catch-up restart only over a plan with more fault-phase writes than the 2,048-entry snapshot threshold; import MUST deny any other as `Fault`. Evidence import MUST accept a catch-up disruption within its declared heal deadline and MUST deny one beyond it as `Fault`. The Nickel contracts MUST state the same cap, MUST refuse the mark or the catch-up deadline on a plain restart, and the cohort's catch-up selection MUST declare the catch-up deadline.

#### Scenario: A catch-up member down for the whole fault phase imports
- GIVEN a catch-up restart declaring a 3,600,000 ms heal deadline whose member stayed down for 620 s
- WHEN offline import runs
- THEN it imports as `bounded-valid`.

#### Scenario: The catch-up deadline is not a general restart deadline
- GIVEN a plain process restart declaring a heal deadline above 120,000 ms, or carrying the catch-up mark in Nickel
- WHEN fault admission, campaign admission, the Nickel contract or import runs
- THEN it is refused, and import denies it as `Fault`.

#### Scenario: Catch-up bounds stay bounded
- GIVEN a catch-up restart declaring a heal deadline above the cap, an observed disruption beyond its declared deadline, a hold or a recovery deadline above 120,000 ms, or a plan with no more fault-phase writes than the snapshot threshold
- WHEN fault admission, campaign admission or import runs
- THEN it is refused, and import denies it as `Fault`.

### Requirement: Unchallenged probes report the observed leader
r[molten.consensus.reliability_probe_leader] A reliability host MUST answer an unchallenged public probe with its current Raft term and, once it observes one, the leader it observes. A challenged probe MUST carry neither. Both answers are advisory and unsigned and MUST NOT be taken as evidence. A response without the leader MUST still parse.

#### Scenario: Only an unchallenged probe carries the leader
- GIVEN a host that observes a leader
- WHEN it answers an unchallenged and a challenged probe
- THEN only the unchallenged answer names the term and the leader.

#### Scenario: Earlier responses still parse
- GIVEN a response serialized without the leader
- WHEN a client parses it
- THEN it parses with no leader, and a response with the leader round-trips.

### Requirement: Forwards that send nothing are pre-effect denials
r[molten.consensus.reliability_pre_effect_routing] A reliability host that is not the leader MUST answer a public operation it cannot forward, because it observes no admitted leader, records itself as leader, or cannot open a connection to the leader it observes, as a definite pre-effect denial (`fail` with `pre_effect_denial`), with the diagnostic `leader-not-observed`, `leader-not-current` or `leader-unreachable`. A forward lost after its connection opened MUST stay uncertain. Replay checks MUST NOT count such a routing denial as a judged replay.

#### Scenario: A follower without a leader denies before any effect
- GIVEN a follower that observes no leader, an unadmitted leader, or itself as leader
- WHEN a signed write arrives
- THEN it answers `fail` with `pre_effect_denial`, which the client accepts as a conformant denial.

#### Scenario: A forward to a dead leader denies before any effect
- GIVEN a follower that still observes a leader whose endpoint refuses connections
- WHEN it forwards an operation
- THEN it answers `fail` with `pre_effect_denial` and `leader-unreachable`, while a forward lost after its connection opened answers `info`.

### Requirement: Pending reads are probed again until they complete
r[molten.consensus.raft_pending_read_reprobe] A Raft leader MUST send the `ReadProbe` of each pending current-term linearizable read again on every heartbeat, to each voter that has not acknowledged it, within the step's admitted effect bound, until the read completes or the term ends. A probe or acknowledgement lost to a partition MUST NOT keep a read pending once a quorum is reachable again.

#### Scenario: A read whose probes were lost completes once a follower answers
- GIVEN a leader whose pending read's probes reached no follower
- WHEN a heartbeat fires and a follower acknowledges the repeated probe
- THEN the read completes as current, and a new read under its request ref starts instead of being refused.

#### Scenario: Re-probes stay within the effect bound and skip voters that acknowledged
- GIVEN a three-voter leader at the minimum effect bound with three pending reads, and a five-voter leader with a read one voter acknowledged
- WHEN each heartbeat fires
- THEN the first heartbeat's probes fill exactly the effects its appends and timer leave, in request-ref order, and the second's go only to the voters that have not acknowledged.

#### Scenario: The leader survives a majority stop
- GIVEN a three-member cohort whose leader stayed up while both followers stopped
- WHEN the followers restart and rejoin its term
- THEN every member becomes quorum-ready again.

### Requirement: Each recovery reads under fresh request refs
r[molten.consensus.reliability_recovery_read_refs] A reliability host MUST take the quorum-read samples of each recovery under request refs that no earlier recovery of that host process used, so that an earlier recovery's read still pending at the leader cannot refuse a later recovery and a late acknowledgement for it cannot count toward one.

#### Scenario: A surviving leader recovers after its followers restart
- GIVEN a three-host cohort whose leader answered a recovery as uncertain while both followers were down
- WHEN the followers restart and rejoin the leader's term
- THEN a later recovery through the leader answers ready, in the term the leader led before the outage.

#### Scenario: Recovery rounds and samples never share a ref
- GIVEN three recovery rounds of three samples each
- WHEN the host derives each sample's request ref
- THEN all nine refs differ.

### Requirement: A leader without quorum contact refuses reads it cannot complete and still appends every proposal
r[molten.consensus.raft_leader_quorum_contact] A Raft leader MUST record, in its own heartbeats, when each peer last acknowledged its term (the votes that elected it and every current-term append, read or snapshot response). While, counting itself, no quorum of voters acknowledged within one minimum election timeout rounded up to whole heartbeats, the leader is cut off and MUST refuse every new linearizable read as retryable before recording a pending read or sending a probe. A cut-off leader MUST still append every proposal it would otherwise accept at its next log index: the consensus fast path assigns a command its log position before proposing it, so a refused proposal would hand that position to a later command. The leader MUST keep its role, term, heartbeats and pending-read re-probes, and the first acknowledgements that again form a quorum MUST restore service. A leader that a quorum keeps acknowledging MUST serve as before.

#### Scenario: A leader no quorum acknowledged for an election timeout refuses reads
- GIVEN a three- or five-voter leader that committed its no-op, after which its peers stopped answering
- WHEN one election timeout of heartbeats has passed, and then one heartbeat more
- THEN a linearizable read starts at the first point, and at the second it is refused as retryable with no other effect, in the same term and role.

#### Scenario: A cut-off leader still appends a proposal at its next index
- GIVEN a cut-off three- or five-voter leader
- WHEN a proposal reaches it
- THEN it appends the proposal at its next log index.

#### Scenario: A leader a quorum keeps acknowledging is unaffected
- GIVEN a leader exactly a quorum answers on every heartbeat, through three election timeouts
- WHEN a client proposes and reads
- THEN the proposal is appended and the read completes as current.

#### Scenario: Reads refused during an outage do not delay reads after it
- GIVEN a leader that lost contact with a read pending and then refused more reads than the pending-read bound
- WHEN its followers answer its next heartbeat
- THEN contact returns, the earlier read completes, and a new read completes on its first probes.

### Requirement: A reliability host fails fast at a leader without quorum contact
r[molten.consensus.reliability_leader_quorum_fail_fast] A reliability host whose replica leads cut off from a quorum MUST refuse every public write, read and setup that needs the replica after the write fence has judged a signed write and before any replica effect, with the definite, retryable diagnostic `leader-without-quorum-contact`; writes are refused here and never proposed. A recovery's quorum-read samples MUST be refused the same way, so the recovery answers uncertain (`recovery-quorum-currentness-unavailable`) at once. An operation already awaiting the replica when the leader loses contact MUST be answered at once: a write as uncertain, because its entry may still commit, and a read as a failure, because it changes no state and was not answered.

#### Scenario: A leader left alone by a majority stop answers every operation promptly
- GIVEN a three-host cohort whose leader stayed up while both followers stopped, held for six minimum election timeouts under four concurrent clients
- WHEN the clients write and read through the leader
- THEN no operation waits more than half its deadline once the leader noticed, only writes accepted before it noticed are uncertain, and every operation sent once it noticed is refused with `leader-without-quorum-contact`.

#### Scenario: The leader serves again once its followers return
- GIVEN that cohort after the outage
- WHEN both followers restart
- THEN recovery and a linearizable read answer within the recovery bound; when each restarted follower hears the leader before its election timer fires, the leader serves them in the term it led before the outage.

### Requirement: Live Raft admits exactly three or five static voters per profile
r[molten.consensus.live_raft_static_voter_counts] Each live replicated Raft engine profile MUST bind one static voter count: `live-raft-static-v1` binds three voters and `live-raft-static-5-v1` binds five. Elections, commit, linearizable reads and repair admission MUST use the strict-majority quorum of the admitted voter set. Start admission MUST deny a membership whose size differs from its profile's count, and every step MUST deny a state whose voter set holds neither count. The shell MUST deny any other implementation profile, and a peer message from a group bound to the other profile MUST be denied as a substituted group binding. The three-voter profile's behaviour, its descriptor and decision receipt, the default engine registry, and every frozen fixture MUST stay byte-identical. The five-voter engine MUST have its own `policy-gated-denied-production` descriptor outside the default engine registry. The shell MUST decide its production admission with no policy and no approval, and every start or recovery plan MUST carry the decision of its own voter count. Recipes, live cohorts and reliability hosts MUST admit three or five members only.

#### Scenario: Quorums are strict majorities for both counts
- GIVEN a three- or five-voter group
- WHEN every subset of peers grants its vote, acknowledges an append, or acknowledges a read probe, in any order and with duplicates
- THEN the candidate leads, the leader commits, or the read completes exactly when the distinct acknowledgers plus the leader reach the majority quorum
- AND any two quorums of the same count intersect.

#### Scenario: Unadmitted and mixed voter counts are denied
- GIVEN a membership of four or six voters, five voters under the three-voter profile, or three voters under the five-voter profile
- WHEN the kernel, the shell, the recipe, the cohort or the reliability host admits it
- THEN admission denies and names the required count
- AND an unregistered implementation profile is denied.

#### Scenario: Five distinct processes tolerate two failures and stop at three
- GIVEN five distinct replica processes of the five-voter profile on the loopback transport
- WHEN node A is elected and commits, two voters crash and node A proposes again, then a third voter crashes and node A proposes once more
- THEN the second request commits with a quorum of the three survivors
- AND the third request is logged but not committed
- AND after every process crashes and restarts from its own durable store, the group re-elects, keeps the committed prefix, and commits a new request on every voter.

#### Scenario: The five-voter engine is never production-admitted here
- GIVEN the five-voter descriptor and the shell's five-voter decision
- WHEN a start plan is made, or a three-voter policy and approval are presented for the five-voter descriptor
- THEN the decision denies
- AND the plan carries its own denial receipt, distinct from the three-voter receipt, and the default engine registry does not list the five-voter engine.

#### Scenario: The formal model checks five voters
- GIVEN the production Raft TLC campaign
- WHEN it runs the five-server baseline with a quorum of three and the five-server mutant with a quorum of two
- THEN the baseline exhausts its bounded state space without a violation
- AND the mutant violates `ElectionSafety` with a causal trace.

### Requirement: An election timeout starts a pre-vote round, and only a quorum of pre-votes starts an election
r[molten.consensus.raft_pre_vote] When the election timer of a running Raft voter that is not recovering fires, the voter MUST NOT change its term or vote. It MUST instead open a pre-vote round for the term after its current one and send every other voter a `PreVote` carrying that term, its last log index and term, and the round's ref, in the same envelope, admission and transport authentication as every other Raft message. A voter that receives a `PreVote` MUST answer with a `PreVoteResponse` echoing the term and round ref, and answering MUST change none of its state: no recipient adopts a pre-vote's term. A voter MUST grant a pre-vote only if it could vote in that term as a `RequestVote` judges it (it is not recovering, any vote fence has passed, the term is not below its current term, and in its current term it has voted for no candidate or for the pre-candidate), the pre-candidate's log is at least as up to date as its own, and it holds no fresh leader other than the pre-candidate (`molten.consensus.raft_leader_stickiness`). Only grants of the open round, the pre-candidate's own included, that reach a quorum MAY start the real election, which raises the term by one, votes for the pre-candidate, persists both before any `RequestVote` leaves, and sends `RequestVote` to every voter. A refused or unanswered round MUST leave term, vote, log and commit unchanged, and the next election timeout opens a new round. A response whose term or round ref does not name the open round, or that arrives after the round closed (the real election started, the replica heard from a current-term leader, or its term changed), MUST be ignored. A member built before pre-vote refuses both new records, so a mixed cohort fails closed: an older member never answers a pre-vote, and a newer one never starts an election without a quorum of them.

#### Scenario: A failed pre-vote round persists nothing
- GIVEN a three- or five-voter group whose leader every other voter still hears
- WHEN a follower's election timer fires and every other voter refuses its pre-vote
- THEN the follower's term and vote are unchanged, no step planned a write, and its next timeout opens another round in the same term.

#### Scenario: A quorum of pre-votes starts the real election
- GIVEN a three- or five-voter group whose other followers' leader contact lapsed
- WHEN a follower's grants, its own included, reach a quorum
- THEN the grant that completes the quorum persists the next term and a vote for itself first and sends `RequestVote` for that term to every peer; a grant short of the quorum plans nothing, and a grant after the election started changes nothing.

#### Scenario: Stale pre-vote responses are ignored
- GIVEN a pre-candidate with a granted response in hand
- WHEN the response reaches it after a later round opened, with a term that is not the round's, or after a current-term leader closed the round
- THEN the pre-candidate changes nothing and plans nothing.

#### Scenario: A pre-vote never changes persistent state
- GIVEN bounded drawn schedules of timeouts, lapses, heartbeats, proposals, reads and pre-votes delivered, reordered, duplicated or dropped in three- and five-voter groups
- WHEN a timeout, lapse, `PreVote` or `PreVoteResponse` is applied
- THEN term, vote, log, commit and snapshot are unchanged and no write is planned, except for the grant that completes a quorum, which starts the election in the next term with a vote for itself; answering a `PreVote` changes no state at all.

#### Scenario: A pre-vote from a less up-to-date log is refused
- GIVEN a voter whose log is ahead of a pre-candidate's and whose leader contact lapsed
- WHEN the pre-candidate's pre-vote reaches it
- THEN it refuses.

#### Scenario: A recovering participant refuses every pre-vote
- GIVEN a participant whose rejoin is still recovering
- WHEN a pre-vote reaches it
- THEN it refuses without changing state.

#### Scenario: A pre-vote for a term the voter cannot vote in is refused
- GIVEN a voter whose current term is above the pre-vote's term, or equals it with a vote for another candidate
- WHEN the pre-vote reaches it
- THEN it refuses without changing state; a voter at that term whose vote is free or already the pre-candidate's, or a voter at an earlier term whatever its vote there, grants it.

### Requirement: A voter that hears a current leader refuses pre-votes
r[molten.consensus.raft_leader_stickiness] A voter MUST refuse a pre-vote while it holds a fresh leader other than the pre-candidate. A follower holds one from the moment a current-term `AppendEntries`, `ReadProbe` or `InstallSnapshot` from its leader reaches it until its election timer next fires, its term changes, it grants a vote, it restarts, or its shell reports that the minimum election timeout passed without leader contact (`ReplicaEvent::LeaderContactLapsed`). The shell arms every election timer for at least the profile's minimum election timeout, so a voter grants a pre-vote only if it has not heard from a current leader within that timeout. A leader holds itself while it has quorum contact (the leader quorum contact requirement, `molten.consensus.raft_leader_quorum_contact`); a leader cut off from a quorum judges a pre-vote on the log alone and keeps its role and term until a real election's higher term reaches it. A candidate holds none. While a quorum of voters, the leader included, keeps hearing a leader that holds quorum contact, no other member's timeout, restart or rejoin can raise the term.

#### Scenario: A pre-vote is refused while the leader is fresh and granted after the election timeout
- GIVEN a three- or five-voter group whose leader committed its no-op and whose followers heard its heartbeat
- WHEN one follower's election timer fires and its pre-vote reaches the leader and the other followers
- THEN all refuse; a follower whose own timer then fired, or whose leader contact lapsed, grants it, without changing its state.

#### Scenario: A cut-off leader judges a pre-vote on the log alone
- GIVEN a three- or five-voter leader that refused a pre-vote while it held quorum contact
- WHEN one election timeout of heartbeats passes with no acknowledgement and the pre-vote reaches it again
- THEN it grants and stays leader in its term.

#### Scenario: A follower restarting while the leader keeps its quorum raises no term
- GIVEN a three-host reliability cohort whose leader commits with one slow follower, and a third member whose election timer fires before each of the leader's heartbeats
- WHEN the third member joins, runs for a dozen of its election timeouts, stops, restarts and runs again
- THEN every member reports the leader's original term and the leader commits a write fenced to it.

#### Scenario: A lone timeout in the fast-path simulation raises no term
- GIVEN the executed fast-path world with three replicas after `node-0` leads view 1
- WHEN `node-1` times out while `node-2` still hears `node-0`
- THEN `node-2` refuses the pre-vote, no frame of term 2 other than the pre-vote's is delivered, and no fast decision leaves view 1.

#### Scenario: The model keeps a rejoining member from raising the term
- GIVEN `AspenRaft.tla`'s rejoin scenario with three and with five voters, where a leader holding quorum contact is heard by every other member and one member restarts, times out and opens pre-vote rounds at will
- WHEN TLC exhausts the bounded graph
- THEN `RejoinKeepsTerm` and every Raft safety invariant hold, and the same scenario fails `RejoinKeepsTerm` when pre-votes are granted without stickiness or a timeout starts the election at once.
