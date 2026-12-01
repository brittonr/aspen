# Node lifecycle and recovery

This article explains how to read local node lifecycle evidence without mistaking a filesystem transition for production recovery. It assumes familiarity with canonical Preserves receipts and the [production operator runbooks](../../production-operator-runbooks.md). Those runbooks govern operational review; this article is explanatory, not an alternative recovery procedure. See the [Technical companion](../README.md) for related topics.

## Lifecycle state is a constrained observation

The daemon's `node_lifecycle_state` classifies five observed facts: configuration, identity receipt, startup receipt, shutdown receipt, and active lock. Its [implementation](../../../src/node/daemon/records/inspection.rs) recognizes four combinations. An empty root has none of these facts. An initialized root has configuration and identity but neither lifecycle receipt nor lock. A running root additionally has startup and the active lock, but no shutdown. A stopped root has both lifecycle receipts and no active lock. Other combinations are `Inconsistent`.

This is useful precisely because it does not infer intent. A lock without startup is not evidence of a healthy process. A startup receipt without a clean shutdown does not become a stopped node merely because an operator believes the process exited. The classification is a deterministic function of supplied file-presence observations; obtaining those observations and reading durable artifacts are shell effects.

The presence-only inspector is not the current-run status decision. The [status path](../../../src/node/daemon/lifecycle/running.rs) supplies exact run/startup, active-lock and completion observations to the pure lifecycle classifier. A current completion must also name matching passing shutdown and immutable control receipts. Missing, unreadable or conflicting observations reject rather than deriving `stopped` from a filename or lock absence. Status still constructs and imports health/control evidence; its result is not an independent process-liveness or adapter-responsiveness probe.

## Startup and shutdown have different admission boundaries

`run_local_with_root` checks restart state before reading configuration and identity. It gathers runtime-startup refs, writes adapter-start and startup receipts, and rejects a denied startup before installing an active lock. A passing startup publishes canonical run context and a matching run-bound lock, then imports startup evidence. Each run context binds state-root/startup/previous-run refs, so identical startup bytes do not merge successive runs. These are ordered operations, not one demonstrated atomic transaction across every file and ledger member.

Shutdown makes its admission boundary especially visible. `stop_local_node_with_request` validates current observations and calls `admit_shutdown_request`. If no plan is returned, it writes control-denial evidence and exits without executing a shutdown plan. An admitted plan writes/imports adapter, node shutdown and control receipts, publishes exact run/startup/shutdown/control completion linkage, and removes the active lock. The [shutdown regression source](../../../src/node/daemon/tests/shutdown/halts.rs) checks admission-denial preservation; [current-run regressions](../../../src/node/daemon/tests/shutdown/succession.rs) cover observation rejection, historical duplicates and later denied stops.

A receipt that records denial is valuable evidence, but it is not a failed-looking substitute for a successful transition. Similarly, a write failure during an admitted plan is not equivalent to admission denial: earlier effects may already have happened. Recovery analysis should identify the observed boundary rather than describing all errors as interchangeable.

Duplicate shutdown success remains evidence about the original request and run. After
restart it does not execute again or stop a consistent later run, even with identical
startup content. A later denied direct stop may replace the mutable last-control file;
completed-state readback instead resolves the immutable control reference in the exact
completion. Service denial and lifecycle completion are also independent: bounded
pending work can deny a service run while its verified current shutdown remains stopped.

A local `node serve` run that returns its receipt before using all its ticks, without
delivering ingress or processing a request and not at the stop marker, returns no sooner
than one tick interval after it began, unless the stop marker appears
([`serve_control_with_wait`](../../../src/node/daemon/service/serving.rs), tested in
[`leftover.rs`](../../../src/node/daemon/tests/shutdown/leftover.rs)). That covers a run
denied before ticking because any control-service lock exists, a run denied because a
supervisor's restart bound is spent (CLI `--supervisor-policy` only; the module passes
none), and a run that fails on a tick, for example on an unparsable ingress envelope or a
failing control loop. A lock denial rewrites the same service-run receipt each time; a
restart-bound denial writes new supervisor and service-run receipts each run. Idle-tick
pacing waits only between ticks inside a run, so without this hold a looping caller
restarted such a run at once: an R3 guest whose state root kept an earlier startup's
service lock ran about three denied serve runs a second. The hold paces the denial; it
does not resolve it. That lock still needs the operator path in
[diagnosing restart and lock inconsistency](../../handbook/node-workflows/diagnosing-restart-and-lock-inconsistency.md).

## Worked failure: a process disappears after startup

Consider an illustrative local run that has configuration, identity, startup, and an active lock. The process is interrupted before a shutdown receipt is written. A later run reaches `verify_restart_state`, sees the existing startup, and finds no shutdown. Under the default `--unclean-restart deny` the implementation rejects restart with a diagnostic explaining that the previous startup has no clean shutdown receipt, and writes nothing.

Deleting the lock supplies neither the missing shutdown nor its exact current-run completion. Manufacturing a receipt would destroy the meaning of the review. Preserve the root and recorded artifacts, determine what actually completed, and use the separately authorized operational recovery process.

Under `--unclean-restart classify` the [recovery shell](../../../src/node/daemon/lifecycle/recovery.rs) instead gathers read-only evidence and records the outcome in `node-unclean-run-classification-v1`. It recovers only when the startup and current-run binding agree on an active run, no control request is pending, a leftover control-service lock binds that startup, the last health records no open job, and every started adapter's [declared crash class](../../../src/node/daemon/records/crashes.rs) is `stateless` or `durable-local`. A recovery becomes the run's terminal observation and the restart health binds it as a head; it is never a shutdown receipt, and the successor run links to the interrupted one. Any failed check writes only a denial receipt and returns the unchanged refusal. The classifier assumes no process of the previous run survives and that state-root reads that fail to parse or bind deny rather than repair; it does not establish that arbitrary interrupted states are repairable, and a node with native service hosting always denies. The [recovery](../../../src/node/daemon/tests/shutdown/unclean.rs) and [denial](../../../src/node/daemon/tests/shutdown/unrecovered.rs) regressions cover both paths.

A restarted serve run re-imports the same heartbeat values as the interrupted one: a heartbeat binds the startup receipt, the service lock, the tick, the interval and the run's counters, and an idle run on the same startup reproduces all of them. A power loss that hit an older binary's in-place ledger write left a zero-length or truncated `ledger/content` member for such a heartbeat, and every later serve run failed at that tick on the strict existing-member check (`packed input ends inside a value`). The [ledger import](../../../src/ledger/parts/mod/p004/body.rs) now creates members through a synchronized no-replace stage and replaces a member whose bytes are a proper prefix of the canonical bytes, recording a `torn-member-repair` check and the torn length in the import receipt. Members holding any other bytes are still denied, and reads never repair.

The classification can only use records that survived the stop. An older binary wrote the startup receipt, the current-run binding, the node lock and the control-service lock in place without synchronization, so a power cut inside the 30 s writeback window left them empty: on the cohort every later start was denied with `startup-run-bound: preserves error: position 0: Unexpected(Eof)` and the member stayed down until the operator moved its node root aside. These records, and every other record a start reads (init records, the health receipt written by `node status` or a restart, shutdown receipt and run observations), are now [published](../../../src/node/daemon/state/storage.rs) through a synchronized stage renamed onto the leaf, the control-service lock through a stage linked without replacement, so a cut leaves the previous or the new whole record and the next start classifies the interrupted run. Removing the locks, the shutdown receipt or a terminal observation synchronizes the directory, so a cut cannot bring them back. A storage fault on the health publication still fails `node status` with the typed `NodeStatusHealthOpenDenied` (see [node-state filesystem authority](../../node-state-filesystem-authority.md#records-a-later-start-reads)). A record already torn by an older binary is still denied, and the diagnostic now names it, for example `startup-run-bound: preserves error: torn node-state record control/node.lock.preserves: empty (0 bytes)`, distinctly from a record that decodes to a conflicting value; recovering that root is the operator step in [diagnosing restart and lock inconsistency](../../handbook/node-workflows/diagnosing-restart-and-lock-inconsistency.md#symptom-the-classification-names-a-torn-record). A cut between two publications of one start or stop leaves records of two runs, which the classification denies as conflicting.

For a clean prior stop, restart first requires matching current-run completion and no active lock, then constructs restart-health evidence tied to startup, shutdown and current index refs. That decision must pass before the old shutdown/completion files are cleared and a successor run binding is published. This local mechanism does not prove that backups, external services or irreversible migrations can be replayed safely. Legacy receipts remain readable history but cannot supply missing run lineage.

## Recovery evidence extends beyond the daemon

The [runbooks](../../production-operator-runbooks.md) require backup drills to bind ledger, Redb, chunks, identity metadata, retention pins, source-gate refs, restore verification, and tamper-denial evidence. A directory copy alone cannot express those relationships. Upgrade and rollback evidence additionally addresses migration, smoke observations, rollback eligibility, irreversible exclusions, and post-rollback verification. An irreversible operation without exclusion evidence cannot justify a rollback-safety claim.

There is an important source boundary. Normal local startup loads the operator-selected `source-gate-trust.json` and admits the authenticated source binding of the executing candidate; the fabricated `synthetic_clean_octet_gate_receipt_for_tests()` receipt is compiled only into test targets. `molten dogfood local-node` has no authenticated Octet output, so it composes startup over an unqualified fixture gate whose startup receipt records `strict-octet-source-gate-bound` as failed. The production runbook requires current evidence for the exact reviewed source candidate and policy, so dogfood lifecycle success does not demonstrate fulfillment of that production requirement.

The Cairn change [`eliminate-self-certifying-evidence-gates`](../../../.cairn/archive/2026-11-29-eliminate-self-certifying-evidence-gates/proposal.md), now archived, closed the gap between dogfood startup evidence and the production source-gate requirement: release promotion requires canonical Octet and Cairn receipts and denies output that lacks them. Local dogfood startup still binds the unqualified fixture gate described above, and its startup receipt records that gate as failed. That is the intended boundary of a local exercise, not an open defect.

## Verification and limits

Suggested review follows the runbook's init/run/status/stop sequence in an isolated root and retains startup, health, shutdown, current-run, exact completion and runbook-check artifacts. Compare canonical refs and decisions, including a prior-run duplicate and a new admitted shutdown. Review denied admission separately from observation rejection, aggregate service denial and interrupted writes. For a cluster exercise, the [receipt-first harness](../../receipt-first-cluster-harness.md) preserves child lifecycle and cleanup evidence in its durable run directory.

These are proposed verification activities, not commands executed for this article. No crash-consistency theorem, global liveness claim, automatic stale-state repair beyond the torn content-member replacement above, repair of a node-state record torn by an older binary, or production readiness result follows from the inspected local mechanics.

## Sources

- [Production operator runbooks](../../production-operator-runbooks.md)
- [Receipt-first cluster harness](../../receipt-first-cluster-harness.md)
- [Daemon startup, status, and shutdown implementation](../../../src/node/daemon/lifecycle/running.rs)
- [Lifecycle classification and restart implementation](../../../src/node/daemon/records/inspection.rs)
- [Shutdown preservation regression cases](../../../src/node/daemon/tests/shutdown/halts.rs)
- [Technical companion](../README.md)
- [Canonical run and completion values](../../../src/node/parts/runtime/p009/body.rs)
- [Capability-rooted observations and immutable completion readback](../../../src/node/daemon/state/tracking.rs)
- [Current-run regression cases](../../../src/node/daemon/tests/shutdown/succession.rs)
- [Torn heartbeat ledger member regression](../../../src/node/daemon/tests/shutdown/tearing.rs)
- [Power-cut and torn restart record regressions](../../../src/node/daemon/tests/lifecycle/powercuts.rs)
