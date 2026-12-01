## Context

A live fault profile passes the same pure admission three times:

- **Campaign admission:** `molten reliability campaign` admits the selection's `fault` with `molten-reliability-model-core::fault::admit` before any effect.
- **Intake:** `molten reliability intake` writes that profile into `expected.json` as the operator-selected fault policy.
- **Import:** `evidence/observationchecks.rs` admits the expected profile again, then requires the observed applied-to-healed disruption to lie within `down_ms ..= heal_deadline_ms`.

`admit_bounds` gives every heal deadline the generic 120 s cap, except a VM reboot's or power loss's, which may reach 600 s. The Nickel contracts mirror it.

The snapshot catch-up run differs from every other restart. The driver holds the restarted member down through every fault-phase wave, and the scenario requires more than 2,048 fault-phase writes so the member falls behind the leader's compacted prefix. So the disruption is set by the workload: 620 s on the R5 cohort, against a 5 s `down_ms`. Until now the run was marked only by `Scenario::Workload { snapshot_catch_up }`, which neither `fault::admit` nor the importer receives.

## Decisions

### Decision: The catch-up identity lives on the restart mechanism

**Choice:** `Mechanism::ProcessRestart` gains `snapshot_catch_up: bool` (`#[serde(default, skip_serializing_if = "Not::not")]`). The scenario-level flag is removed; the driver asks `fault.fault.is_snapshot_catch_up()`.

**Rationale:**
- Every layer that admits the fault profile now sees the same identity, with no new plumbing: campaign admission, intake's `expected.json` and the importer.
- Only a restart can carry the mark, so "catch-up needs one member down" is structural, and the driver's `snapshot-catch-up-needs-one-member-down` denial is gone.
- Plain restarts serialize exactly as before, so existing fault profiles, effect records and canonical references are unchanged; the field defaults to false when absent.

**Alternatives rejected:**
- **Keep the scenario flag and pass it to admission:** the importer only has the fault profile, so it would still deny every catch-up run.
- **Both flags, required equal:** two sources of one fact.
- **A new mechanism kind (`snapshot-catch-up`):** the fault is still a process restart. A new kind would change the provider's mechanism label, the rail class, intake's effect binding and every match over mechanisms, for no admission gain.
- **A field on `Profile`:** it would also attach to partitions and VM outages, where it means nothing.

### Decision: A one-hour catch-up heal cap

**Choice:** `MAX_CATCH_UP_HEAL_DEADLINE_MS` is defined as `profile::MAX_RECOVERY_TIMEOUT_MS` (3,600,000). `heal_limit` returns it for a restart marked `snapshot_catch_up`, `MAX_REBOOT_HEAL_DEADLINE_MS` for VM outages, and `MAX_FAULT_BOUND_MS` otherwise. The catch-up restart's hold (`down_ms`, a real timer in the driver) and its recovery, stable-membership and final-read bounds keep the generic cap. The cohort's catch-up selection declares the cap itself.

**Rationale:**
- The outage scales with the number of fault-phase operations over the cohort's write throughput. One hour covers the largest plan admission allows (4,096 operations) at about 1.1 operations per second, about six times the R5 outage (620 s for about 2,800 operations).
- One hour is already the register profile's recovery-timeout cap (`MAX_RECOVERY_TIMEOUT_MS`), so the cap reuses that constant instead of a second literal.
- The heal deadline is not a timer for a process restart. The driver heals after the fault-phase waves, and observation of a restart does not wait on it. Declaring the cap therefore costs no run time and only bounds what import accepts.

**Alternatives rejected:**
- **A tighter declared deadline (for example 900 s):** the outage tracks throughput, which the in-flight Raft changes are still moving. A run slower than the guess would be denied with a `valid` verdict, as at R5.
- **Deriving the deadline from the plan:** admission sees the fault profile, not the throughput, so it would still be a chosen rate.

### Decision: Nickel gets its own catch-up contract

**Choice:** `contracts.ncl` adds `CatchUpMilliseconds = Bounded 3600000` and `SnapshotCatchUp`, a `process-restart` record that requires `snapshot_catch_up = true` and allows the catch-up heal deadline. `ProcessRestart` keeps its closed record and 120 s bound, so a plain restart with the mark or the deadline is refused. `faults.ncl` adds `snapshot_catch_up`, which sets the mark.

**Rationale:** It mirrors the core split exactly. The authoring fixtures and `checks.live-reliability-profiles` exercise both sides. A Rust test checks textually that the contract states the Rust cap and that the cohort declares it, following the existing `RegisterProfile` parity test.

### Decision: The mark is earned only by a catch-up plan

**Choice:** `fault::SNAPSHOT_THRESHOLD_ENTRIES` (2,048) and `fault::catch_up_writes` (the plan's fault-phase writes) move from the campaign driver into the core crate, with `fault::admit_plan(fault, plan)`, which refuses a catch-up restart (`catch-up-below-snapshot-threshold`) unless the plan has more fault-phase writes than the threshold. Campaign admission applies it after `fault::admit` (`fault:catch-up-below-snapshot-threshold`), the driver applies it again before any effect, and the importer's `validate_faults` applies it to `expected.plan` and denies `Fault`.

**Rationale:** Without it the mark alone would unlock the one-hour cap: a hand-written `expected.json` that marks any restart could import a long outage. Tying the mark to the plan the evidence is bound to makes the longer deadline available only to the run that needs it, in every layer.

## Risks / Trade-offs

- **Config shape change:** a `molten.live-cohort-campaign.v1` selection that still carries the scenario-level `snapshot_catch_up` no longer parses. Selections are exported from `cohort-campaign.ncl` of the same revision for each run, so no retained artifact is re-read in that shape.
- **Longer accepted disruption:** a catch-up run whose member stayed down for up to an hour imports. That is the scenario's purpose; every other restart and every other bound is unchanged.
- **The cap is a choice:** a cohort slower than about 1.1 operations per second over the largest plan would still be denied. The R5 run took 620 s; an R3-speed run (the 74-minute campaign before the stopped-peer fix, whose outage alone was about 70 minutes) would exceed the cap and deny as `Fault`.
- **Changed denial for long holds:** the `down_ms` guard covers every process restart, mirroring Nickel's `down_ms | FaultMilliseconds`, so a plain restart with `down_ms` over 120,000 now denies as `invalid-fault-bound` instead of `fault-duration-exceeds-heal-deadline`; it was denied before as well.

## Open questions

None.
