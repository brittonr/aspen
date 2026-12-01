## Context

`serve_control_with_root` denies a run before ticking when a control-service lock exists without a supervisor policy that recovers it (`restarts::handle_existing_service_lock`, `draining::denied_duplicate_service_run`) or when a supervisor's restart bound is spent (`serving::exhausted_restart_denial`). Both return a `deny` `ControlServe` with `ticks = 0`, and the CLI exits 0. A run whose ingress scan (`ticking::deliver_service_ingress`) or control loop (`ticking::process_service_loop`) fails ends on that tick with `deny` and also exits 0; an unparsable envelope or more than `MAX_PENDING_CONTROL_REQUESTS` (1024) envelopes in a topic (delivered envelopes are never removed) makes every run fail on its first tick. Idle pacing lives in `ticking::pace_after_tick`, which only runs after a tick. The module loop (`nix/modules/molten.nix`, `serveOnce`) restarts any run that exits 0 until the stop marker exists.

## Decisions

### Decision: Hold a run that ended early and idle, in the daemon, behind the clock port
**Choice:** `serving::serve_control_with_wait(input, wait)` admits pacing, reads `wait.now_ms()`, opens the root, serves the run through `serve_control_with_root`, and when `ended_early_idle` holds (not `has_stopped`, `ticks < max_ticks`, no ingress receipt and no processed request) calls `pacing::wait_for_stop` with a deadline of start plus `tick_interval_ms`. `serve_control` (the CLI path) calls it with `LiveServiceWait`; the test helper `clock::serve_paced` calls the same entry with `ManualWait`.
**Rationale:** the same `ServiceWaitPort` and 100 ms poll as the idle wait, so the hold is deterministic under the fake clock and needs no new clock or option. Keying on "ended early without work" rather than "zero ticks" also catches runs that fail on their first tick. A run that did work or used all its ticks never waits, so a busy or idle loop is unchanged. Fixing the module loop instead would pace only module users, would need a shell sleep the unit tests cannot observe, and would leave every other caller that loops `node serve` exposed.

### Decision: Only the stop marker ends the hold
**Choice:** `wait_for_stop` polls the stop marker alone, bounded by the idle wait's `MAX_WAIT_POLLS`. A marker that cannot be read counts as absent.
**Rationale:** a held run cannot serve pending ingress or requests, so waking for them would restart the next such run at once whenever work is queued, the storm again. Treating an unreadable marker as absent keeps the run held to its interval (at most 60 s) rather than ending the hold early and looping; the module loop tests the marker itself between runs, so a stop is then late by at most one interval.

### Decision: Errors and the live drain are not held
**Choice:** a run that returns `Err` returns at once; `listen::endpoints` keeps calling the unheld `serve_control_with_root` for its one drain tick.
**Rationale:** an `Err` exits the CLI nonzero, and the module then fails the loop and systemd's `RestartSec` paces it. The live drain is one tick inside a listener that already waited for events, runs in an async task where a blocking hold would stall the runtime, and is not looped by the module.

### Decision: Receipts, exit status and the module stay as they are
**Choice:** no new field, receipt or exit status; the module loop is unchanged.
**Rationale:** the lock-denial receipt is content-addressed over the run's inputs, so a persistent lock denial rewrites one ref once per interval, and the journal keeps one `decision=deny` line per interval. A restart-bound denial (CLI `--supervisor-policy` only; the module passes none) writes new supervisor and service-run receipts each run, because the supervisor counts its deny receipts; the hold bounds that growth to one pair per interval. A module-side count of consecutive denials would need loop state and a policy for what to do at the bound (fail the unit, stop serving); neither is asked for here, and failing the unit would turn a paced, visible denial into restart churn.

## Risks / Trade-offs

- A persistent denial still writes one deny receipt (a new pair for a restart-bound denial) and one log line per interval forever (about 17,000 a day at the module's 5 s), and the unit stays `active`. It is visible, not alarmed.
- Every held invocation of `node serve` now takes one interval of wall time, including a single manual run that only wants to observe the denial (`--tick-interval-ms 1` shortens it).
