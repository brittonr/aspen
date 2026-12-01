# ChaosControl guest node contract

This is the Aspen side of the three-VM cohort in [ChaosControl #19](https://github.com/brittonr/chaoscontrol/issues/19) and [Aspen #40](https://github.com/brittonr/aspen/issues/40). Each single-vCPU guest runs one admitted Molten Raft node. ChaosControl owns the wrapper, the network and disk mapping, fault application, campaign scheduling, retained evidence and replay. Molten is Aspen's codename, and the `molten` identifiers below are literal.

The contract is profile `chaoscontrol-three-guest-raft-v1`. The input schema is `molten.chaoscontrol-guest.v1`, and the closure manifest schema is `molten.chaoscontrol-guest-closure.v1`.

## Entry

The guest node is the `molten` library test executable, built in release mode with the `chaoscontrol-conformance` feature. In the guest image it is at `/molten/bin/molten-guest-node`. Run it as:

```sh
/molten/bin/molten-guest-node --exact fabric_consistency::raft::live_process::guest::chaoscontrol_guest_node \
  --nocapture --test-threads=1
```

If no guest launch is selected, the entry returns at once and libtest exits 0. Ordinary test runs therefore see a no-op.

The entry does not use the same-VM live-process harness:
- no shared run directory;
- no `start`, `checkpoint`, `partition`, `restart-start` or `stop` files;
- no endpoint files.

## Inputs

A launch takes five values. Supply them either as environment variables or as kernel command-line tokens, never both. A partial set, a mixed set, an unknown `molten.guest.*` token, a duplicated token, or a relative or non-normalized path is rejected with status 2.

| Environment | Kernel command line | Value |
| --- | --- | --- |
| `MOLTEN_GUEST_INPUT` | `molten.guest.input=` | Absolute path of the cohort input JSON |
| `MOLTEN_GUEST_ID` | `molten.guest.id=` | ChaosControl `vm_id`, which equals the member's `guest_id` |
| `MOLTEN_GUEST_MODE` | `molten.guest.mode=` | `fresh` for the first start; `recover` after a ChaosControl kill |
| `MOLTEN_GUEST_DATA` | `molten.guest.data=` | Absolute existing directory on the guest's persistent device |
| `MOLTEN_GUEST_FIRST_SEQUENCE` | `molten.guest.first_sequence=` | First `source_sequence`, at least 1; on `recover`, the next unused sequence |

The node keeps its Redb state under `<data>/molten-guest`:
- `fresh` requires that directory to be absent;
- `recover` requires it to be present.

Before exec, the wrapper must bring up `lo` and `eth0`, with `eth0` set to the member's address. For example, `vm_id` *n* gets `10.0.0.(n+1)/24`.

### Cohort input (`molten.chaoscontrol-guest.v1`)

One JSON file is shared by every guest and by the intake. It is limited to 64 KiB, and unknown fields are rejected.

| Field | Contract |
| --- | --- |
| `schema`, `profile`, `key_profile` | `molten.chaoscontrol-guest.v1`, `chaoscontrol-three-guest-raft-v1`, `disposable-experimental` |
| `members` | Exactly `node-a`, `node-b` and `node-c`, in that order. Each member has a distinct `guest_id` no greater than 63, and a distinct explicit unicast `address` `IP:PORT` with a nonzero port. Unspecified, multicast, link-local and scoped addresses are rejected. Each also has a distinct, nonzero `secret_key` of 64 lowercase hex digits. |
| `client` | The member that proposes the requests while it is the observed leader |
| `requests` | 1–4 distinct labels made of `[a-z0-9-]`, each 1–64 bytes long. The request and command refs are canonical hashes of each label. |
| `tick_millis` | 50–10,000. It is the Raft timer tick. The heartbeat is 1 tick. A send round is bounded by 4 ticks and at least 1 s. The election timeout is randomized between the fewest whole ticks longer than 2 × (send bound + heartbeat) and twice that many: with 200 ms ticks and a 1 s send bound, 13–26 ticks; with 77 ms ticks, 28–56. A leader re-arms its heartbeat only after its send round. A peer that never completes its dial costs a round at most a quarter of the send bound, but a connected peer that stalls its exchange holds the round for the full send bound, so while such a peer stalls followers hear from the leader once per send bound plus heartbeat. While a node's round blocks, the other nodes' election timers keep running. A shorter election minimum would let a follower time out between heartbeats and, with no PreVote, depose a healthy leader, and would let the other nodes' timers expire during a candidate's blocked round so that elections restart together and split the vote. The guest derives these bounds from the tick, so no input can request weaker ones. Explicit node startup checks the same rule, plus the maximum and the time profile's duration cap, before it opens durable state. |
| `run_millis` | At least 20 ticks and at most one hour. Each process incarnation runs this long, then stops. |
| `protocol` | The ChaosControl `ProtocolProfile`. `admit()` must accept it. It needs exactly one participant per member `guest_id`, each with `generation` 1, the Raft group's service generation. |
| `workload` | The ChaosControl `SmrWorkloadProfile`. It must pass `admit_profile`, use `lossless` observation and admit at least as many commands as there are requests. `initial_state_ref` must be the empty application state `guest_initial_state_ref()`, the canonical hash of `<live-cluster-application-state-v1 []>`. |

Member keys are generated per campaign. They are disposable experimental keys and are shared through this file, so they prove no key secrecy between guests and carry no operator or production trust. Each member uses two keys:
- its `secret_key` as the Iroh listener key;
- a dialing key derived as BLAKE3 `derive_key("molten.chaoscontrol-guest.dialer-key.v1", secret_key)`.

Every guest derives every peer's endpoint descriptor from this file. A guest whose own bound listener differs from its derived descriptor is rejected with status 2.

A non-loopback member address enters through `EndpointCapability::with_unicast_bind`, which exists only in test builds such as the guest executable. Non-test code reaches a non-loopback bind only through an operator-signed `UnicastBindAdmission` in a live service transport configuration (`admit-live-service-unicast-binds`); every other non-test capability stays loopback-only. The guest capability admits exactly one explicit unicast IP: listeners bind it on a fixed port, and clients bind it on any port. Unspecified, loopback, multicast, 255.255.255.255, IPv4 or IPv6 link-local and IPv4-mapped IPv6 addresses are rejected, and explicit endpoints never request router port mappings. Capabilities without either admission keep the cross-process Iroh profile loopback-only.

`chaoscontrol::conformance::cohort::tests::fixture_input` is a complete example input.

## Phases

The node never waits for an external signal. ChaosControl's schedule drives every fault: it applies partitions on the network fabric, and kills and restarts the `molten-node` process.

1. **Admit.** Read and validate the input, check the data directory against the mode, bind the listener, and derive the peers. Any failure here exits with status 2, before any durable effect.
2. **Start.**
   - `fresh` opens new Redb state.
   - `recover` reopens the retained state and replays the committed log into the application.
   - The node emits `ready`, and on recover also `reopen`, before peer ingress.
3. **Serve until `run_millis`.**
   - The node handles timer events and authenticated peer frames as they arrive.
   - On a fresh start, the client fires one immediate election timeout. Later elections come from timers.
   - While it is leader, the client proposes each unproposed request. Once all requests are committed, whichever member is leader issues a linearizable read, at most once per term until one completes in that process. The read is a cohort-level fact (some `read` record), not a per-participant completion condition.
   - Every request that the application handler applies is exported.
4. **Stop.** Emit `terminal`, drain the listener and close the node.

## Outputs

Each record is one stdout line, `molten-guest-v1 <compact JSON>`. Lines are at most 64 KiB, and other lines (libtest's own) are not records. The `record` tag selects the shape:

| `record` | Fields | Meaning |
| --- | --- | --- |
| `ready` | `node_id`, `guest_id`, `mode`, `input_ref`, `endpoint_ref`, `workload_profile_ref`, `profile` | Admitted and bound. `profile` equals the input `protocol`. |
| `reopen` | `recovery_ref`, `term`, `commit_index`, `last_applied`, `is_rejoining` | Recover only: the reopened local state |
| `leader` | `term` | This node observed itself leader in a new term |
| `transport-loss` | `term`, `failures` | A send round lost envelopes. This is observed loss, not fault attribution. |
| `observation` | `envelope`, `apply` | One committed apply (below) |
| `read` | `request_ref`, `term` | The client's linearizable read completed |
| `horizon` | `reopen_term`, `term` | Recover only: the node advanced past its reopen term as a voter |
| `terminal` | `status`, `exported`, `dropped`, `denied`, `term`, `commit_index`, `last_applied`, `role`, `listener_cleanup`, `abandoned_sessions` | Final record, emitted after teardown. `status` is `complete` or `incomplete`, and `dropped` is always 0. `listener_cleanup` is `clean`, or `failed` when ingress shutdown or listener drain failed. `abandoned_sessions` (0 or 1) counts the peer session that ingress shutdown cancelled mid-exchange and retired so the listener could drain. It is never counted as a completed exchange, and nonzero means a peer vanished or stalled mid-exchange at the end of the run. |

### Observation format

`envelope` is a ChaosControl `ProtocolObservation`:
- `profile_ref`, `participant_ref`, `producer_ref`, `guest_id` and `generation` come from the profile participant whose `guest_id` is the launch id.
- `source_sequence` starts at `MOLTEN_GUEST_FIRST_SEQUENCE` and increases by 1 per observation.
- `projection` carries the inline bytes of the serialized `ChainObservation`, and `projection_ref` is `chaoscontrol_smr::observation::projection_ref(bytes)`.
- `scheduler_ref` is `""`; the VMM binds it.
- `dropped` is 0.
- The serialized envelope is at most 4,000 bytes, which is one hypercall page.

`apply` is the Molten `ApplyBinding`: group, participant, operation, command and packed command bytes, lifecycle generation, application receipt and the same `ChainObservation`.

The chain is built as follows:
- `event_sequence` equals `source_sequence`.
- `command_index` is the 1-based position in the actual handler's applied sequence. The leader no-op is not a command.
- `application_state_ref` is the handler state after that command.
- The receipt is the application port's `ApplyCommitted` evidence.

On recover, the node does not export again the commands it replays from its retained state, up to the `MOLTEN_GUEST_FIRST_SEQUENCE − 1` observations its earlier incarnations exported. Replaying a retained command is not a new commit, and ChaosControl's chain oracle (its requirement `chaoscontrol.smr_chain.duplicate_rollback`) reports a replica that repeats an older command index after its highest one as rollback. A replayed command that was never exported is exported, and the first new observation must link to the last exported one, so the recovered chain must still equal the fresh chain.

When the retained state replays fewer commands than were exported, for example under a lying write cache, the node resumes export one command earlier. It exports the last retained command again with identical facts, below the replica's highest exported index, so the oracle reports rollback even when only the newest exported command was lost. With nothing retained, the first command the node applies again is exported. Below the highest exported index it is a rollback, and with different facts it is a changed observation. The only undetected case is losing the single exported command and applying it again with identical facts.

`conformance::cohort::validate_guest_observation` checks one record the way the intake will:
- the scheduler binding is empty;
- the sequence matches the chain event;
- every other field passes the pinned `wire::validate` once a scheduler ref is supplied.

The pinned `ProtocolObservation::admit` rejects an empty `scheduler_ref`, so the VMM must bind it before any admission.

## Exit status

| Status | Meaning |
| --- | --- |
| 0 | The bounded run finished. This participant applied every request, and on recover it reached its horizon. |
| 2 | The input or launch was rejected before any durable effect |
| 3 | The bounded run finished incomplete |
| 4 | Runtime failure: an effect failed, durable capacity was exhausted, ingress failed, or teardown failed (`terminal.listener_cleanup` is `failed`) |
| 101 | Libtest panic, a harness defect |

ChaosControl treats the final drain as complete only when the guest exits 0, `terminal.dropped` is 0, and `terminal.exported` equals the number of relayed envelopes.

## Closure package

`nix build .#molten-chaoscontrol-guest` produces the following (x86_64-linux):

| Path | Content |
| --- | --- |
| `bin/molten-guest-node` | The executable. Source, vendored crate and toolchain store paths are remapped and refused as references. |
| `closure/store-paths.json` | Every runtime store path (`closureInfo` of the executable) with its NAR BLAKE3 and size |
| `image/molten-guest.cpio` | Deterministic newc archive of that closure, plus `/molten/bin/molten-guest-node` and `/molten/closure.json`. Concatenate it after the wrapper's init cpio. |
| `manifest.json` | BLAKE3 refs and sizes of the binary, image and closure; the source NAR BLAKE3 (`source_ref`); `source_revision`; the profile, entry, vCPU count and non-claims |
| `manifest.sig`, `signing-key.pub` | Raw ed25519 signature over the exact `manifest.json` bytes, and its public key |

The signing key is generated inside the build and discarded. It is disposable experimental trust, per operator decision 3. Every manifest makes these non-claims: `production-trust`, `operator-trust-root`, `signing-key-custody`, `guest-execution`, `campaign-qualification` and `snapshot-backed-replay`.

`source_revision` is the flake's git revision. A path or dirty build records `unavailable`, which remains a preflight blocker.

`checks.chaoscontrol-guest-closure` remeasures the package offline:
- it verifies the signature, and checks that a tampered manifest fails;
- it rehashes every artifact;
- it lists the image members;
- it runs the executable from its own closure, both unselected (status 0) and with a rejected launch (status 2).

The kernel is ChaosControl's own `net-vmlinux` at the ChaosControl revision the campaign runs. Aspen records it as a `molten.chaoscontrol-guest-kernel.v1` binding: that revision, attribute `net-vmlinux`, and the BLAKE3 of the `vmlinux` file.

`bounded_client::verify_guest_closure`, `decode_guest_kernel`, `guest_source_bindings` and `guest_dependencies` fill `GuestDependencies` from those artifacts. An empty `guest_dependency_blockers` is preflight only.

## Importing guest-execution bundles

`molten test chaoscontrol import-guest` (built with `chaoscontrol-conformance`) imports one signed bundle that ChaosControl's `guest-execution-bundle export` wrote. It is a separate evidence class; `molten test chaoscontrol import` still admits only `instrumentation/bounded-instrumentation`.

```sh
molten test chaoscontrol import-guest --source-root SRC --expected expected.json \
  --closure-manifest manifest.json --closure-signature manifest.sig --closure-public-key signing-key.pub \
  --trust trust.json --trust-signature trust.json.sig [--replay-verdict replay-verdict.json] \
  --bundle-root CAMPAIGN/bundle --ledger LEDGER
```

The inputs under `SRC` are supplied apart from the bundle:
- the policy (`molten.chaoscontrol-expected-guest-execution.v1`), which names:
  - the producer revision and tool;
  - the campaign id and its disposable `ssh-ed25519` key. The importer takes the key only from the policy, but nothing shows where the operator got it. A key copied from the campaign's own trust record shows only that the bundle is consistent with itself;
  - the protocol and workload profiles and the boundary ref;
  - the expected closure (manifest and executable refs);
  - the adapter and launch-contract refs;
  - the seed, the fault-schedule digest and the expected verdict;
  - `not-replayed`, or `snapshot-backed` with the original execution ref and one of ChaosControl's replay classes;
- the closure package's signed manifest;
- the campaign trust record and its signature;
- for a replay, ChaosControl's `replay-verdict` output.

From `--bundle-root` the shell reads `bundle.json`, its signature, `inputs/sources.json` and the run-config, observations, drains, fault-schedule and fault-outcomes members. It reads them at their declared bundle-relative locations.

The pure core (`conformance::guestbundle`) admits the bundle or denies it with one typed reason, for example `signature`, `trust`, `consumer`, `artifact`, `observer`, `profile`, `run`, `fault`, `history`, `verdict`, `replay` or `claim`. A denial creates no ledger. The receipt (`external-chaoscontrol-guest-execution-receipt-v1`) retains every input, and `molten test chaoscontrol status` reruns the admission before it prints the summary.

Molten does not re-measure the kernel, initrd, disk image, serial logs or setup snapshot. The receipt lists them as signature-bound: their digests are covered only by the campaign signature.

The `consumer` check is a declared-source binding. Every guest source in the signed bundle's `sources.json` must name the expected closure's executable and source revision. ChaosControl copies those refs from the closure manifest. Nothing measures the booted guest image against the closure, and the receipt records no closure image digest. Its non-claims include `booted-guest-image-measurement` and `independent-campaign-key-provenance`.

The replay class must be one of ChaosControl's closed set, and must follow ChaosControl's rules against the signed replay bundle:
- `snapshot_backed_reproduced` needs a failing signed replay with no divergence, the signed observation count and an original outcome equal to the signed one;
- `no_bug_found` needs the same over a passing replay;
- `snapshot_backed_not_reproduced` needs a named divergence that agrees with the signed observation count and replay outcome.

The other classes never describe a cohort replay and are denied. The signed bundle does not bind the original run, so its observations, drains and any outcome not required to equal the replay's are ChaosControl's word.

## Non-claims

- The native control test runs three guest-mode processes on distinct loopback addresses. It shows that the entry, export and recovery path work from explicit inputs. It does not show cross-VM transport, applied faults or ChaosControl execution.
- A verified manifest identifies artifacts. It is not guest execution, campaign qualification, replay or production trust.
- `molten test chaoscontrol import` still admits only `instrumentation/bounded-instrumentation`. A guest-execution receipt from `import-guest` is bounded KVM evidence under a disposable campaign key: no operator trust root, authority, security, production or release claim, and no repeatability claim.
- The node makes no claim on leader recovery time after a fault. In the first ChaosControl campaigns, the next leader appeared 500 VMM ticks after a partition healed and 630 ticks after node-b restarted. That is about 20 s and 29 s of guest time (3 GHz guest TSC). Followers reported a `transport-loss` of one envelope roughly every 10–20 ticks even before any fault, and under a stable leader. After the heal, the old leader stayed at term 1 for another 250–310 ticks, while the other two members ran elections from term 4 to term 10, each round losing one envelope. The isolated member, with a stale log, kept raising the term because there is no PreVote. The restarted member stayed at term 1 for about 360 ticks, losing one envelope on each election-timeout round, before its term rose and forced a new election. The `transport-loss` record names neither the failed peer nor the failure class, so the cause is not established. The candidates are send rounds that reach the send bound on healthy links, sessions that stay broken after a heal, and term disruption without PreVote.
