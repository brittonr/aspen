## Context

The accepted consensus spec already requires canonical command envelopes, deterministic apply, idempotent client sessions, snapshots, recovery, observability, integration tests, and Hegel properties.

The active `fabric-whole-system-simulation` change defines deterministic simulation and a claim ladder. It does not provide external KVM evidence for the production-shaped consensus executable.

ChaosControl owns deterministic VM execution, fault schedules, replay, and the generic SMR chain checker. Molten owns the state machine, observer path, packaging, authority, policy, and evidence import.

## Decisions

### 1. Exercise Molten code, not a harness model

**Choice:** The guest profile runs the same admitted Molten consensus engine, application state-machine core, command schemas, durable adapter contracts, and observation projection used by the selected live profile.

A fixture-only consensus implementation can provide negative harness tests. It cannot satisfy Molten conformance.

**Rationale:** Passing a separate model would prove only that model.

### 2. Project a semantic chain from committed application transitions

**Choice:** The cohort binds a canonical initial-state ref. After each committed apply, Molten projects group ref, replica ref, command index, operation ref, command ref, prior chain digest, next chain digest, application-state ref, and lifecycle generation.

Accepted conformance uses lossless observation mode with bounded dropped-event accounting. An observation gap blocks conformance as an observer failure. It does not become a consensus-safety failure.

The chain digest uses the exact versioned ChaosControl transition contract. It supplements Molten state refs and receipts. It does not replace them.

**Rationale:** The generic checker needs implementation-neutral observations while Molten retains its canonical state and evidence model.

### 3. Preserve operation identity through uncertain results

**Choice:** A logical command keeps its Molten client-session and sequence identity across retries. The adapter maps outcomes to acknowledged, definitely rejected, or indefinite.

Timeout, disconnect, or process loss cannot become definite non-execution evidence. Recovery observations resolve whether an operation joined the committed history.

**Rationale:** Distributed clients cannot infer non-execution from every error.

### 4. Consume an immutable producer contract

**Choice:** Molten pins the ChaosControl package revision, workload schema ref, hash profile ref, and accepted evidence classes. Rust validates all imported data.

Nix can materialize the exact guest and harness closure. Implementation must update flake inputs through Nix commands, never by editing `flake.lock`.

**Rationale:** A sibling checkout path is not a durable product contract.

### 5. Start with a bounded crash-fault matrix

**Choice:** The initial matrix includes a no-fault control, message loss and reordering, temporary partition, majority loss, leader crash, follower crash, restart, and snapshot catch-up.

Disk corruption and clock anomalies remain unsupported until the selected Molten adapter profile defines their exact semantics. Byzantine faults remain out of scope.

**Rationale:** The matrix must not claim faults that the consumer cannot model or observe honestly.

### 6. Evaluate safety continuously and liveness conditionally

**Choice:** Chain and canonical application-state equality at each command index are continuous safety properties. Idempotent operation application and monotonic committed state are additional Molten invariants.

Liveness starts only after a declared stable quorum, inactive disruptive faults, admitted lifecycle state, and bounded virtual progress horizon.

**Rationale:** Quorum loss can stop progress without permitting divergent committed state.

### 7. Import external evidence without transferring authority

**Choice:** A pure admission core validates producer identity, schema, workload profile, Molten artifact refs, observer identity, fault outcomes, bounds, observation summary, verdicts, replay class, and non-claims.

The shell reads the external bundle and stores a canonical Molten import receipt. Admission requires the declared observation mode and complete dropped-event accounting.

Imported evidence cannot grant policy, authority, resources, provenance, retention, deployment, or release eligibility.

**Rationale:** External execution evidence is useful only when identity and role remain explicit.

### 8. Keep simulation and VM evidence separate

**Choice:** Whole-system simulation and ChaosControl profiles can share operation corpora, invariant identifiers, and expected failure classes. Their receipts retain different evidence-profile labels.

A matching simulation result cannot substitute for VM evidence. A matching VM result cannot prove simulator conformance.

**Rationale:** Shared semantics improve comparison without collapsing environmental claims.

### 9. Preserve the functional core and shell boundary

**Choice:** Chain projection inputs, operation-outcome mapping, evidence admission, claim classification, and cross-profile comparison remain pure functions.

Consensus execution, guest startup, Nix materialization, filesystem access, KVM control, bundle import, and receipt persistence remain shells.

**Rationale:** Molten can test policy and semantic decisions without external infrastructure.

## Dependencies and blocker

The producer-contract prerequisite is available: ChaosControl archived `2026-08-07-add-smr-chain-workload` and `2026-11-05-add-protocol-observation-cohorts`. The optional source-side consumer now pins `chaoscontrol-smr` at `ec8aa799bad4735bf1028a092ca39feb08fb4bb7` through its own Nix input and coordinated Cargo/lock/hash/plan/release-policy/notice bindings. Its admitted class is instrumentation only; this is not an admitted Molten guest or execution evidence.

The remaining execution cutover requires an adapter on actual committed application and independent-oracle paths and a measured multi-node Molten guest source/binary/image/kernel/runtime closure. The native three-child signal directory is not a cross-VM protocol; the current producer supervisor's memory-backed shared directories are not an admitted persistent-device mapping.

The inspected SDK envelope emits no inline projection and uses a raw projection hash, while the core SMR guest-history intake requires inline bytes with the versioned protocol-projection identity. Resolve that exact producer/consumer representation handoff before treating emitted records as admitted history. Strict SMP rejection does not rule out a supported single-vCPU-per-guest multi-VM cohort, but neither native runs nor historical release receipts qualify that cohort.

The source-side `conformance::wire` encoder resolves that handoff for supplied
committed-apply facts: inline chain bytes use the producer projection domain,
while a canonical sidecar retains Molten command/operation/generation/receipt
provenance. The pure importer rechecks expected operation/state facts and actual
contained source, history, cohort, liveness, fault and semantic-repeat data.
The thin CLI persists the full canonical receipt through the existing ledger
and revalidates retained inputs on status readback. Guest-execution and
snapshot-backed claims reject rather than inheriting trust from coherent data.
This completes a bounded instrumentation consumer, not the remaining guest,
execution-attestation, campaign or physical replay requirements.

The Aspen guest prerequisites (2026-11-29) follow [docs/chaoscontrol-guest-node.md](../../../docs/chaoscontrol-guest-node.md).
A running guest-mode node exports every request the actual application handler applied as
`conformance::cohort` `observation` records: a producer `ProtocolObservation` with inline
`ChainObservation` bytes, sequenced from the launch's first sequence, plus the `ApplyBinding`
sidecar. The VMM binds `scheduler_ref`. The cohort input carries the ChaosControl protocol and
SMR workload profiles every guest and the intake share. `molten-chaoscontrol-guest` is the
runtime-only measured closure. Distinct-guest transport is an `EndpointCapability` admitted for
exactly one explicit unicast IP; the default cross-process profile stays loopback-only.

ChaosControl's guest intake landed with ChaosControl #19 (`add-molten-bounded-cohort`, archived on
ChaosControl `main` `2fc7bb08`). That change ran this closure, built from Aspen `c7648afb3`, as a
three-guest cohort through no-fault, partition, process crash/restart and storage-flush campaigns,
with a snapshot-backed replay. ChaosControl's verifier signs and verifies those guest-execution
bundles under disposable experimental trust. Loss, reorder, quorum-loss, leader-crash and
snapshot catch-up profiles have no KVM campaign. Partition has no failing negative control, and
repeatability across replays is not claimed because the guest reads a host-advancing TSC.

### Guest-execution evidence import

Guest bundles enter Molten through a second, explicit evidence class,
`conformance::guestbundle`, beside the unchanged instrumentation importer. The instrumentation
importer still denies the guest-execution class. The pure core takes raw bytes the shell read and
a policy supplied apart from the bundle (`molten.chaoscontrol-expected-guest-execution.v1`). It
checks, in order:

- producer identity: the mirrored bundle format of ChaosControl `2fc7bb08` and its
  `guest-execution-bundle` tool, with the tool's build revision recorded as an operator input;
- the claim, which must be exactly `bounded-guest-observations`;
- the trust record and bundle `SSHSIG` signatures, under the policy's campaign key;
- the trust record: key class `disposable-experimental` and its trust non-claims;
- the bundle's guest-execution class and full producer non-claim set;
- the protocol, workload and boundary refs;
- a declared-source binding to the measured Molten closure: the signed `manifest.json` must hash
  to the expected manifest ref, and every guest source the signed bundle declares must name its
  executable and source refs. Nothing measures the booted guest image against the closure;
- the declared artifacts and execution ref, with the interpreted members re-measured;
- observer completeness: lossless mode, zero dropped events and rejections, one final drain per
  participant;
- the run manifest's bounds, the fault-schedule digest and applied fault outcomes;
- the producer's guest history, recomputed;
- Molten's own Phase 1 chain rules over the same records;
- the verdict, which both oracles and the policy must agree on;
- the replay class, decoded as ChaosControl's closed set and held to its rules over the signed
  replay run: `snapshot_backed_reproduced` needs a failing run re-derived without divergence,
  `no_bug_found` a passing one, and `snapshot_backed_not_reproduced` a divergence the signed
  replay bears out. The other classes never describe a cohort replay and are denied.

The canonical receipt retains every input, so `status` reruns the same admission. It records
`authority: false` and Molten's non-claims, and artifacts Molten did not re-measure are listed as
signature-bound. A KVM result never becomes authority, security, production or release evidence.
The keys are disposable, and there is no operator trust root. The signature proves only that
the campaign key the policy names signed these bytes. The bundle cannot show where the operator
got that key; in the recorded imports it was copied from each campaign's own trust record, so
those receipts show only that each bundle is consistent with itself. The receipt also does not
claim that the booted image was measured or that the original run's facts, which the signed
replay bundle does not bind, were rechecked.

## Risks / Trade-offs

- Observer defects can hide application defects. Observer-path identity and direct state-ref comparison remain required.
- External KVM campaigns can be expensive. Cheap pure and packaging rails remain separate from behavior campaigns.
- Equal replica chains do not prove command authorization or application-level validity. Molten gates remain mandatory.
- Shared workload names can imply evidence parity. Every receipt keeps an explicit profile and non-claim set.
