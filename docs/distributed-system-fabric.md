# Aspen distributed-system fabric boundary

<a id="distributed-system-fabric-boundary"></a>

r[impl molten.fabric_boundary.fabric_identity] r[impl molten.fabric_boundary.mechanism_semantics_separation] r[impl molten.fabric_boundary.extension_tiers] r[impl molten.fabric_boundary.port_registry] r[impl molten.fabric_boundary.evidence_granularity] r[impl molten.fabric_boundary.reference_system_exit_criteria] r[impl molten.fabric_boundary.non_claims]

Aspen is a workload-neutral distributed-systems fabric. It supplies canonical communication, lifecycle, authority, resources, execution, durability, transport, scheduling, supervision, policy, simulation, and evidence mechanisms. A database, replicated log, queue, scheduler, object store, federation service, or workflow engine remains a system extension or workload; none defines global Aspen semantics.

## Ownership law

| Layer | Owns | Must not own |
| --- | --- | --- |
| Primitive | Pure deterministic validation, transition laws, canonical identity inputs, bounds, plans, and non-claim decisions | Files, sockets, clocks, entropy, processes, ambient mutable state, backend handles, or workload-specific side effects |
| Adapter | Capability-rooted external effects and translation between a typed port and one substrate | Authority grants, canonical semantic identity, consistency policy, retry policy, placement policy, or workload semantics |
| System extension | Optional long-lived service protocol, durable state machine, membership/placement policy, delivery policy, replication policy, and service receipts | Ambient authority, silent port fallback, bypasses around admission, or promotion of its semantics into node core |
| Application/workload | User-facing behavior composed from admitted services | Direct system-extension authority or adapter access inferred from artifact possession |

A useful test for a primitive is: **can its decisions be tested from in-memory facts without standing up the world?** If not, the external observation or effect belongs behind a port. A useful test for an adapter is: **would replacing the substrate leave the semantic transition law unchanged?** If not, policy has leaked into the adapter.

## Extension tiers

Aspen distinguishes three tiers:

1. A **sandboxed plugin** receives only declared plugin hostcalls. An operation string that looks like storage, networking, timers, membership, placement, or consistency does not grant those powers.
2. A **system extension** is an optional supervised service. Activation requires a canonical system-extension manifest, passing policy and provenance evidence, exact fabric-port bindings, resource grants, and lifecycle admission.
3. An **application/workload** consumes admitted service APIs. It does not receive protocol ownership or direct durable-state, timer, membership, placement, consistency, or adapter authority.

The pure tier validator in `crates/molten-core/src/fabric/privilege.rs` rejects system authority outside the system-extension tier and rejects incomplete system-extension evidence. The Preserves projection in `src/fabric/mod.rs` emits canonical tier-admission evidence; the Rust structure itself is not canonical authority.

## Fabric-port registry

A fabric port is a mechanism contract, not a backend object. Its canonical `fabric-port-descriptor-v1` value binds:

- stable port id and exact version;
- mechanism class and operation classes;
- canonical input and output schema ids;
- required authority and resource classes;
- determinism and replay classes;
- one selected implementation profile;
- BLAKE3 conformance refs;
- explicit non-claims and enabled state.

Activation follows a fail-closed sequence:

```text
validate descriptors
  -> reject malformed or duplicate (port id, version) keys
  -> resolve the exact requested id and version
  -> require exact class, schemas, determinism, replay, and profile
  -> require every descriptor authority and resource to be admitted
  -> reject disabled, unknown, incompatible, over-authorizing, or fallback candidates
  -> emit canonical descriptor, registry, and binding refs
```

Different versions or profiles are diagnostics, not fallback candidates. A binding proves only that a reviewed mechanism contract matched the request. It does not prove delivery, durability, consensus, correctness, compatibility, or readiness. Adapter runtime objects such as Iroh endpoints, Redb transactions, filesystem paths, and simulator handles never enter the canonical descriptor.

## Evidence granularity

Trust, lifecycle, semantic commit, checkpoint, failure, and operator-observation boundaries emit canonical evidence. Internal page reads, packets, scheduler polls, and cache lookups use a reviewed bounded aggregate or are omitted. A diagnostic profile may select per-operation evidence, but that profile remains diagnostic and cannot become a production default through fallback.

The pure profile validator requires:

- all semantic boundaries to use canonical boundary receipts;
- all evidence boundaries to be declared exactly once;
- production profiles not to require canonical receipts for every internal operation;
- every bounded aggregate to name a canonical BLAKE3 limit-profile ref;
- all fabric non-claims to remain explicit.

## Reference-system exit criteria

The reference systems are conformance witnesses, not Aspen product identities.

| Reference system | Common fabric mechanisms | Extension-owned semantics |
| --- | --- | --- |
| Transactional key-value service | Authority, resources, durable state, transport, scheduling, simulation, membership, placement, consistency, time, supervision, policy, evidence | Transaction isolation and conflict resolution |
| Replicated log | Authority, resources, durable state, transport, scheduling, simulation, membership, placement, consistency, time, supervision, policy, evidence | Consumer offsets and log retention |
| Distributed scheduler | Authority, resources, durable state, transport, scheduling, simulation, membership, placement, consistency, time, supervision, policy, evidence | Scheduling policy and task ownership |

A matrix fails if a common capability is missing, a workload semantic is assigned to core, or implementation uses ambient filesystem, network, clock, process, or adapter access. A failure identifies a missing general primitive; it does not justify an extension-specific shortcut in core.

## Consensus boundary

Aspen does not require one global coordination mechanism. Normal actor traffic, blob transfer, DAG exchange, federation, and unrelated service state do not pass through a mandatory consensus engine. A consistency service is selected through explicit ports and remains an optional system extension.

OpenRaft is not selected, adapted, or used. Native deterministic transition laws and any Trellis-backed proof or conformance support remain independent of transport, storage, time, entropy, leadership, and implementation-specific DTOs. A future consensus extension must pass its own reviewed Cairn change and cannot transfer local proof claims to whole-system correctness.

### Long-running Raft service bounds

The live reliability registry (`live_reliability::service`) and the collaboration-scope native runtime are long-running Raft services, not bounded qualification runs. Their limits are rates, concurrency limits, size thresholds, or retention windows; none is a lifetime total. A service stops only on an operator stop or teardown request, cancellation, a failed replica effect (fail-stop), or a transport or listener failure that ends Raft ingress.

- **Snapshots.** `ReplicaProfile.snapshot_threshold_entries` must be positive and below `max_log_entries`. After each applied event the host checks `is_snapshot_due` and, once a running voter retains that many applied entries above its snapshot, issues `CreateSnapshot` with its application state ref. The reliability registry uses 2,048 of 4,096 entries. A denied or failed snapshot ends the reliability host and marks the collaboration runtime uncertain; it is never ignored.
- **Follower log bound.** A follower appends from an `AppendEntries` batch only the entries that fit `max_log_entries` after truncating any conflicting suffix, and acknowledges exactly that prefix. Commit advancement through it lets the host's snapshot check compact the log; the leader resends the remainder from the acknowledged index. A full follower therefore never rejects or fails on valid replication.
- **Durable operation bound.** An `AppendEntries` batch is bounded by entry count (`max_message_entries`, at most 128), not by bytes. When one log mutation exceeds the durable namespace's `max_operation_bytes`, `RedbReplicaPort` writes it as consecutive log-mutation records of whole entries, each within the bound: the first carries the truncation and the rest append after it, so recovery replays them as the one mutation. Every page is checked against the durable adapter's append law before the first is buffered, so a mutation over the operation, record or namespace bounds is denied without buffering anything. The pages become durable with the log flush that precedes any acknowledgement. A full 128-entry batch fits one 64 KiB reliability operation; the live-cluster and ChaosControl guest nodes run under 1 KiB operations, where a follower's catch-up after a partition needs several pages.
- **Effects per step.** Leader commit advancement commits at most as many entries as `max_effects_per_step` leaves room for beside the commit record, the application batch and the executor's two durable intent fences (reliability: 128 effects, so at most 124 entries per step). Each later successful append response, such as a heartbeat acknowledgement, continues from the new commit index.
- **Timers.** The live time port cancels the election timer when it arms heartbeats and the heartbeat timer when it arms an election timer. An already-queued election timeout whose token was superseded, an election timeout reaching a leader, or a heartbeat tick reaching a non-leader is a benign no-op (`stale_timer_event`): the transition keeps the state and plans no effects, and the reliability host skips it without failing stop.
- **Election delay entropy.** A follower re-arms its election timer on every leader message, and each randomized delay spends 8 bytes of the time profile's per-stream `max_entropy_total_bytes`, which is a lifetime total. The executor therefore tells the time port the planned term and role and whether the event was the replica's own election timeout (`ElectionArm`). The live time port draws a new delay only when the previous timer fired or the term or role changed since its last draw, and otherwise re-arms with the drawn delay and its draw evidence. Entropy use therefore follows elections, not the heartbeat rate; drawing per message would have ended a reliability follower (1 MiB) after 131,072 leader messages. Elections that really exceed the budget still fail with `TotalLimitExceeded`.
- **Protocol liveness.** A follower acknowledges a current-term `ReadProbe` whether or not its log has reached the probe's read index, adopting a higher term first. A leader sends each pending current-term read's `ReadProbe` again on every heartbeat to the voters that have not acknowledged it, within the step's effect bound, so a probe or acknowledgement lost to a partition delays the read only until a quorum is reachable again rather than until the term ends; a reliability host also gives each recovery's quorum reads refs no earlier recovery of that process used, so a stale pending read can neither refuse nor answer a later one. `AppendEntries` checks duplicate request refs only against local entries the merge retains, so a healed former leader truncates an uncommitted suffix that holds a retried request and accepts the new leader's committed copy. Recovery snapshot installation first checks committed evidence against the snapshot: peer-reported committed copies and locally committed entries must match the boundary term and, within the duplicate window, the request the snapshot records at each index. Same index and term with another request among committed evidence is divergence: recovery fails closed with a `malformed-observation` failure and neither rewrites the log nor installs the snapshot. Uncommitted local entries are suspect, not evidence. The local suffix is kept when the local boundary entry matches the snapshot's term and recorded request. Otherwise the log is repaired from peer reports before the snapshot is written: the faulty boundary and earlier entries take the committed copy the reporting peers agree on, suffix entries with a differing committed peer copy are replaced by that copy, peer-confirmed entries are never dropped, and only entries peers establish as uncommitted are truncated. The repair is one durable log mutation that also rewrites the confirmed tail, so a crash before the snapshot replays either the original or the repaired, term-ordered log. While any suffix entry is unresolved, a needed committed copy has not been reported, or the repaired log would still break term order, installation waits and the local evidence is kept.
- **Leader quorum contact.** A leader counts its heartbeats in its term and records, for each peer, the heartbeat at which that peer last acknowledged the term: the votes that elected it, then every current-term append, read or snapshot response. It has quorum contact while, with itself, a quorum acknowledged within the last `acknowledgement_window` heartbeats, the minimum election timeout rounded up to whole heartbeats (reliability recipe: 4 heartbeats, 2 s). Without it the leader is cut off (`is_cut_off_leader`): it refuses new linearizable reads as retryable before recording or probing them, so reads attempted while it is cut off never fill the 128 pending reads; it keeps its role and term, sends its heartbeats and re-probes as before, and the first acknowledgements of a returning quorum restore contact. It still appends every proposal at its next index, because the consensus fast path assigns a command its log position before proposing it and a refused proposal would hand that position to a later command. Loss is noticed between one election timeout and one heartbeat more after the last quorum acknowledgement. A reliability host refuses a write, read or setup at such a leader with `leader-without-quorum-contact` (a definite, retryable `fail`) after the write fence has judged a signed write and before any replica effect, so it never proposes the write. A recovery's quorum-read sample is refused the same way, so the recovery answers uncertain (`recovery-quorum-currentness-unavailable`) at once. An operation already waiting when contact ends is answered at once: a write uncertain, since its entry may still commit, and a read `fail`. There is no CheckQuorum step-down: the cut-off leader still reports itself as leader to unchallenged probes, and a returning follower that hears it before its election timer fires rejoins its term. There is no pre-vote either, so a follower whose timer fires first starts an election; on the R6 cohort's leader-survivor majority stop the term rose from 4 to 6 and the same leader won again.
- **Leader no-op and application batches.** A replica that wins an election appends and durably flushes a current-term no-op (reserved refs in `molten-raft-core` `model/barrier.rs`) before replicating, unless its log is at its bound, so it commits an entry of its own term, and with it every earlier entry, without waiting for a client write; until then its linearizable reads stay retryable. Request dedupe, the request window and proposal outcomes skip the no-op, and a client proposal that names a reserved ref is denied. `AdmittedReplicaPort` hands every committed batch to its `CommittedBatchHandler` as a `CommittedBatch`: the batch's last log index and its client commands, each with its own log index. A no-op is never a command, and a batch of no-ops alone arrives with no commands, so a handler that keeps its own applied index stays equal to the Raft applied index. The port receipt of a batch without a no-op is unchanged. Transport sends planned in one step run as one concurrent round (`send_round`): each peer's envelopes go in order in their own task, so a stalled voter delays no other peer beyond one transport timeout.
- **Duplicate requests.** `request_retention_entries` is the window W (reliability: 256). After applying index i a replica retains exactly the request refs committed in (i − W, i], so replicas at one applied index make identical duplicate decisions whatever their snapshot timing. A retry is recognized as a duplicate, returning its original committed index without a new append, only while that commit is among the last W applied entries; an older retry is a new request and is applied again. Snapshots carry the window at their boundary, installation restores it, and a snapshot holding a ref outside (boundary − W, boundary] is rejected. Service admission encodes a complete maximum-width window and rejects configurations exceeding the selected protocol payload frame before storage/network effects; the selected frame remains 65,536 bytes, with its eight-byte prefix accounted separately.
- **Durable records.** When the durable namespace declares `retention_authority_ref` and the Raft durability port is given that authority (the reliability mechanism derives it from the service, namespace and signed registration authority), each synchronized snapshot is followed by a bounded compaction header, one existing log-mutation record per retained entry, and a matching completion footer. The header carries the hard state and durable commit boundary; no record grows with the suffix. Only a complete base permits snapshot retirement and truncation of covered records. An interrupted untruncated base retains the original complete suffix and recovery uncertainty; a truncated incomplete base is rejected. Storage holds the newest snapshot, its complete base and subsequent records within the namespace limits. Metadata retirement covers every snapshot ref, while each unreferenced shared payload is deleted once. Election churn without commits is not compacted. Without retention authority every record/snapshot remains, so namespace limits bound the service's lifetime.
- **Ingress.** `delivery_limit` deliveries are admitted per `delivery_window` (reliability: 4,096 per second; the live-process harness: 1,024 per second). A spent budget pauses polling until the window ends. A rejected connection — a failed or stalled handshake, an unadmitted remote `EndpointId`, a stream, frame or peer-close failure or timeout, an undecodable payload, or an envelope whose `from` is not the admitted voter of the authenticated endpoint — ends only that connection, before any acknowledgement. It is counted in `ReplicaIngressPump::dropped_frames` (authentication rejections also in `authentication_failures`) and logged under the `molten_fabric_consistency` tracing target; one stalled peer delays the serial accept loop by at most its accept timeout. Only a listener failure (closed endpoint, listener not ready, listener state-machine denial) ends ingress.
- **Send rounds.** The executor sends each run of consecutive `Send` effects as one round, concurrently across peers, and the round ends when every peer's part has ended. The Iroh transport bounds each peer's part by the transport timeout (reliability recipe: half the minimum election timeout, at most 5 s). Inside it, the client endpoint is bound first, and each dial (connect and handshake) is then bounded by a quarter of that timeout (`ReplicaSendBounds`, `REPLICA_DIAL_TIMEOUT_DIVISOR`). A connected peer's exchange, snapshot and catch-up frames included, keeps the whole timeout. A peer whose dial fails costs the round at most the dial bound, and its send is recorded as a tolerated transport failure in effect order. After two failed dials in a row (`REPLICA_SKIP_AFTER_FAILED_DIALS`), its sends fail without a dial until one transport timeout later, when it is dialled again; a completed dial resets the count, and a local bind failure never counts. Reliability admission denies a configuration whose redial interval, dial bound and heartbeat period together reach the minimum election timeout, so a skipped follower hears its leader before it can campaign. Before this bound, a stopped member's QUIC dial held every round that addressed it for the whole transport timeout.
- **Fail-stop and replay.** A quarantined replica (`ReplicaExecutionOutcome::Failed`) observed anywhere in the reliability host — the serve loop, a public operation or its wait, a forwarded exchange, or a snapshot — latches fail-stop: the current client hears an uncertain outcome and the host stops after answering. A local `Teardown` is admitted only on the host whose endpoint it names. A signed client write carries a signed `fence_term` and executes only on the leader of that Raft term, after that leader durably records the invocation nonce; same-term replays meet the marker and replays after failover meet a later term, independent of the request window above.
- **Public connections.** The reliability host's `max_connections` (reliability: 16, admitted 1–256) bounds connections served at once. At the bound the host stops accepting and further connections wait in the listen backlog.

### Live Raft static voter counts

Each live Raft profile binds one static voter count (`molten_raft_core::model::StaticVoterCount`).

- **Profiles.** `live-raft-static-v1` binds three voters and `live-raft-static-5-v1` binds five. The group's engine implementation profile selects the count (`fabric_consistency::raft::implementation_voter_count`), and start admission denies a membership of any other size. Any other implementation profile is denied, and a peer message from a group bound to the other profile is refused as a substituted group binding.
- **Quorums.** Elections, commit, linearizable reads and repair admission use the strict majority of the admitted voter set: two of three, three of five. Every step re-validates that the set holds an admitted count.
- **Effect bound.** A profile's `max_effects_per_step` must hold one complete step of its group. That is the three-voter minimum of 6, plus one send per extra peer, so five voters need 8.
- **Lowering.** A `molten.live-cohort.v1` cohort or a recipe of three or five members lowers onto the matching profile, and the reliability host admits three or five registry peers. Three-member documents and their grants are unchanged.
- **Production.** The five-voter engine has its own `policy-gated-denied-production` descriptor (`live_raft_five_voter_engine_descriptor`). It stays outside the default engine registry, so the registry and its ref are unchanged. The shell decides it with no policy and no approval (`production_admission_decision_for`), so every five-voter plan carries its own denial receipt. `is_plan_production_denial` accepts only the denial of the plan's own count. No environment or approval exists for five voters.

### Rebuilding a member without durable Raft state

Membership is static, so a member whose disk was lost rejoins the same group instead of being replaced. A naive restart on an empty disk is unsafe: the member could vote twice in a term, and its empty log could help elect a leader that lacks an entry its lost acknowledgement committed. An empty member cannot tell a replaced disk from a fresh cohort's first start, so every live Raft start that persists state plans through `RedbReplicaPort::plan_start`, which starts **every** empty Raft namespace in `molten-raft-core`'s `transition::diskloss` (`ReplicaRejoin::Rebuilding`); the reliability host, the collaboration-scope runtime and the capability-qualification fixture all use it, and no operator step exists:

- **Floor.** No vote or pre-vote, no election, no acknowledgement, until a term-only `RecoveryReport` from **every** other voter arrives (both peers in three voters, all four in five). A majority-intersecting subset is not enough in five voters (`AspenRaftDiskLossFiveMajorityFloor.cfg`). Every member, rebuilding or not, answers such a query with its term and log extent; a rebuilding member answers no storage-fault recovery query.
- **Fresh cohort.** When no report shows a log entry or snapshot, nothing was ever committed, so the member is a voter at once: in its own term when every reported term is 0, else one term above the highest with no vote. A cohort whose members all start empty therefore elects normally, in any start order.
- **Fence.** Otherwise the member durably moves to `max(floor, term) + 1` with no vote and queries every peer at that term, so an older leader steps down and the next leader is elected without it.
- **Admission.** It follows leaders of the fence term or later as an ordinary follower, and its acknowledgements count. It is a voter again once its commit index covers an entry of a term at or above the fence. Health reports `rebuilding` until then, and the reliability host denies signed readiness.
- **Marker.** The durable `raft-rebuild-marker-v1` record is the first record of an empty start and is kept through compaction, so an unfinished rebuild resumes after a restart.
- **Backstop.** A leader whose follower fails an append below an index it acknowledged in the leader's term stops counting that acknowledgement and sends `RebuildRequired`. The follower enters a rebuild only when its own log lacks the entry, so a healthy member never does. This catches a member restored from a stale backup (outside the declared failure model) best-effort: it does not prevent a vote granted before the notice.
- **Second failure.** In three voters a second failure during the rebuild leaves the cohort unavailable until it returns, never unsafe. In five voters the remaining quorum stays available. Two members losing their state at once is outside the declared failure model.

### Live Raft production admission

The engine registry lists the live replicated Raft engine (`raft` / `live-raft-static-v1`) with the status `policy-gated-denied-production`. Its production admission is the pure `decide_consensus_engine_production_admission` in `molten-coordination-core`. It admits one exact descriptor for one declared environment only when that environment's policy and an operator approval receipt are both present, their refs match (policy, descriptor, environment, failure model, and exactly the policy's evidence refs), and the evaluation time falls inside the approval's policy-bounded window. Policies are authored against [`contracts.ncl`](../config/consensus-production-admission/contracts.ncl); the [registration](../config/consensus-production-admission/registration.ncl) lists no environment policy yet, and the kernel only parses approvals, never builds them. `checks.consensus-production-admission-policy` checks the registration, the environment declarations and their recomputed failure-model refs (every listed policy must name a declared environment and bind its ref), the operator pin, the negative fixtures, and evidence-class parity with the kernel.

Without a production-admission source the shell (`fabric_consistency::raft::production_admission_decision`) asks the decision with no policy or approval, so it denies. Start and recovery plans read `production_admitted` and `production_admission_ref` from that decision receipt, and every consumer accepts that exact denial (`is_production_denial`, `is_plan_production_denial`).

A node opts in only through its state root (`fabric_consistency::raft::source`): a selection `production-admission.json` (`molten.production-admission-selection.v1`, naming a declared environment) plus `production-admission/{policy.preserves,environment.json,approval.json}`. The loader verifies, in order:

1. the approval envelope (`molten.consensus.signed-operator-approval.v1`): a raw ed25519 signature over the approval's canonical packed Preserves bytes, under the one operator key pinned in [`operators.ncl`](../config/consensus-production-admission/operators.ncl), from an approval naming that operator;
2. the approval and policy parses;
3. the environment declaration ([`declaration.ncl`](../config/consensus-production-admission/declaration.ncl)), whose `blake3:` over sorted-key compact JSON must equal the policy's `failure_model_ref`;
4. that policy, approval and declaration name the selected environment, and that the policy window fits the declaration's;
5. that this node, its peer and client binds, and the whole cohort's voters and public endpoints are exactly the declared hosts.

It then decides for the declared environment, never the reserved `production` scope, at the admitted wall clock. Anything but an admission (an expired approval included) fails the start instead of silently denying. The receipt binds its evaluation time, so the service decides once per start, persists the pin (`production-admission-decision.json`), and consumers re-derive the receipt from the verified source at the pinned time and compare it whole (`PinnedProductionAdmission`). The reliability launch binds start and recovered plans to the pin and accepts only the denial or that receipt (`is_plan_production_accepted`); recipe validation holds no pin and accepts the denial; the readiness report states the pin while its approval window covers now; readiness-evidence import accepts an admitted proof only when the importer's own source, verified against the pinned operator, re-derives the proof's receipt at its pinned time. The collaboration-scope configuration and child accept only the denial. A serving host fail-stops when its approval expires, and the restart refuses the expired approval until the operator renews it. Operators use `molten reliability production-policy-export`, which writes the policy's canonical bytes and prints the `policy_ref` and the live descriptor's `descriptor_ref` an approval must name, `production-approval-encode`, which canonicalizes the approval text into the bytes the operator signs, and `verify-production-approval`. The declared environment is [`onix-home-lan-3vm-v1`](../config/consensus-production-admission/environments/onix-home-lan-3vm-v1.ncl); the registration lists no policy for it and no approval exists, so production admission stays blocked on the operator's evidence review and signed approval (`admit-live-raft-production-cohort`).

The consensus fast-path acceleration reads the same decision through `fabric_consistency::fastpath::RegisteredBaseProduction`, which implements the acceleration kernel's base production-admission port. A denying decision denies the base, and even an admitted base leaves production acceleration denied until the acceleration's own production admission exists (`add-consensus-fast-path-acceleration`).

## Canonical identity and adapters

Canonical identity is the BLAKE3 hash of canonical Preserves bytes. Rust structs are in-memory validation inputs only; field layout, debug text, enum discriminants, backend ids, tickets, paths, endpoint ids, and transport frames are not canonical authority.

Adapters may implement ports with Iroh, Redb, capability-rooted filesystems, logical-time sources, cryptographic entropy, tracing exporters, deterministic simulators, or later reviewed substrates. An adapter reports effects and failures but does not decide who is authorized or what a workload operation means.

## Project licensing boundary

Repository-owned Aspen source is licensed under `AGPL-3.0-or-later`; see the root `LICENSE`. Third-party dependencies, vendored manifest snapshots, generated artifacts containing upstream material, and external references retain their original terms and notices; see `THIRD_PARTY_LICENSES.md`.

Earlier permissive grants remain valid. The current declaration applies prospectively to project-owned contributions and does not revoke rights already received. Compatibility remains driven by requirements, protocols, independently authored fixtures, and conformance tests. Reading an external implementation does not transfer its correctness, security, authority, or proof claims.

## Non-claims

Fabric descriptors, bindings, simulations, receipts, and reference matrices do not by themselves prove:

- database or extension semantic correctness;
- global ordering or global consensus;
- transport delivery or durable persistence;
- Byzantine tolerance;
- protocol or API compatibility;
- production or release readiness.

Those claims require separately scoped implementation, conformance, simulation, operational, and release evidence. Lower-scope evidence must not silently satisfy a stronger claim.
