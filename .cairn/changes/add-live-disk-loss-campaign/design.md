## Context

`recover-single-member-disk-loss` makes every start over an empty Raft namespace a rebuild: a durable `raft-rebuild-marker-v1`, a floor from every other voter's term report, a fence one term above it, and admission after a commit of the fence term. The replica's aggregate health reads `rebuilding` meanwhile, and a challenged readiness probe is denied. This change lets the live cohort campaign exercise that path and admits it as declared, evidenced behaviour of `onix-home-lan-3vm-v1`.

The Raft namespace is what the coordination service opens: `DurableStoreRoot::from_ledger(ledger_store, "coordination")` (`setup/decoder.rs`, `recipe/cohort.rs` `STORAGE_NAMESPACE`) holding `fabric-durability.redb` (`fabric_durability` `STORE_FILE`) and `snapshots/` (`SNAPSHOT_DIRECTORY`). The operator's full-cohort reset deletes exactly those two paths.

## Goals

- A campaign fault that loses one member's Raft state and nothing else, and observes the rebuild it causes.
- Fail closed: no run counts as disk-loss evidence unless the wipe and the rebuild were both observed.
- A production evidence class for it, and a declaration that places it in model.

## Non-goals

- Two or more members losing state at once, loss of the whole guest image (keys and grants), a stale backup.
- Changing the rebuild protocol itself.

## Decisions

### Decision: Stop, delete exactly the namespace, then start

**Choice:** `Mechanism::DiskLoss { endpoint, down_ms }`, class `disk_loss`. Apply reads `MainPID`, runs `KillStop`, then `Action::Wipe { pid, paths }` with `paths = faults::raft_namespace(state_root)`. The script refuses unless `pid` is gone and the unit is inactive, prints each path that existed, `rm -rf --` exactly those paths, and exits 0 only when none remains. Heal is `systemctl start`.

**Rationale:** the paths are built from the admitted state root and two constants, so no rendered script can reach beyond them. The wipe can never race the running process.

### Decision: The rebuild is observed through the unchallenged probe

**Choice:** `Response.rebuild: Option<RebuildStatus>` (`rebuilding` | `rebuilt`), set only on an unchallenged probe. The host keeps `Host::rebuild`, seeded when the host is built and advanced at every probe by `probe::advance(previous, current)`, where `current` (`probe::is_rebuilding`) is whether the aggregate health status is `rebuilding`: `rebuilding` while rebuilding, `rebuilt` afterwards for the rest of the process, nothing for a process that never rebuilt, unchanged when health cannot be read.

**Rationale:** no read-only surface exposed the rebuild: the challenged probe's denial is an error string, and `service status` reports only "not quorum-ready". The status is sticky per process, so a rebuild that finished before the controller's first probe still reads `rebuilt`. It is advisory and unsigned like `leader_id`; evidence still rests on the signed readiness probe. The host reads the health status that `recover-single-member-disk-loss` sets, so this branch compiles without that change and reports the rebuild once both are integrated.

**Alternatives rejected:** polling the live state for a `rebuilding` window only (a short rebuild could be missed); reading the Redb log while the service holds it.

### Decision: Fail closed in the driver and again at intake

**Choice:** the driver records `fault-not-applied` unless the wipe removed the store and left nothing (`Wipe::has_lost_state`) and the member reported a rebuild (`faults::has_entered_rebuild`); `fault-not-observed` unless the process vanished and the namespace is gone; `fault-not-recovered` unless the rebuild was reported finished within the recovery deadline. Intake recomputes the same facts from the effect record (`Wipe::is_namespace_lost`, `NodeEffect::has_lost_state_and_rebuilt`) and refuses any wipe in another fault's record.

### Decision: One new evidence class, and a declaration that cannot be ambiguous

**Choice:** `single-member-disk-loss` between `durable-recovery` and `snapshot-catch-up` in both the Nickel list and the kernel constant (the flake check diffs them). The declaration's `out_of_model` must include `multi-member-disk-loss` and must not include any failure class or the unqualified `disk-loss`.

### Decision: The cohort selection names its member

**Choice:** `cohort-campaign.ncl` `disk_loss` targets the host whose `node` is `deployment.disk_loss_node`, defaulting to the first host; an unknown name fails the export.

## Risks / Trade-offs

- **Coupling to a status string.** The host matches the health status `rebuilding`. If that name changed, no probe would report a rebuild and every disk-loss run would fail closed (`fault-not-applied`), never pass falsely.
- **Wire field.** An older controller denies unknown response fields; controller and members upgrade together.
- **Multi-process harness.** The real wipe and rebuild run in `recover-single-member-disk-loss`'s harness scenarios; this change's driver is exercised over the dry-run cohort, and the live cohort run is the operator's.

## Open questions

None.
