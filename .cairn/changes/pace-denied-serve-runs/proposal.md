## Why

On 2026-12-01 the Molten guest molten-vm-bd1, running R3, kept `control/service/service.lock.preserves` from an earlier startup: an R2-era `molten node stop` had stamped a killed serve run clean and left its lock. Every R3 `node serve` run was then denied before its first tick (`node control service runner already active`), printed `node serve decision=deny ... ticks=0 ... stopped=no`, rewrote the same deny receipt and exited 0. The module's `molten-bounded-loop` treats that as a finished run and starts the next at once: about three serve runs a second, 7 min 52 s of CPU over 9 min 51 s and 32.9 MB written in 10 min, with the unit `active`. `pace-node-control-service` (requirement `molten.node.control_service_pacing`) waits only between idle ticks inside a run, so a run denied before it ticks is not paced at all.

The next boot's `--unclean-restart classify` then denied the restart (`service-lock-bound: control-service lock binds another startup`). That denial is intended; recovering from such a lock is the operator path in `docs/handbook/node-workflows/diagnosing-restart-and-lock-inconsistency.md`, and this change does not alter classification.

## What Changes

- A local `node serve` run that returns its service-run receipt before using all its ticks, having delivered no ingress and processed no request, and not at the stop marker or a shutdown, is held until one `tick_interval_ms` after it began. That covers a denial because any control-service lock exists, a spent supervisor restart bound (CLI `--supervisor-policy` only), a failed stop-marker scan, and a run that fails on a tick (an unparsable ingress envelope, more than 1024 envelopes in a topic, a failing control loop), which otherwise storms the same way. The hold polls only the stop marker, every 100 ms, through the existing `ServiceWaitPort`; pending work does not end it. A marker present at start ends it at once.
- Exit status, the printed line and the receipts are unchanged: a lock denial keeps rewriting one receipt ref, once per interval.
- Tests under the fake clock, including a regression that reproduces the lock bound to another startup.
- Docs: `docs/nixos-service-module.md`, `docs/technical/operations/node-lifecycle-and-recovery.md`.

## Impact

- **Files**: `src/node/daemon/service/{serving,pacing}.rs`, `src/node/daemon/tests/{mod.rs,shutdown/leftover.rs,services/loopbacks.rs,services/supervisors.rs,support/clock.rs}`, the two docs above.
- **Behaviour**: such a run takes one tick interval of wall time (module default 5 s, CLI default 1 s) instead of returning at once. Runs that did work, ran all their ticks or ended at the stop marker, and runs that return an error, are unchanged. The live listener's single drain (`node serve --live-iroh`) calls the unheld entry and is unchanged.
- **Non-claims**: the module and its loop are unchanged; a persistent denial is paced, not resolved, and the unit stays `active`. Delivered ingress envelopes are still never removed, so a topic past 1024 envelopes keeps failing (now once per interval). The opt-in module VM rail has not run with this change.
