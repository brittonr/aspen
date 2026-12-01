# Node runtime deltas

## ADDED Requirements

### Requirement: The node control service is paced
r[molten.node.control_service_pacing] `node serve` MUST accept a tick interval within 1..=60000 milliseconds and refuse any other value, and a stop marker that is a state-root-relative path, before any effect. After a tick that delivered no ingress and processed no request, and that is not the run's last tick, the service MUST wait until one interval after that tick began, polling at most every 100 ms through an injectable clock port, and MUST end the wait early on pending ingress, a pending control request or the stop marker. A tick that did work MUST NOT wait. When the stop marker is present at a tick boundary or during a wait, the run MUST end there with `has_stopped` and the diagnostic `node control service stop marker observed`, writing no further heartbeat. Every heartbeat, every service-run receipt and the supervisor run key MUST bind the interval.

#### Scenario: An idle run waits one interval between ticks
- GIVEN an idle node and a fake clock that advances only when the service sleeps
- WHEN a run of N ticks is served
- THEN the clock advances exactly N-1 intervals
- AND each of the N heartbeats binds the interval.

#### Scenario: Work and the stop marker end a wait early
- GIVEN a run waiting after an idle tick
- WHEN an ingress envelope arrives or the stop marker appears
- THEN the envelope is delivered on the next tick within one poll
- AND the stop marker ends the run with `has_stopped` and no further heartbeat.

#### Scenario: Out-of-range pacing is refused before any effect
- GIVEN a running node
- WHEN serve is asked for an interval of 0 or 60001 ms, or a stop marker outside the state root
- THEN it refuses and the state root is byte-identical.

### Requirement: The NixOS service stops in order around the serve run
r[molten.node.nixos_service_lifecycle] `nixosModules.molten` MUST pass `tickIntervalMs` (default 5000) and the stop marker to every serve run and `uncleanRestart` (default `deny`) to `node run`. The unit MUST be ordered after `nix-daemon.socket` and `nix-daemon.service` without requiring them. A serve run that fails while the stop marker exists MUST end the loop successfully. The stop script MUST write the stop marker and wait, bounded to 20 seconds inside the 30-second stop budget, for the main process to exit before running `node stop`; under `classify` it MUST NOT run `node stop` while the main process is still alive or the control-service lock remains. An orderly stop at the marker MUST record the run's decision as `pass`.

#### Scenario: The module evaluates with ordered stop and pacing
- GIVEN the exported module with package and trust selected
- WHEN it is evaluated
- THEN the unit is after both nix-daemon units, the serve command carries the interval and the stop marker, and the stop script waits for the main process before `node stop`
- AND an interval of 0 or 60001 and an unknown restart mode are refused.

### Requirement: An unclean prior run is classified with a receipt
r[molten.node.unclean_run_classification] `node run` MUST default to refusing a previous startup that has no clean shutdown receipt, unchanged and without writing. With `classify` it MUST gather evidence from the state root only and MUST recover only when the previous startup and current-run binding parse and agree on an active run, no control request is pending, a leftover control-service lock binds that startup, the last health receipt records no open job, and every started adapter has a declared crash class of `stateless` or `durable-local`, where native hosting recorded by the interrupted serve run's lock or selected in the root makes `services` unknown. A recovery MUST write and import `node-unclean-run-classification-v1` naming the previous startup, the run, the evidence refs, the decision `recovered-after-unclean-stop` and the classifier's source binding, record it as the run's terminal observation, retire the checked service lock, and write a restart health receipt bound to it that is not replay-eligible. A failed check MUST write only a denial receipt, keep the lock, and return the refusal with its ref. Classification MUST NOT write a shutdown receipt on any path.

#### Scenario: Classify recovers a cleanly interruptible run
- GIVEN a running node with its startup and lock, no shutdown receipt, an empty inbox and stateless or durable-local adapters
- WHEN `node run --unclean-restart classify` runs
- THEN the classification receipt, a successor run and a restart health bound to the classification exist
- AND there is still no shutdown receipt.

#### Scenario: Classify denies and changes only its denial receipt
- GIVEN an interrupted run with a pending request, an open job, an adapter of unknown class, a startup/current-run mismatch or a tampered startup
- WHEN `classify` runs
- THEN it returns the refusal naming the denial receipt and the root differs only by that receipt
- AND under `deny` the root is byte-identical.

#### Scenario: A later restart after a clean stop is ordinary
- GIVEN a node recovered by classification and then stopped cleanly
- WHEN it restarts
- THEN the restart health binds the shutdown receipt and no classification is written.
