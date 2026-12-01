## Why

The production Molten cohort's snapshot catch-up campaign (Aspen R5, cohort `onix-home-lan-3vm-v1`) can never import. Its selection in `config/live-reliability/cohort-campaign.ncl` pairs the `catch-up.ncl` workload (3,072 operations, 4 clients) with a `process-restart` of the first member, `down_ms` 5,000, under the generic bounds: a 120 s heal deadline, 60 s recovery, 500 ms stable membership and a 30 s final read. The scenario sets `snapshot_catch_up = true`, and the driver requires more fault-phase writes than the 2,048-entry snapshot threshold.

On the R5 run the member stayed down for the whole fault phase: the fault applied at controller second 37 and healed at 657, after about 2,800 operations at about 4.5 per second. The checker's verdict was `valid` and every member came back ready with stable membership, but the import denied `evidence-denied:Fault`. The importer requires the applied-to-healed disruption to lie within `down_ms ..= heal_deadline_ms` (`src/reliability/import/evidence/observationchecks.rs`), and 620 s is more than 120 s.

The declared deadline cannot simply be raised. `molten-reliability-model-core::fault::admit_bounds` caps a process restart's heal deadline at `MAX_FAULT_BOUND_MS` (120 s); only a VM reboot or power loss gets `MAX_REBOOT_HEAL_DEADLINE_MS` (600 s). The Nickel contract types every restart's heal deadline as `FaultMilliseconds = Bounded 120000`. Fault admission cannot tell the catch-up restart apart: the `snapshot_catch_up` flag sits on the campaign scenario, which the importer never sees. No catch-up run had reached this check before: at R3 the run stopped earlier, at the importer's `Bounds` check, which R4 fixed.

## What Changes

- **Core:** `fault::Mechanism::ProcessRestart` gains `snapshot_catch_up: bool`, omitted when false, so plain restarts keep their encoding. `fault::MAX_CATCH_UP_HEAL_DEADLINE_MS` (`profile::MAX_RECOVERY_TIMEOUT_MS`, 3,600,000 ms) is the heal cap of a restart marked `snapshot_catch_up`; every other process restart keeps 120 s, and the catch-up restart's hold and other bounds stay within 120 s. `Mechanism::is_snapshot_catch_up` names the mark. `fault::SNAPSHOT_THRESHOLD_ENTRIES`, `fault::catch_up_writes` and `fault::admit_plan` move the snapshot-threshold rule out of the campaign driver: a catch-up restart is admitted only over a plan with more than 2,048 fault-phase writes.
- **Campaign:** the scenario-level `snapshot_catch_up` flag moves into the fault mechanism, so admission, the driver, intake and the importer all see one identity. `Scenario::Workload` holds only `fault`. Campaign admission and the driver apply `fault::admit_plan`.
- **Importer:** after `fault::admit`, `validate_faults` applies `fault::admit_plan` to the expected plan and denies `Fault` otherwise, so a hand-marked restart over a short plan cannot import a long outage. A catch-up observation whose disruption lies within its declared deadline imports, and one beyond it is denied as `Fault`.
- **Nickel:** `contracts.ncl` adds `CatchUpMilliseconds = Bounded 3600000` and a `SnapshotCatchUp` contract (a `process-restart` with `snapshot_catch_up = true`); `ProcessRestart` keeps its closed record and 120 s bound. `faults.ncl` adds `snapshot_catch_up`. `cohort-campaign.ncl` selects it for the catch-up run with a 3,600,000 ms heal deadline and the generic recovery, stability and final-read bounds.
- **Checks:** `checks.live-reliability-profiles` asserts the exported catch-up selection's deadline and mark, and eight new negative fixtures.

## Impact

- **Files**: `crates/molten-reliability-model-core/src/fault.rs`, `src/tests/{mod,fault}.rs`; `src/reliability/model/fault.rs` (re-exports); `src/reliability/campaign/admission/{config,configtests,testsupport}.rs`, `execution/{driver,drivertests,workload}.rs`, `faulting/faults.rs`, `simulation/{leader,readiness,retry}tests.rs`; `src/reliability/import/evidencetests.rs`, `evidence/{catchuptests,faultrecoverytests,observationchecks}.rs`, `intake/{fixture,tests}.rs`; `config/live-reliability/{contracts,faults,cohort-campaign,catch-up}.ncl` and `fixtures/fault-authoring.ncl`; `flake.nix` (`checks.live-reliability-profiles`); `docs/fabric-port-ownership.md`.
- **Testing**:
  - core: the catch-up restart admits a 620 s deadline and the cap, and denies one more; a plain restart denies both; the catch-up restart keeps its hold and every other bound within 120 s; the mark serializes only when true and only on a restart;
  - campaign: config admission of the catch-up deadline for the catch-up restart only, and only over a plan above the snapshot threshold; a scenario-level flag is refused; the driver refuses a catch-up restart over a short plan before any effect;
  - importer: a catch-up observation with a 620 s disruption, and one at the cap, import as bounded-valid; a disruption beyond the declared deadline, a deadline beyond the cap, a hold or recovery deadline above 120 s, or a plan below the snapshot threshold denies `Fault`; a plain restart beyond 120 s denies `Fault`; a textual parity test ties the Nickel cap and the cohort's declared deadline to the Rust constant;
  - Nickel: an accepted catch-up export and the denials of a plain restart with the catch-up deadline or mark, an unmarked, over-cap, outside-cohort, over-heal-hold or over-bound-hold catch-up restart, and a catch-up restart with an over-bound recovery deadline.
- **Behaviour**:
  - A catch-up restart may declare a heal deadline up to one hour; nothing else changes for other faults.
  - A campaign selection with the scenario-level `snapshot_catch_up` field no longer parses; `cohort-campaign.ncl` exports the new shape.
- **Non-claims**:
  - The cap is chosen, not derived from a proof: it equals the register profile's recovery-timeout cap and covers the largest admitted plan (4,096 operations) at about 1.1 operations per second, about six times the R5 outage.
  - The heal deadline only bounds what the importer accepts; the driver still heals after the fault-phase waves, not at the deadline.
  - Nothing here reruns the cohort catch-up campaign or is production evidence.
