# Fabric Simulation Specification

## Purpose

Defines the `fabric-simulation` capability.

## Requirements

### Requirement: Simulated worlds are canonical and bounded
r[molten.fabric_simulation.world_manifest] Molten MUST define a canonical simulated-world manifest binding node descriptors, system-extension artifacts and generations, configuration and schemas, fabric-port profiles, initial durable state, membership views, placement and consistency profiles, authority and policy refs, resource envelopes, workload, scheduler and entropy inputs, fault plan, invariants, exploration bounds, runtime identity, evidence profile, and non-claims. Missing behavior-affecting inputs, incompatible profiles, unknown faults, or unbounded exploration MUST deny an evidence-bearing run.

#### Scenario: Complete world is admitted
- GIVEN a world manifest closes every extension and port dependency and declares finite scheduler, time, resource, workload, fault, and trace bounds
- WHEN simulation preflight runs
- THEN it produces a canonical world ref and admitted run plan.

#### Scenario: Ambient dependency denies deterministic admission
- GIVEN an extension or adapter would read undeclared filesystem, environment, network, wall-clock, entropy, process, or scheduler state
- WHEN deterministic preflight or execution detects the access
- THEN the run denies or fails with an ambient-input diagnostic
- AND cannot satisfy deterministic evidence gates.

### Requirement: Simulation runs the same extension core
r[molten.fabric_simulation.same_core] Molten MUST run the same system-extension artifact identity, manifest, callback dispatcher, pure protocol and state-transition core, application state-machine code, schemas, and canonical port command/event types in deterministic simulation and live execution. Simulation-specific replacement MUST be limited to admitted shell adapters and top-level scheduling. A mock-only reimplementation or fabricated callback receipt MUST NOT satisfy same-core conformance.

#### Scenario: Extension identity matches across profiles
- GIVEN one extension artifact is admitted for deterministic simulation and a live profile
- WHEN each composition loads it
- THEN the extension core, manifest, callback groups, schemas, and port-contract refs have the same canonical identities apart from declared shell bindings.

#### Scenario: Mock service fails same-core check
- GIVEN a test double directly implements expected service outputs without invoking the admitted extension callbacks and core
- WHEN same-core conformance runs
- THEN it fails even if output fixtures happen to match.

### Requirement: Every effect uses a substitutable fabric port
r[molten.fabric_simulation.port_substitution] Molten MUST provide deterministic adapters for the transport, durable-state, time, entropy, scheduler, membership, placement, consistency, process-lifecycle, supervision, resource, policy, and authority operations required by an admitted simulated world. Adapters MUST preserve their canonical live-port commands, events, transitions, bounds, failure classes, generation fencing, and non-claims. They MUST NOT mutate extension semantic state invisibly.

#### Scenario: Protocol core changes no code for simulation
- GIVEN an extension uses admitted transport, durable-state, and timer ports
- WHEN it runs in simulation
- THEN the same core submits and receives the same canonical command and event types through simulated bindings.

#### Scenario: Missing adapter denies world activation
- GIVEN an extension requires a port for which the world has no compatible deterministic adapter
- WHEN activation resolves bindings
- THEN activation denies instead of bypassing the port or performing live I/O.

### Requirement: One deterministic scheduler controls simulation choices
r[molten.fabric_simulation.scheduler] Molten MUST make runnable selection, message delivery, timer firing at eligible virtual time, storage completion, process lifecycle completion, fault activation, and other modeled nondeterministic choices explicit under one bounded deterministic scheduler. Each choice MUST have a canonical position, eligible-set ref, selected alternative, and replay behavior.

#### Scenario: Identical run inputs replay identically
- GIVEN identical world, runtime, scheduler, entropy, workload, and fault refs
- WHEN a deterministic run is repeated
- THEN canonical choices, events, semantic traces, outputs, invariant results, and final state refs match.

#### Scenario: Scheduler divergence stops replay
- GIVEN replay reaches a choice whose recorded alternative is not eligible
- WHEN the scheduler validates the position
- THEN replay stops at that first divergence
- AND does not silently choose a different event.

### Requirement: Faults occur only at named canonical boundaries
r[molten.fabric_simulation.fault_model] Molten MUST model faults as canonical actions at declared port or lifecycle boundaries. Supported profiles MAY include delay, drop, duplicate, reorder, partition, reset, bounded corruption, capacity exhaustion, pause, crash, restart, clock anomaly, timer delay, authority revocation, membership change, placement replacement, and consistency quorum loss. Faults MUST identify target, activation condition, duration or terminal rule, scope, resource cost, expected observability, and non-claims.

#### Scenario: Disk crash respects flush boundary
- GIVEN a fault crashes a node after buffered state but before its selected durable flush completion
- WHEN recovery runs
- THEN the durable-state adapter exposes only outcomes permitted by its profile.

#### Scenario: Fault cannot patch extension state
- GIVEN a fault plan attempts to mutate an extension's transaction table directly
- WHEN world validation runs
- THEN validation denies because the mutation does not cross a declared port or lifecycle boundary.

### Requirement: Invariants are pure and extension-owned where semantic
r[molten.fabric_simulation.invariants] Molten MUST evaluate pure bounded invariants over canonical state refs, histories, events, and redacted observations. Extensions MUST own semantic invariants such as transaction consistency, log-history rules, or scheduler completion rules. The fabric MUST provide universal invariants for no ambient effect, no stale-generation mutation, no port state-machine violation, no resource-bound bypass, no invalid canonical ref, and complete terminal cleanup.

#### Scenario: Transaction invariant finds a counterexample
- GIVEN a transactional extension history violates its declared isolation invariant under a generated schedule
- WHEN invariant evaluation reaches the violating prefix
- THEN the run fails at the earliest identified boundary with state, history, choice, and fault refs.

#### Scenario: Fabric does not invent service semantics
- GIVEN a replicated log extension defines offset and retention behavior
- WHEN the harness validates it
- THEN those rules come from extension-owned invariant artifacts rather than hard-coded node-core assumptions.

### Requirement: Replay and shrinking preserve causal validity
r[molten.fabric_simulation.replay_shrink] Molten MUST replay deterministic failures from canonical initial world, workload, scheduler, entropy, fault, runtime, and adapter refs and report the first semantic divergence. It SHOULD shrink workloads, fault actions, schedules, delays, resource envelopes, and eligible nodes while preserving world validity, the same failure class, and causal replay. Invalid shrink candidates MUST be rejected rather than repaired through hidden inputs.

#### Scenario: Shrunk failure becomes a standalone fixture
- GIVEN a deterministic run fails an invariant and shrinking finds a smaller causal case
- WHEN the result is exported
- THEN the minimal world, workload, fault plan, choice trace, runtime refs, expected failure, and first-divergence data form a replayable fixture.

#### Scenario: Invalid node reduction is rejected
- GIVEN a shrink step removes a node required by the world's declared membership or property precondition
- WHEN candidate validation runs
- THEN that candidate is rejected and not reported as a valid smaller counterexample.

### Requirement: Live and simulated adapters have differential conformance
r[molten.fabric_simulation.live_sim_differential] Molten MUST run shared adapter contracts and SHOULD compare canonical semantic traces between deterministic and live profiles for behavior their descriptors declare equivalent. Differences caused by declared adapter capabilities or nondeterministic live scheduling MUST be normalized only through reviewed rules and remain visible in profile metadata.

#### Scenario: Equivalent port trace matches
- GIVEN a bounded no-fault fixture whose live and simulated profiles declare equivalent transport and durability behavior
- WHEN differential conformance runs
- THEN canonical commands, outcomes, lifecycle transitions, and resulting extension state fall within the same allowed trace set.

#### Scenario: Hidden simulator shortcut fails
- GIVEN the simulator acknowledges durable completion earlier than the live contract permits
- WHEN differential and crash conformance run
- THEN the simulator profile fails with a durability-boundary diagnostic.

### Requirement: Reference services demonstrate fabric sufficiency
r[molten.fabric_simulation.reference_services] Molten SHOULD provide minimal system-extension vertical slices for a transactional ordered key-value service, a replicated append log, and a distributed scheduler. The key-value slice MUST own transaction, conflict, commit, and recovery semantics; the log slice MUST own offsets, retention, replication, and recovery semantics; the scheduler slice MUST own jobs, leases, retries, completion, and failover semantics. These slices MUST use system-extension callbacks and fabric ports and MUST NOT claim FoundationDB, Kafka, or external scheduler compatibility.

#### Scenario: Three distinct services run in simulation
- GIVEN admitted world manifests for all reference slices
- WHEN their workloads and fault plans execute
- THEN each service uses common fabric mechanisms while preserving its own state and history invariants.

#### Scenario: Reference behavior cannot bypass a missing port
- GIVEN a reference slice needs behavior not available through its admitted ports
- WHEN it activates or executes
- THEN it denies or records the missing fabric primitive
- AND it does not access ambient runtime internals.

### Requirement: Reference slices prove no-core-modification sufficiency
r[molten.fabric_simulation.fabric_sufficiency] Molten MUST maintain a conformance check showing that the reference key-value, log, and scheduler slices install, activate, run, recover, and drain without extension-specific node-core branches, direct adapter imports, ambient authority, or mock-only logic. Common missing mechanisms MUST be proposed as versioned fabric ports; workload semantics MUST remain in extensions.

#### Scenario: Node core remains workload-neutral
- GIVEN all three reference slices pass their bounded conformance suites
- WHEN code-boundary validation inspects their runtime paths
- THEN node core dispatches canonical system-extension and port operations without matching on database, log, or scheduler domain semantics.

#### Scenario: Domain branch in core fails conformance
- GIVEN node core contains a special transaction-offset or job-state branch used only to make one reference slice pass
- WHEN fabric-sufficiency validation runs
- THEN conformance fails and identifies the leaked domain semantic.

### Requirement: Simulation evidence follows an explicit claim ladder
r[molten.fabric_simulation.claim_ladder] Molten MUST classify evidence at least as pure model, deterministic whole-system simulation, multi-process live, host-chaos, or VM/hardware profile where those profiles are implemented. Promotion to a stronger claim MUST require that profile's own implementation identity, environment, adapter, lifecycle, fault, and operator evidence; deterministic simulation MUST NOT be relabeled as live or production evidence.

#### Scenario: Simulation evidence supports but does not replace live admission
- GIVEN a service has passing deterministic whole-system simulation evidence
- WHEN a production gate requires multi-process live evidence
- THEN simulation evidence may satisfy the simulation prerequisite
- AND the gate still requires live profile evidence.

#### Scenario: Missing profile evidence denies promotion
- GIVEN a report labels a run host-chaos but contains only deterministic adapter refs
- WHEN claim validation runs
- THEN it denies the stronger label with a profile mismatch.

### Requirement: Simulation evidence and workflows are bounded
r[molten.fabric_simulation.evidence] Molten MUST emit canonical world, run, scheduler-choice, fault, invariant, coverage, differential, divergence, shrink, final-state, and claim-profile evidence compatible with sealed reproducibility bundles and cluster run-directory conventions. Evidence MAY aggregate hot-path events but MUST preserve enough canonical history to replay and validate selected invariants.

#### Scenario: Passing run is offline-verifiable
- GIVEN a deterministic whole-system run completes within bounds
- WHEN its bundle is validated offline
- THEN refs bind the world, runtime, adapters, workload, choices, entropy, faults, invariants, coverage, final states, decision, and non-claims.

#### Scenario: Secret observations remain redacted
- GIVEN a simulation processes secret-marked fixture values
- WHEN status or a repro bundle is rendered
- THEN approved redacted markers or encrypted refs replace secret bytes without changing canonical source-evidence handling.

### Requirement: Operators can run and inspect whole-system simulations
r[molten.fabric_simulation.operator_workflow] Molten SHOULD provide bounded CLI or harness workflows to preflight, run, replay, shrink, inspect, and export a simulated world. Status MUST identify current virtual time, choice and event counts, node and service states, active faults, invariant state, resource use, first divergence, evidence refs, and claim profile without unbounded payload rendering.

#### Scenario: Preflight reports missing closure
- GIVEN a world omits a required adapter or schema
- WHEN an operator runs preflight
- THEN it reports the missing closure and performs no simulation effects.

### Requirement: Whole-system simulation validation covers success and failure
r[molten.fabric_simulation.final_validation] Molten MUST include positive and negative tests for world validation, same-core identity, port substitution, ambient-I/O denial, deterministic scheduler replay, each fault class, invariant success and failure, first divergence, shrinking, adapter differential conformance, reference services, stale generations, resource bounds, cleanup, sealed evidence, and claim-profile promotion.

#### Scenario: Deterministic reference run repeats
- GIVEN a valid reference-service world and bounded fault plan
- WHEN the run executes repeatedly with identical canonical inputs
- THEN semantic traces, invariant outcomes, final state refs, and report refs match.

#### Scenario: Fabric bypass fixture fails
- GIVEN an extension test path uses direct storage, socket, clock, or process access or a mock-only service implementation
- WHEN whole-system conformance runs
- THEN validation denies with the exact bypass or same-core invariant.

### Requirement: Simulated transport state changes delivery
r[molten.fabric_simulation.stateful_transport] The simulated transport adapter MUST own pending transmissions with eligibility times. A delay fault MUST move an event's eligibility, a drop fault MUST prevent delivery, and a partition MUST block selected communication until it heals. Simulated completion events MUST enter scheduling through the same boundaries as live-shell events.

#### Scenario: Delay postpones delivery
- GIVEN a transport delay fault is active for one event
- WHEN the event's eligibility time is evaluated
- THEN the event is not eligible before the delayed tick and becomes eligible at it.

#### Scenario: Dropped event never delivers
- GIVEN a transport drop fault targets an event
- WHEN the schedule runs past the event's original eligibility
- THEN the destination never observes the event and the adapter records the drop.

#### Scenario: Partition blocks and heals
- GIVEN a partition blocks communication between two nodes
- WHEN a message targets the blocked destination and then the partition heals
- THEN messages before the heal are not delivered and messages after the heal are delivered.

### Requirement: Simulated storage state defines what survives
r[molten.fabric_simulation.stateful_storage] The simulated storage adapter MUST distinguish submitted operations, completed operations, and the recoverable durable image. A completion fault MUST hold an operation unapplied, and recovery after a crash MUST reconstruct service state from the durable image only.

#### Scenario: Crash loses unacknowledged-in-image writes
- GIVEN a storage completion is delayed so a write is submitted but not applied
- WHEN the service crashes and recovers
- THEN the recovered state equals the durable image and does not include the unapplied write.

#### Scenario: Delayed completion changes acknowledgment
- GIVEN the same workload with and without a delayed storage completion
- WHEN the service acknowledges before a crash
- THEN the acknowledged outcome can differ between the two runs, and a fault that only changes a receipt hash does not satisfy this requirement.

### Requirement: Schedules explore, replay, and minimize over real execution
r[molten.fabric_simulation.causal_exploration] The reference runner MUST select among causally eligible events using recorded seeded choices. Replay MUST compare virtual time, generations, semantic outputs, and choice records and stop at the first mismatch. Minimization MUST rerun each candidate and retain it only when the same failure fingerprint reproduces.

#### Scenario: Different seeds follow different schedules
- GIVEN two different seeds over the same world manifest
- WHEN exploration runs twice
- THEN at least one recorded choice differs and each run is internally deterministic.

#### Scenario: Replay detects a changed outcome
- GIVEN a recorded run and a replay whose semantic output differs at one position
- WHEN replay comparison runs
- THEN it reports the first mismatching field and does not report success.

#### Scenario: Minimization keeps only reproducing candidates
- GIVEN a candidate workload whose rerun does not reproduce the failure fingerprint
- WHEN minimization evaluates the candidate
- THEN the candidate is discarded and the retained minimized case reproduces the original failure.

### Requirement: Existing canonical simulated-world admission precedes reference hosts

r[molten.fabric_simulation.manifest_admission_before_host_creation] The public `run_reference_world` path MUST perform the existing canonical/core simulated-world admission before creating or activating reference extension hosts for any caller-provided manifest. It MUST use the same core authority and existing inclusive maximum of 64 nodes and 4,096 workload steps, without introducing a new count policy or duplicate preflight. For admitted manifests, reference profile/tier/service/host error and execution order MUST remain unchanged.

#### Scenario: The 65th node denies before reference hosts

- GIVEN a caller-built manifest with 65 distinct simulated nodes, including a reference service the host selector cannot recognize after otherwise valid reference nodes
- WHEN the public runner receives the manifest
- THEN the existing core node-count admission denies at 65/64 instead of returning the host selector error or constructing/activating a reference host.

#### Scenario: The 4,097th workload step denies before reference hosts

- GIVEN a caller-built manifest with 4,097 sequential workload steps, after otherwise valid reference nodes and with an unrecognized reference service in a node
- WHEN the public runner receives the manifest
- THEN the existing core workload-count admission denies at 4,097/4,096 instead of returning the host selector error or constructing/activating a reference host.

#### Scenario: Admitted manifests retain reference-host behavior

- GIVEN a manifest within existing core limits with a syntactically valid but unsupported reference service
- WHEN the public runner receives the manifest
- THEN core admission succeeds and the prior reference-service error is returned by host selection.

#### Scenario: Built-in reference simulation still executes

- GIVEN the existing built-in reference-world manifest
- WHEN the compiled `fabric-simulation run` CLI starts its reference simulation
- THEN the admitted simulation still completes and emits its normal run evidence.

### Requirement: Completions bind to the exact assignment
r[molten.fabric_simulation.assignment_token] A scheduler completion request MUST carry an assignment token derived from the job, the owner, and the lease epoch of the assignment that produced the work. The transition MUST recompute the expected token from current state and MUST reject any mismatch with a typed stale-assignment error, even when the owner matches.

#### Scenario: Stale completion after ownership returns
- GIVEN job J was leased to worker A at epoch 1, failed over to worker B at epoch 2, and failed over back to worker A at epoch 3
- WHEN worker A submits the completion token from its epoch-1 assignment
- THEN the transition rejects the completion with the stale-assignment error and the job state does not change.

#### Scenario: Current token is accepted
- GIVEN worker A holds the epoch-3 assignment of job J
- WHEN worker A submits the completion token issued at epoch 3
- THEN the transition completes the job and records the authoritative completion reference.

#### Scenario: Token reuse after completion
- GIVEN job J completed under the epoch-3 assignment
- WHEN any worker resubmits a completion with the epoch-3 token
- THEN the transition rejects the completion as a duplicate and the recorded completion reference does not change.

### Requirement: Independent checking detects an accepted stale completion
r[molten.fabric_simulation.stale_completion_check] A simulation checker MUST derive assignment ownership and epoch facts from the recorded transition history and MUST evaluate whether each authoritative completion matches the assignment that owned the job at that logical position. A service-reported invariant pass list MUST NOT establish this property.

#### Scenario: Checker catches a defective transition
- GIVEN a deliberately broken scheduler variant that skips the token check
- WHEN the owner-returns trace executes and the service reports its invariants as passed
- THEN the independent checker reports a stale-completion failure at the recorded logical position.

#### Scenario: Correct history passes independently
- GIVEN a history where every completion token matches its owning assignment
- WHEN the independent checker evaluates the history
- THEN the checker reports pass and the result does not depend on any reported invariant name.

### Requirement: Differential conformance compares executed workloads
r[molten.fabric_simulation.live_differential] A live-simulation differential MUST execute one shared bounded workload against a simulated adapter and a live adapter through their declared port contracts. The comparison MUST evaluate permitted outcome classes and declared ordering properties and MUST NOT depend on physical timing or non-canonical physical bytes.

#### Scenario: Outcome classes agree
- GIVEN a shared workload executed against both adapters
- WHEN each observed outcome normalizes to its declared permitted class
- THEN the differential reports agreement with both recorded histories.

#### Scenario: Live adapter emits an unpermitted class
- GIVEN a live adapter returns an outcome class outside its declared permitted set
- WHEN the differential evaluates the histories
- THEN the differential reports failure at the recorded step with both observed classes.

### Requirement: Differential results distinguish divergence from incompleteness
r[molten.fabric_simulation.differential_results] A differential MUST record permitted divergence and incomplete executions as typed results distinct from failure. An unsupported behavior or an unavailable adapter MUST produce an incomplete result, and incomplete results MUST NOT count as agreement.

#### Scenario: Adapter cannot execute a step
- GIVEN a live adapter does not support one workload step
- WHEN the differential completes
- THEN the step is recorded as incomplete and the overall result is not agreement.

#### Scenario: Permitted divergence stays typed
- GIVEN two outcomes in different but declared-permitted classes for one step
- WHEN the differential completes
- THEN the step records a permitted divergence with the class pair and the result is not a failure.

### Requirement: Execution and structural differentials bind separately
r[molten.fabric_simulation.differential_evidence] The descriptor-level structural differential and the executed-workload differential MUST remain separately identified artifacts. Evidence MUST bind both sides' identities, the shared workload, permitted-outcome decisions, incomplete observations, and the applicable non-claims.

#### Scenario: Evidence identifies both artifacts
- GIVEN a completed execution differential and its structural companion
- WHEN the evidence bundle serializes
- THEN each artifact has its own identity and both reference the shared workload and the non-claims.

### Requirement: Protocol projections are canonical and consumer-owned
r[molten.fabric_simulation.protocol_projection] A protocol-aware extension MUST declare a versioned projection contract. Each record MUST bind the protocol, service, participant, generation, source sequence, scheduler choice, transition class, logical position, canonical state, history, durability, progress, and observation-completeness facts required by that contract. Runtime projections MUST use canonical Preserves values and domain-separated BLAKE3 refs. Evidence-bearing identity MUST NOT depend on Rust debug formatting or a process-local hash.

#### Scenario: Canonical projection repeats
- GIVEN identical admitted extension state, projection schema, scheduler position, and transition facts
- WHEN the pure projector runs in separate processes
- THEN the canonical projection and BLAKE3 ref match.

#### Scenario: Debug text is the only state identity
- GIVEN a protocol record whose state identity comes only from Rust debug output
- WHEN protocol-aware admission runs
- THEN admission rejects the record as non-canonical.

#### Scenario: Required participant sequence has a gap
- GIVEN a lossless profile and a missing source sequence from one required participant
- WHEN cohort assembly runs
- THEN the cohort is incomplete and cannot support a passing oracle result.

### Requirement: Protocol oracle evaluation is independent from self-report
r[molten.fabric_simulation.oracle_independence] A protocol oracle MUST derive its result from admitted projection values and explicit preconditions. It MUST have an identity separate from the transition artifact under test. A reported invariant name, boolean pass field, callback receipt, or transition-owned pass list MUST NOT establish success without independent evaluation.

#### Scenario: Transition falsely reports success
- GIVEN a transition reports an invariant as passed but two canonical projections disagree at one shared logical position
- WHEN the independent oracle evaluates the cohort
- THEN it reports the matching safety failure.

#### Scenario: Oracle input is missing
- GIVEN an oracle requires one participant projection that was not observed
- WHEN evaluation runs
- THEN it returns incomplete instead of pass.

### Requirement: Protocol safety results preserve their level and first failure
r[molten.fabric_simulation.protocol_safety] Protocol-aware evaluation MUST distinguish local transition safety, pairwise agreement, whole-cohort safety, and selected durability properties. It MUST retain the earliest observed failure even when later projections agree. Physical byte equality MUST apply only when the selected adapter contract declares canonical physical layout.

#### Scenario: Replicas diverge and later converge
- GIVEN two participants disagree at one shared logical position and agree at a later position
- WHEN safety evaluation completes
- THEN the earlier pairwise failure remains failed with its first scheduler and projection refs.

#### Scenario: Semantic state matches across different physical adapters
- GIVEN two admitted adapters produce the same semantic projection but different physical layouts
- WHEN the profile does not require canonical physical layout
- THEN semantic agreement can pass and physical equality is not evaluated.

### Requirement: Local protocol guards keep bounded runtime behavior
r[molten.fabric_simulation.local_protocol_guards] Cheap local protocol guards MUST be pure and MUST use the same admitted semantic function in simulation and each supported live profile. A guard violation MUST return a typed invariant result to the shell. Normal malformed input, policy denial, resource denial, and unsupported behavior MUST remain typed non-invariant results.

#### Scenario: Impossible local transition occurs
- GIVEN an admitted transition violates a declared local safety invariant
- WHEN the local guard evaluates the new state
- THEN it returns the stable invariant violation for the shell's admitted quarantine, denial, or fail-stop policy.

#### Scenario: Malformed command is denied
- GIVEN a command fails normal schema admission
- WHEN the extension processes it
- THEN it returns the typed admission error and does not relabel it as an internal invariant failure.

### Requirement: Participant liveness is conditional and explicit
r[molten.fabric_simulation.participant_liveness] A participant liveness oracle MUST return pass, fail, not-evaluated, or incomplete. It MUST bind participant identity, readiness, required membership or quorum, disruptive-fault state, durability facts, progress measure, start position, and finite virtual-progress horizon. Aggregate cohort progress MUST NOT hide a failed eligible participant.

#### Scenario: Eligible participant does not progress
- GIVEN one participant remains ready, connected to its required peers, free of disruptive faults, and observed for the full virtual-progress horizon
- WHEN its declared progress measure does not advance
- THEN that participant's liveness result fails.

#### Scenario: Partition still blocks required peers
- GIVEN an active admitted partition denies a participant's required communication
- WHEN the liveness oracle evaluates that interval
- THEN it returns not-evaluated for the affected progress property.

#### Scenario: Required progress observation is lost
- GIVEN stabilization facts are present but a required participant observation is missing
- WHEN liveness evaluation runs
- THEN it returns incomplete instead of pass or fail.

### Requirement: Protocol novelty identity is stable and bounded
r[molten.fabric_simulation.protocol_novelty] A protocol-aware profile MUST select the canonical projection fields that define novelty. The pure core MUST compute a domain-separated BLAKE3 identity over those fields and MUST retain the full identity in evidence. Coverage slots or process-local hashes MAY guide one run but MUST NOT serve as durable novelty identity.

#### Scenario: Equivalent protocol state repeats
- GIVEN two runs reach the same selected canonical protocol fields under the same schema
- WHEN novelty identity is computed
- THEN both runs produce the same full identity.

#### Scenario: Selected logical state changes
- GIVEN one selected canonical protocol field changes
- WHEN novelty identity is computed
- THEN the new identity differs from the prior recorded identity.

### Requirement: Deterministic protocol costs use declared work counters
r[molten.fabric_simulation.protocol_cost] A protocol-aware profile MAY declare named monotonic work counters. Comparisons MUST bind identical world, runtime, scheduler, workload, fault, counter-schema, and bound refs. Counter results MUST NOT claim wall-clock latency, hardware throughput, production capacity, or environment-independent performance.

#### Scenario: Algorithmic work decreases under one cohort
- GIVEN two implementations run the same admitted deterministic cohort and expose compatible counter schemas
- WHEN comparison evaluates their message, transition, storage, byte, repair, or round counters
- THEN it reports the exact bounded counter differences without a hardware-performance claim.

#### Scenario: Counter decreases within one run
- GIVEN a declared monotonic counter has a lower later value without a generation reset allowed by its schema
- WHEN counter admission runs
- THEN it rejects the observation as malformed or incomplete.

### Requirement: Protocol oracle evidence fails closed
r[molten.fabric_simulation.protocol_oracle_evidence] Protocol-aware evidence MUST bind the world, runtime, projection schema, oracle, participants, scheduler, workload, faults, completeness, safety, liveness, novelty, work counters, replay, and non-claims. Incomplete, conflicting, unsupported, stale, or unbounded inputs MUST remain distinct from pass. Simulation evidence MUST NOT satisfy KVM, live, production, release, or hardware-performance claims.

#### Scenario: Complete protocol-aware run exports
- GIVEN an admitted bounded run has complete observations and stable oracle results
- WHEN evidence exports
- THEN the bundle binds every required identity, result, first failure, and non-claim.

#### Scenario: Simulation result is promoted to live proof
- GIVEN a passing deterministic simulation bundle without the required live profile evidence
- WHEN claim admission evaluates a live or production label
- THEN it rejects the promotion.

### Requirement: Protocol oracle validation is adversarial
r[molten.fabric_simulation.protocol_oracle_validation] Validation MUST include positive and negative fixtures for projection admission, oracle independence, safety levels, local guards, participant liveness, novelty, counters, replay, evidence, and claim boundaries.

#### Scenario: False success fixture runs
- GIVEN a transition self-reports success while its canonical projections violate a declared invariant
- WHEN focused validation runs
- THEN the independent oracle reports the expected failure.

#### Scenario: Closeout validation runs
- GIVEN maintainers intend to sync or archive protocol-aware simulation oracles
- WHEN focused tests, lifecycle gates, and the selected repository checks run
- THEN every positive and negative fixture produces its expected stable result.

### Requirement: Simulation workload refs, failure fingerprints, differential evaluation, and replay comparisons are collision-free and complete
r[molten.fabric_simulation.collision_free_workload_and_complete_comparison] `LiveWorkload::workload_ref` and `failure_fingerprint` MUST use collision-free canonical framing with domain separation (and deduplicated invariants); `evaluate_live_differential` MUST validate `simulated_class` against `Unsupported` and `declared.permitted`; and `compare_replay` MUST compare full `selected` and `eligible` choice metadata.

#### Scenario: Embedded NUL bytes in ordering_key cannot collide workload_ref
- GIVEN a 1-step workload whose `ordering_key` attempts to mimic a 2-step serialized boundary with `\0` bytes
- WHEN `LiveWorkload::workload_ref` or `valid_ordering_key` runs
- THEN validation MUST reject control bytes and distinct step lists MUST never produce equal `workload_ref`s.

#### Scenario: Unsupported simulated_class fails differential check
- GIVEN `simulated_class == OutcomeClass::Unsupported` while `live_class` is permitted
- WHEN `evaluate_live_differential` evaluates the step
- THEN it MUST report `Incomplete` or `Failure` rather than `PermittedDivergence`.
