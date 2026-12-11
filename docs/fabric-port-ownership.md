# Fabric port ownership

<!-- r[impl molten.modularity.fabric_boundary.inventory] -->
<!-- r[impl molten.modularity.fabric_boundary.ownership] -->
<!-- r[impl molten.modularity.fabric_boundary.docs] -->

## Result

Molten keeps selected fabric capability contracts outside adapter modules.
Pure decisions remain in `molten-core` or canonical core modules.
Application shells own effect order and uncertainty.
Adapters contain host mechanisms only.

## Inventory

<!-- r[impl molten.modularity.fabric_boundary.ownership.classified] -->

| Family | Capability | Owner | Inputs | Outputs | Typed failures | Effects | Composition root |
|---|---|---|---|---|---|---|---|
| Membership | Snapshot observation | `fabric_membership/ports.rs` | Source profile and provider state | `MembershipProviderSnapshot` | unavailable or malformed observation | Reads a static, managed, or scripted provider | Membership bootstrap and simulation setup |
| Membership | Assignment persistence | `fabric_membership/ports.rs` | Current assignment and pure transition; recovery request with lifecycle, quarantine-authority and fencing ports | Intent, commit, and reconcile refs; pending-intent and quarantine-reconciliation observations | storage failure or uncertain outcome | Persists intent before role effects, then commits; aborts or confirms a pending intent only on lifecycle-port evidence bound to that exact intent, otherwise quarantines it under an authorization bound to the exact request while preserving uncertainty; migrates legacy quarantined records under authorization; installs a successor over a quarantined slot only against its persisted reconciliation record and an observed fence of the node-derived strength | Membership shell setup |
| Membership | Role lifecycle | `fabric_membership/ports.rs` | Admitted assignment; recorded intent | Role-effect ref; intent-bound `NotExecuted`/`Executed`/`Unknown` observation | definite or uncertain role failure | Activates, drains, replaces, releases, fails, or quarantines a role; reports what it observed for one exact intent | System-extension lifecycle setup |
| Membership | Fencing authority observation | `fabric_membership/ports.rs` | Proposed successor assignment | Observed fencing profile, enforced epoch and token | unavailable or malformed observation | Reads the fence the authority currently enforces | Membership shell setup |
| Membership | Quarantine authority | `fabric_membership/ports.rs` | Exact assignment, committed assignment ref and reconciliation basis | Authorization echoing the request | unavailable capability or denial | Decides whether an uncertain or legacy quarantined role slot may be reconciled | Membership shell setup |
| Time | Clock observation and wait | `fabric_time/ports.rs` | Admitted profile and target tick | Explicit tick observation | unavailable, malformed, or timeout | Reads a live clock or advances a virtual clock | Runtime and simulation time setup |
| Time | Cryptographic entropy | `fabric_time/ports.rs` | Bounded output buffer | Filled secret buffer | unavailable capability | Reads the operating-system entropy source | Runtime entropy setup |
| Transport | Command execution | `fabric_transport/ports.rs` | Pure admitted transport command | Canonical transition | transport failure or uncertain outcome | Runs deterministic or Iroh transport mechanisms | Registered transport effect-port setup |
| Durability | Command execution | `fabric_durability/ports.rs` | Pure admitted durable command | Canonical transition | storage failure or uncertain outcome | Runs Redb or deterministic durability mechanisms | Registered durable effect-port setup |

Pure profile checks, transitions, authority checks, command admission, and failure classification do not need ports.
They remain ordinary functions over explicit values.

## Required order

The membership shell validates authority before any protected effect.
It computes the transition, persists intent, runs the admitted role effect, and commits the outcome.
A denial does not persist intent or call the role lifecycle port.
A failure after an external effect becomes an uncertain outcome.
It does not become a policy denial.

Time, transport, and durability cores receive explicit observations or commands.
They do not construct live adapters.
Runtime and system-extension setup select concrete implementations.

## Compatibility baseline

Before migration, focused tests passed for three membership cases, 16 time cases, 18 transport cases, and seven durability cases.
The migration keeps the existing canonical Preserves values, BLAKE3 transition refs, receipt meanings, and adapter-neutral behavior.
The source audit has positive repository fixtures and negative fixtures for every prohibited dependency shape.

## Enforcement

The repository-owned fabric boundary audit rejects:

- port trait definitions in maintained `adapters.rs` modules;
- raw `String` failures in maintained `ports.rs` modules;
- host effects in declared core paths;
- adapter-owned policy functions;
- concrete live adapter construction in declared core paths.

The audit is a source-ownership check.
It does not prove type correctness, external behavior, or release eligibility.

## Active-change dependencies

This change preserves the contracts used by active consistency, transport, durability, simulation, and system-extension changes.
It does not complete those changes or transfer their authority.
The product-owned live register adapter lives in `src/live_reliability/`; its pure profile, generator,
history projection, fault admission, and evidence import do not move service semantics into generic fabric adapters.
`molten reliability generate --profile PROFILE.json --plan PLAN.json --metadata METADATA.json` emits the bounded
product plan and its canonical profile/plan references; identities are measured, not guessed by an external JSON hasher.
`molten reliability adapter --request REQUEST.json --response RESPONSE.json --authority-root ROOT --client-key KEY.json`
performs one authenticated public operation using explicitly provisioned controller authority and client key.
The request schema is `onixos.live-client.v1`, with `phase` (`setup`, `invoke`, `recover`, `final-read`,
or `teardown`), `run_id`, numeric socket `endpoint`, optional `operation`, and bounded `deadline_ms`.
An invocation operation carries `id`, `process`, `function` (`read` or `write`), `object_key`, and a tagged
integer/null `value` for writes. The endpoint protocol is one bounded newline-delimited JSON request and response
per TCP connection. The response repeats schema/run/endpoint and logical `operation_id` (plus supplied `attempt_id`),
and carries `outcome`, `value`, and optional diagnostic. The request embeds the exact product profile.
Only an explicit pre-effect denial may be `fail`; lost acknowledgements, malformed responses, identity mismatches,
timeouts, and disconnects remain `info`. The adapter never retries writes implicitly.

The actual service must be assembled from an admitted active group, exact seven-port bindings, capability-rooted
durability, time/entropy, and provisioned peer transport sessions. A local native callback host does not supply
this network coordination service. Possessing matching reference strings cannot replace provisioning or authority.
The disposable profile remains non-production. A native-service readiness receipt must not be issued before the
real public endpoints and their admission chain exist.

The experimental coordination issuer is separate from startup source trust and the native local-host grant.
`molten reliability provision --state-root ROOT --operator-key OPERATOR.json --policy POLICY.json --grant GRANT.json
--probe-key PROBE.json` installs a real signed operator policy and grant only into an unprovisioned protected root.
The operator explicitly supplies independently selected keys as JSON arrays of 32 bytes; there is no daemon
self-trust or implicit production issuer. Policy limits nodes, groups, source cohorts, operations and lifetime.
The grant signs exact membership, seven port/profile bindings, namespace, timer bounds, peer/session identities,
configuration, generation, client public key and shared client scope, plus a distinct purpose-bound probe public key.
Protected policy/grant/currentness is revalidated before resource effects. Server probe keys are not controller client keys.
Controller authority roots contain the independently pinned operator public key and signed policy/grant;
they need not contain server probe secrets. Client invocation signatures (`live-client-invocation-v2`) bind the
unchanged request, scope, nonce and `fence_term`; every admitting host consumes the nonce replay marker durably
before effects. Forwarding retains the original signed request. A signed write executes only on the leader of its
`fence_term`, so a replay in that term meets the leader's marker and a replay after failover meets a later term;
the in-repo adapter signs writes with the term an unchallenged probe reports. A `Teardown` stops only the host its
signed endpoint names. A quarantined replica fail-stops the host after an uncertain answer. Non-claims: the unsigned
probe term is advisory (a wrong term only gets the write denied before any effect), and replay protection depends on
durable nonce storage on each term's leader; losing that node-state directory loses its markers.

For the named three-node experimental configuration recipe, run
`molten reliability experimental-config --input RECIPE.json --out COHORT.json`.
The input explicitly supplies actual group/workload/registry definitions, the installed seven-port binding corpus,
operator scope, per-node signed source/capability references, independent keys, nonzero sockets, and storage locators.
It emits three serializable service configurations, unsigned policy/grants for separate operator signing, and
independently derived `readiness_admission` expectations; generating the recipe grants no effect authority.
`molten reliability mechanism-profile --input MECHANISMS.json --out PROFILES.json` exports only the admitted
transport/protocol/time/durable namespace mechanism bundle. Neither command creates implicit trust.
The durable store admits `buffered` and `machine-loss`: the live Raft port appends log mutations buffered and
acknowledges or commits them only after its `machine-loss` `FlushLog`; a store lacking either level denies the
append or the flush, and the host fail-stops.
After explicit policy review and provisioning, the actual service lifecycle is
`molten reliability service init|serve|status|stop --state-root ROOT`.
Serve runs actual Iroh peer transport, rooted Redb recovery, admitted timers, the scoped live replica, and the
bounded public socket. The endpoint descriptor is published as `ROOT/coordination-endpoint.json` after bind.
The host publishes its state (`ROOT/coordination-active.json`: running, stopped or failed) and the endpoint
descriptor, and `stop` publishes its request (`ROOT/coordination-stop.json`, bound to the serving process instance),
by atomic replacement: a synchronized stage in the root is renamed onto the leaf, so a concurrent reader sees the
previous or the new document, never a truncated one. The serve loop polls the stop request every 100 ms; a request
that does not parse is no request for that poll, and after ten consecutive such polls the host fails with the parse
error. After publishing its request, `stop` waits up to 10 s for the host to publish `stopped`.
Outbound Raft frames egress from one persistent Iroh client endpoint (`ClientEndpoint`) bound once to the node's
explicit `client_bind_addr` and owned by `ReplicaTransportPort`; each send dials and closes only its own connection
within the transport timeout, so a send to a stopped voter never makes the next voter's send rebind that address.
A closed endpoint is rebuilt with a bounded bind retry that fails as a classified transport failure.
Each send binds the endpoint first; its dial (connect and handshake) is then bounded by a quarter of the transport
timeout (`ReplicaSendBounds`), apart from its exchange, which keeps the whole timeout. A stopped voter's send fails
as a tolerated transport failure at the dial bound; after two failed dials in a row the voter is not dialled again
until one transport timeout later. A local bind failure never counts against a voter.
The native node unit remains the separate current source/startup prerequisite; process faults target the real
coordination unit, not only the local callback host.

`molten reliability verify-readiness --state-root ROOT --node-id ID --source-binding-ref REF
--startup-receipt ROOT/startup-receipt.preserves --health-receipt ROOT/onixos-health.preserves --endpoint-proof SELECTOR.json`
validates current signed source binding, canonical startup/health/current-run lock, then sends a fresh random nonce
to the actual public endpoint. The separate `probe` phase returns a dedicated-key signed current-state observation,
not a caller-marked success. The verifier checks purpose, endpoint/group/session/generation/source identities,
actual ready state, and rechecks both protected grant and current run after the response. The endpoint selector
(`molten.coordination-endpoint.v1`: node_id, endpoint, run_id, profile) supplies no trust and must match signed config.
Only experimental readiness can result. `production_admitted` is read from the live Raft production-admission
decision: the bound denial, or the node's pinned admitting decision re-derived on its own startup source binding.
Offline intake accepts the denial, or an admitted proof only when its own production-admission source re-derives that
receipt on the binding the independent challenge names; it rejects any other claim.
The verifier persists `ROOT/onixos-readiness-challenge.json` before sending the nonce, and returns the full
public `signed_probe` alongside its canonical `probe_ref`. Offline intake requires a readiness map for every endpoint:
the independently admitted probe key/state from the recipe, separately retained pre-send Challenge, and the complete
actual verifier output. It never builds expected nonce/key/state merely by echoing the returned proof.

ChaosControl semantic-history v2 uses tagged values (`{"type":"integer","value":7}` or `{"type":"null"}`),
one controller's event ordering and monotonic time, and the actual retained source artifact's `blake3:` identity.
The checker shell invokes `semantic-history-contract check HISTORY REPORT`, followed by
`semantic-history-contract validate HISTORY REPORT`; a zero exit does not imply a valid verdict.
Pending histories, exhausted bounds, absent post-heal endpoint reads, checker disagreement, or incomplete teardown
cannot become passing live evidence. Every endpoint must supply a final public read after readiness and stable membership.
Simulation, NixOS VM, ChaosControl KVM, and OnixOS live receipts remain distinct evidence classes.
Clock, durability, Byzantine, locks, queues, transactions, production readiness, and release eligibility remain unsupported.

`molten reliability check --checker CHECKER.json --history HISTORY.json --work-root EXISTING_DIR --report REPORT.json`
executes both checker operations. The checker configuration names its absolute executable path, measured
`executable_blake3`, immutable `checker_ref`, `timeout_ms`, and `max_bytes`. On Linux, the runner snapshots
a regular executable of at most 128 MiB, seals and measures that image, then runs both operations from it.
A changing file cannot replace the image between the two actions. Sealing unavailable or a digest mismatch
fails closed. The executable digest does not measure its interpreter or runtime dependencies; select those
through the admitted checker cohort. The dedicated work directory is opened once as a capability.
`molten reliability import --expected EXPECTED.json --evidence EVIDENCE.json --checker CHECKER.json
--work-root EXISTING_DIR --ledger LEDGER --receipt RECEIPT.preserves` recomputes the report before import;
an optional `--reference-checker CONFIG.json` must likewise execute to support a supplied reference report.
The reference must name a different checker reference and measured executable digest. The primary run retains
`report.json` in the work root; the reference run retains its report under a newly created `reference-checker/`
subdirectory. Reusing an executable under another reference, or reusing that subdirectory, denies before either run.
Distinct executable bytes are not a substitute for an independently reviewed checker cohort.
The expected input contains the original product profile and operation plan, exact identity map/endpoints,
independently selected `fault` inputs, and finite event, witness, and recovery bounds. A caller's
unexecuted checker report is insufficient.
The importer's absolute bounds are the register profile admission caps exported by
`molten-reliability-model-core::profile` (`MAX_EVIDENCE_EVENTS` 131,072 events, `MAX_EVIDENCE_BYTES` 128 MiB,
`MAX_RECOVERY_TIMEOUT_MS` one hour, `MAX_ENDPOINTS` 64), which `config/live-reliability/contracts.ncl` states
too, so every admitted profile can import. A value beyond a cap denies as `Bounds`; a per-run bound above the
admitted profile's own bound denies as `Identity`. The checker's `max_bytes` takes the same 128 MiB cap, and
both checker reports must fit the witness bound. History, report and receipt references project at most
`evidence::EVIDENCE_VALUE_BUDGET` JSON values (29 per admitted event plus 64 Ki), not the 100,000 other
canonical projections keep. The CLI reads `EVIDENCE.json` under `evidence::max_input_bytes` of the admitted
`evidence.max_bytes`, 2 × (3 × `max_bytes` + 1 MiB): a history and two reports of at most `max_bytes` each plus
1 MiB of records, doubled for pretty-printed JSON. A retained `history.json`, each `report-*.json` and
`check --history` are read under the single-document bound `evidence::max_document_bytes`, 2 × `max_bytes` +
1 MiB (for `check`, the admitted checker's `max_bytes`), and the reports together under twice that. Other inputs
keep the 16 MiB frame.
Import stores a canonical external-evidence receipt and prints bounded operator status; it grants no authority.

Each final recovery row binds `endpoint`, `attempt_id`, tagged `value`, `ready`, `ready_event`,
`stable_membership_event`, `stable_membership_observations`, `stable_membership`, and `elapsed_ms`.
The referenced `ready` and `stable-membership` lifecycle event indices must precede that endpoint's planned
final read. Elapsed time derives from controller monotonic event time rather than a supplied success marker.
Fresh `stable-membership` samples must span at least `fault.profile.stable_membership_ms`;
the final read must complete within `fault.profile.final_read_deadline_ms` of the later of readiness
and the last referenced sample. This bounds the observed samples, not continuous membership.
Fault evidence separately binds selected/applied/observed event indices and healed/recovered lifecycle indices.
In `EXPECTED.json`, `fault.profile` is the typed policy selected for the run; `fault.effect_ref` must be
`null` or omitted for `no-fault`. For a restart or partition, the operator must independently verify the
provider effect record against the selected policy and supply its exact content reference. The importer
does not infer the actual partition sides from a mechanism label. It verifies that both effect stages
bind that reference, that apply-to-heal spans the declared disruption within the heal deadline, and
that heal-to-recovery stays within the recovery deadline.

For authoring, [`profile.ncl`](../config/live-reliability/profile.ncl) takes the measured product identities and the
cohort's public endpoints.
Pass the resulting `endpoints` and explicit millisecond bounds to `no_fault`, `process_restart`, `snapshot_catch_up`,
`temporary_partition`, `majority_stop`, `vm_reboot`, `vm_power_loss`, or `disk_loss` in
[`faults.ncl`](../config/live-reliability/faults.ncl).
A restart, catch-up restart, VM reboot, VM power loss or disk loss also takes `{ endpoint, down_ms }`; a partition takes
`{ left, right, duration_ms }`; a majority stop takes `{ endpoints, down_ms }`, a strict majority of distinct cohort
endpoints that leaves at least one survivor. Cohort members are Cloud Hypervisor guest VMs: a VM reboot is a guest
`systemctl reboot`, and a VM power loss SIGKILLs the host's `cloud-hypervisor-<vm>` unit and holds it stopped for
`down_ms` before starting it again. Either heals only when the guest returns under a new boot id. A disk loss keeps the
generic bounds; `cohort-campaign.ncl` aims it at `deployment.disk_loss_node` (default: the first host).
Export the chosen value into `fault.profile`.
The contract rejects a disruption longer than the heal deadline. Every bound stays within 120 000 ms, except that
a VM reboot's or power loss's heal deadline may reach 600 000 ms and a snapshot catch-up restart's heal deadline may
reach 3 600 000 ms (`MAX_CATCH_UP_HEAL_DEADLINE_MS`). The catch-up restart is a `process-restart` marked
`snapshot_catch_up = true`: its member stays down for the whole fault phase, so its disruption grows with the
workload (620 s at R5). No other restart may carry the mark or that deadline; its hold (`down_ms`) and other bounds
stay within 120 000 ms. Campaign admission, the driver and the importer admit a catch-up restart only over a plan with
more fault-phase writes than the 2048-entry snapshot threshold (`fault::admit_plan`), and the importer denies any
other as `Fault`. A majority-stop import also requires some write invoked after the stop to complete before heal,
with none of those writes acknowledged. The contract supplies neither an effect reference nor provider permission. The
[authoring fixtures](../config/live-reliability/fixtures/fault-authoring.ncl) are synthetic;
`nix build .#checks.x86_64-linux.live-reliability-profiles` checks their accepted exports and expected denials.

The terminal history event must be a `teardown` lifecycle observation as well as a completed teardown fact.
`molten reliability compare --profiles PROFILES.json --report REPORT.json` retains environment, adapter,
fault mechanism, time source, checker, finite verdict, and non-claims for every profile without merging them.

The OnixOS disposable runner is `nix/live-reliability.nix` (`lib.x86_64-linux.moltenLiveReliability`) in OnixOS
`05fe8ac8`. OnixOS is private, so it is not an Aspen flake input and no `checks` output needs it
([boundary](reproducible-dependencies.md#onixos-live-reliability-rail)).
[`nix/live-reliability/campaign.nix`](../nix/live-reliability/campaign.nix) binds it as the function
`legacyPackages.x86_64-linux.moltenLiveReliability { onixosSource, onixosRevision, onixosNarHash, moltenRevision }`:
three Molten VMs and one controller on one KVM host. Run it explicitly with
`scripts/live-reliability-campaign.sh --out DIR [--onixos-source PATH]`. The campaign selection is
[`campaign.ncl`](../config/live-reliability/campaign.ncl): the register profile over the cohort's public endpoints
and one temporary partition of the first member from the other two.

- **Producer.** `moltenPackage` is `packages.x86_64-linux.molten-startup-source-binding`, the exact signed runtime
  binding (`out` of `molten-nix-source-binding-v2`; its build attestation never enters a guest). A build-only key
  signs that output's Nix path-info fingerprint and is discarded
  ([`live-reliability-sign-binding.py`](../scripts/live-reliability-sign-binding.py)); each guest imports the
  signature with `nix store copy-sigs`, and every node's `source-gate-trust.json` names that output, the build-time
  public key and the binding, policy and profile refs.
- **Authority.** The runner generates every key inside the run and keeps each secret on its owner: a node holds only
  its own `probe.key` and `transport.key`, the controller only `client.key`, and every VM the campaign issuer
  `operator.key`. Every VM receives all public keys in `/run/live-authority/public/keys.json`
  (`onixos.live-public-keys.v1`). `molten reliability live-authority --cohort COHORT.json --keys DIR (--node NAME |
  --controller) --out DIR` admits that manifest, admits each secret the host holds only as the key published for its
  slot, lowers the `molten.live-cohort.v1` document from public keys alone at the deriving host's own wall time, and
  writes the unsigned `policy.json` and `grant.json`. A node also writes its own `probe-key.json`,
  `transport-key.json` and `readiness-admission.json`. The controller writes, per member, a `probe-key.json` that
  names only that member's probe public key (`molten.live-probe-public-key.v1`). `molten reliability provision`
  (`authority::provision`) signs both inside each authority root. A client root keeps no probe secret, so it verifies
  but can never sign a readiness probe. OnixOS supplies every consuming unit: `molten-coordination-authority`, the
  native `molten-node` (`node run`, `node status`), `molten-coordination-transport`
  (`molten reliability transport-key`), `molten-coordination-init`, `molten-coordination`, and the controller's
  `molten-client-authority`.
- **Hook.** `molten reliability generate` and `molten reliability adapter` serve OnixOS `onixos.live-client.v1`
  unchanged; the rail's run scope is the cohort's `run_id`. The profile's `semantic.workload_profile` and
  `semantic.profile_id` are Molten's canonical reference of the register profile, which `import` requires.
- **Readiness.** Before the workload each node retains `readiness/<node>.json`
  (`molten.live-readiness-observation.v2`): the grant-derived readiness admission, the node-persisted pre-send
  challenge and the complete `verify-readiness` output. The runner reads the admission once, before the workload, so
  it states it as both the setup and the post-recovery admission.

The script retains the campaign's `live-reliability/` tree: operation plans and product metadata, control/fault
histories and checker reports, BLAKE3-bound actual fault effects, public keys and key-isolation observations,
readiness artifacts, recovery observations, teardown and the campaign receipt. Next to it are `campaign-inputs.json`
(the OnixOS revision and NAR hash, the Molten revision and the profile reference) and the operator import inputs. It
then runs `python3 "$ONIX_SOURCE/tools/live-reliability/verify.py" live-reliability --checker CHECKER --b3sum B3SUM`,
`molten reliability intake`, `check` and `import`, and records the outcome in `summary.json`. The operator identities
are `molten-build` (the binding ref), `deployment` (the cohort document), `onixos-native-service` (OnixOS
`modules/molten-node.ncl`), `service-profile` (the coordination settings) and `artifact` (the product executable the
rail measured). The campaign is single-host, disposable and experimental: its keys and source trust are not
production trust, and it proves no production admission, release eligibility or multi-host behavior.

### Guest cohort campaigns

`molten reliability campaign --config CONFIG.json --out DIR [--dry-run]` replaces the VM rail for the production
cohort. That cohort runs as Cloud Hypervisor guests, one or more per physical host, on per-host routed subnets that the
controller reaches over static routes. The selection is `molten.live-cohort-campaign.v1`, authored with
[`cohort-campaign.ncl`](../config/live-reliability/cohort-campaign.ncl). Every address, ssh target and VM unit name in
it is deployment configuration.

The driver admits the selection before any effect:

- denial mode only;
- 3 or 5 guests;
- endpoints bound to their guest addresses;
- closed character sets for every token it renders into root ssh.

It then refuses to start while any guest holds a residual fault table or an inactive unit. Next it generates the plan
and signs every operation as `molten reliability adapter` does, recording semantic history v2. It injects one fault,
then takes the readiness observations and the final reads. It retains `live-reliability/` in the shapes `intake`
reads, and runs `intake` and `import` on it. Every ssh action goes into `effects.jsonl` (host, guest or VM-host target,
command, exit, stdout BLAKE3).

The fault mechanisms leave the physical hosts' own services alone:

- **`process-restart` and `majority-stop`:** in-guest `systemctl kill -s SIGKILL`, then a stop for the hold.
- **`temporary-partition`:** an `inet molten-fault` table inside each guest that drops member-to-member UDP only. The
  hosts' FORWARD path is untouched, so the controller keeps reaching every public endpoint.
- **`vm-reboot`:** `systemctl reboot` in the guest, healed when it returns with a new boot id.
- **`vm-power-loss`:** `systemctl kill -s SIGKILL` of the guest's `cloud-hypervisor-<vm>` unit on its physical host,
  then a start, healed when the guest returns with a new boot id.
- **`disk-loss`** (Cairn change `add-live-disk-loss-campaign`): the `process-restart` kill and stop, then, once the
  process is gone and the unit inactive, `rm -rf` of exactly the member's Raft namespace,
  `<state root>/ledger/coordination/fabric-durability.redb` and `<state root>/ledger/coordination/snapshots` (the
  files the full-cohort reset deletes; identity, grants and authority stay), then a start after `down_ms`. The
  member rebuilds (`recover-single-member-disk-loss`), and its unchallenged probe reports `rebuild = rebuilding`,
  then `rebuilt` (advisory and unsigned). The effect record states the PIDs, the paths targeted and removed, and the
  rebuild. A wipe that left any of the namespace or found no store, or a member that never reported a rebuild, is
  `fault-not-applied`; a rebuild never reported finished is `fault-not-recovered`. Either fails import, which binds
  the same facts, and a bounded-live-valid run is evidence for the `single-member-disk-loss` class.

Recovery follows four rules (Cairn change `harden-live-cohort-campaign-recovery`):

- **Pre-effect routing.** A follower that observes no leader, records itself as leader while it is not, or cannot
  open a connection to the leader it observes (a follower keeps a dead leader until its own election timer fires)
  answers `leader-not-observed`, `leader-not-current` or `leader-unreachable` as a definite pre-effect denial
  (`fail`), never `info`: nothing reached a leader. Replay checks never count these as a judged replay.
- **Bounded retries.** An operation whose attempt was denied before any effect, or a read that came back `info`, is
  retried as the next attempt of the same logical operation (`retry_of_attempt` binds the previous attempt). Each retry
  waits one probe interval, stays in its process's wave slot, ends after `evidence.max_attempts_per_operation`
  attempts or once `recovery.timeout_ms` has passed since the first, and an `info` read is retried only while its
  endpoint names a leader that itself answers a probe. A write that came back `info` is never retried: until the pinned checker's
  treatment of an uncertain write and its retry as independent possible effects is confirmed, its first outcome
  stays final. Final reads retry the same way, and intake builds each endpoint's recovery row from its last attempt.
- **Ready on a known leader.** An unchallenged probe also answers the leader the node observes (`leader_id`,
  advisory and unsigned). The driver declares `ready` only after every endpoint names the same cohort member as
  leader in the same term, for the admitted number of rounds over at least `max(stable_membership_ms, 4000 ms)`, one
  maximal election of the deployed cohort; any term or leader change restarts the count. The post-phase checks of the
  replay, membership-probe and runbook phases use the same agreement. Evidence still rests on the signed readiness
  probe.
- **Boot-cycle readiness.** A guest boot issues a fresh grant. After a `vm-reboot` or `vm-power-loss` the driver
  reads the target's readiness admission again, and each `readiness/<node>.json` states the `setup_admission` and the
  post-recovery `admission` that readiness verified against. Intake accepts only this v2 shape; the probe key, group,
  membership, generation and transport session must equal the setup's, and only the boot-cycle target may carry a
  new grant and the bootstrap bound to it.

`vm-power-loss` recovers without an operator only where the guest's node daemon classifies the interrupted run and
restarts (`uncleanRestart = classify`, which requires every adapter's crash class to be established). Otherwise the
node daemon's restart after the power loss is an operator step, and the campaign states `fault-not-recovered`.

Other scenarios retain transcripts that the driver admits only when every check holds:

- `stale-epoch-replay`: a captured signed write replayed after failover and restart;
- `membership-probes`: a non-member grant, a substituted membership and a foreign teardown;
- `operator-recovery`: cold restart, grant renewal, rollback and roll-forward;
- `resource-soak`: 1 Hz `systemctl show` samples judged against finite unit limits.

Every run also retains its admitted selection as `selection.json`, whose digest its summary names as `selection_ref`.

The `snapshot_catch_up` workload in [`campaign.ncl`](../config/live-reliability/campaign.ncl) carries more fault-phase
writes than the 2048-entry snapshot threshold; the cohort's `snapshot_catch_up` selection pairs it with the catch-up
restart, which is refused over any plan with fewer. `--dry-run` drives an in-memory guest cohort and contacts no host;
its summary says `mode = "dry-run"` and classifies the run `dry-run-complete` or `dry-run-incomplete`, never a
`bounded-live-*` class. `molten reliability evidence-bundle` assembles a
`molten.production-evidence-bundle.v1`, whose `evidence.<class>` ref is the BLAKE3 of the canonical bundle. It refuses
dry-run summaries, and it re-judges every run from its retained files against the environment declaration's keys:
the run's scenario comes from the `selection.json` its summary binds by digest, a workload run's `live-reliability/`
tree and `import-inputs/` re-run intake and import to `bounded-valid` with readiness verified under the declared probe
keys, a replay's requests verify under the declared client key, a replay, membership-probe or runbook transcript
re-runs its validator against its selection, and a soak's samples are re-evaluated against its selected bounds. A run
must be of a kind its class admits (`campaign::classes`); a summary alone is refused. No campaign or bundle grants
production admission.

## Non-claims

<!-- r[impl molten.modularity.fabric_boundary.final_checks] -->
<!-- r[impl molten.modularity.fabric_boundary.final_checks.claims] -->

This boundary does not prove live transport correctness, durable storage, clock accuracy, entropy quality, authority correctness, simulation parity, or release readiness.
A canonical receipt records bounded supplied facts only.
