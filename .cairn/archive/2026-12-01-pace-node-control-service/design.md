## Context

R2's `run_service_ticks` looped `0..max_ticks` with no wait, writing a content-addressed heartbeat and ledger import per tick; the module looped serve runs back to back. Coordination readiness reads only startup, health, current-run and the node lock, never service heartbeats. ExecStop raced a running tick, the unit was not ordered after the nix daemon, and `verify_restart_state` refused any startup without a shutdown receipt.

## Decisions

### Decision: Pace idle ticks behind a clock port
**Choice:** `service/pacing.rs` defines `ServiceWaitPort { now_ms, sleep_ms }`; production uses a fabric-time `LiveClockAdapter` under its own live profile, tests a fake clock that advances only when slept. `wait_for_work` polls every `POLL_MS = 100`, bounded to the polls the largest interval needs, for the stop marker, pending ingress and a pending control request. Only an idle, non-final tick waits. `admit_pacing` validates the interval and parses the marker before `DirectoryRoot::open`.
**Rationale:** deterministic tests, no wall-clock sleeps, and a wake-up bound for work and stops.

### Decision: Extend the v1 receipts by arity, not a v2 label
**Choice:** the service-run receipt gains `tick-interval-ms` as an 18-field form and the heartbeat as a 10-field form, keeping their labels and schemas; every parser accepts the older forms. The supervisor run key gains the interval.
**Rationale:** the design brief proposed `-v2` labels if parsers rejected the field. The repository already extended `node-control-service-run-receipt-v1` from 15 to 17 fields this way, and a new label would also have needed new shared schema ids and ledger artifact kinds outside this change. One convention is kept.

### Decision: Classification is receipted evidence, never a shutdown
**Choice:** `lifecycle/recovery.rs` gathers five checks read-only and records each with the refs it examined. Recovery writes the classification as `control/current-run-classification.preserves` (cleared, like the shutdown completion, when the successor run binds), imports it, retires the checked service lock, and writes health with the classification as a second head and no shutdown ref. Denial writes only `unclean-run-classification-denial.preserves`. The schema id stays with the daemon (`molten.node.unclean-run-classification.v1`), as the schema table's rule for module-owned records allows.
**Rationale:** the handbook forbids synthesizing a shutdown receipt; the denial path keeps the human route and its evidence.

### Decision: Adapter crash classes describe this binary's effects
**Choice:** `records/crashes.rs`. Starting an adapter only writes its start receipt; no adapter dispatches on its name. `ledger`, `registry`, `chunks`, `jobs`, `control`, `storage` are `durable-local` (state-root-confined, content-addressed or parse-checked writes from control dispatch, the service loop or addressable-actor stores). `cache`, `remote-dataspace`, `coordination`, `plugin-host`, `catalog-mcp` are `stateless` (the node daemon performs no effect for them; coordination runs in its own unit). `services` is `stateless` without the `service-host-startup` selector and `unknown` with it, because hosted native services act outside the state root. Unlisted names are `unknown`.
**Rationale:** a cohort node (module default init) starts all twelve required adapters with no native hosting, so it can classify; a node with hosting honestly cannot.

### Decision: Under classify, only an orderly serve stop gets `node stop`
**Choice:** after the bounded wait, the classify stop script skips `node stop` while the main process is alive or `control/service/service.lock.preserves` exists; under `deny` it behaves as R2. The serve run's lock, not the loop's exit status, is the evidence: bash reports a SIGKILLed or OOM-killed serve child as exit 137, a panic as 101, an `Err` as 1 and a trapped SIGTERM as 0.
**Rationale:** systemd runs ExecStop after the main process dies; at R2 that stamped a clean shutdown over a dead serve run and left its service lock, so every later serve was denied as a duplicate. A run that ended at the stop marker has removed its lock.

### Decision: Orderly stops pass; failed envelopes do not wake waits
**Choice:** the run decision ignores the `stop marker observed` diagnostic. Envelopes whose delivery failed on the last tick are excluded from the idle wait's pending-work scan and reported once while they keep failing.
**Rationale:** otherwise every clean stop recorded `deny`, and one undeliverable envelope made every wait return at once (R2's write storm).

### Decision: Classified restarts are not replay-eligible; hosting comes from the run
**Choice:** the classified restart health records `replay` ineligible: no shutdown receipt bounds the interrupted run's effects. Each serve run records `native-hosting` in its service lock (an 11-field lock; 10-field locks still parse); the classifier treats `services` as `unknown` when the interrupted run's lock recorded hosting or the root selects it at classification, the only evidence for a run killed outside a serve run.
**Rationale:** a recovery is not a clean shutdown, and an operator removing the selector after a crash must not turn a hosting run's unknown effects into a recovery.

## Risks / Trade-offs

- State-root writes truncate and rewrite without fsync; power loss can tear or drop recent writes. Classification parses what it reads and denies on failure; it cannot see a lost write that leaves a consistent older state.
- `classify` asserts no process of the previous run is alive; outside systemd (`KillMode=control-group`) that is the operator's assertion.
- Under `deny`, a SIGKILLed serve run still leaves its service lock after the clean stop, and the next serve is denied as a duplicate (R2 behaviour, unchanged).
- Heartbeats accumulate (about 40 MiB a day at 5 s); nothing collects them.
