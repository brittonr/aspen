## Phase 1: Paced serve (A1)

- [x] [serial] Add `--tick-interval-ms` (1..=60000, CLI default 1000) and `--stop-marker` to `node serve`, the `ServiceWaitPort` clock port and `wait_for_work` (`src/node/daemon/service/{pacing,ticking,serving}.rs`), and refuse bad pacing before any effect. r[molten.node.control_service_pacing]
- [x] [serial] Bind the interval into heartbeats, service-run receipts and the supervisor run key; parsers accept the older arities (`stamping/{services,phrasing,narration}.rs`, `lifecycle/supervision.rs`, `live/attestation.rs`, `service/restarts.rs`). r[molten.node.control_service_pacing]
- [x] [parallel] Tests in `src/node/daemon/tests/services/paced.rs` (idle N-1 intervals with interval-bound heartbeats, busy tick no wait, ingress within one poll, stop marker during a wait and at start, refusals before effect, distinct receipts per interval, idle write volume); supervisor tests still pass. r[molten.node.control_service_pacing]

## Phase 2: Module (A2)

- [x] [serial] `nix/modules/molten.nix`: `tickIntervalMs`, `uncleanRestart`, nix-daemon ordering, loop exit on stop marker, ExecStop waits for the main process before `node stop`. r[molten.node.nixos_service_lifecycle]
- [x] [parallel] Extend `checks.molten-module-eval` (ordering, flags, stop ordering, refused options). r[molten.node.nixos_service_lifecycle]
- [ ] [parallel] Run the opt-in `nixos-vm-molten-module` reboot, SIGKILL, power-loss and write-volume phases (written and evaluated; not run: the rail needs the startup source binding closure, about two hours to build). r[molten.node.nixos_service_lifecycle]

## Phase 3: Unclean-run classification (A3)

- [x] [serial] `node run --unclean-restart deny|classify`, `lifecycle/recovery.rs`, adapter crash classes in `records/crashes.rs`, terminal observation in `state/tracking.rs`. r[molten.node.unclean_run_classification]
- [x] [parallel] Tests in `tests/shutdown/{unclean,unrecovered}.rs`: recovery, killed serve lock, idempotent restart; denials for pending request, open job, unknown adapter, startup/current-run mismatch, tampered startup, and `deny`, each with a byte-identity snapshot. r[molten.node.unclean_run_classification]
- [x] [parallel] Docs: `docs/nixos-service-module.md`, the restart handbook page, `docs/technical/operations/node-lifecycle-and-recovery.md`. r[molten.node.unclean_run_classification]

## Phase 4: Validation

- [ ] [serial] Repository-wide validation, review, sync and archive (parent). r[molten.node.control_service_pacing] r[molten.node.nixos_service_lifecycle] r[molten.node.unclean_run_classification]

## Verification (2026-11-30, pace-node-control-service)

- `aremote 'cargo test -p molten --lib daemon_core::tests'`: 67 passed, 0 failed (idle volume 19,401 bytes over 8 ticks, 2,425 per tick).
- `anix build -L .#checks.x86_64-linux.molten-module-eval`: built.
- `anix eval --raw .#apps.x86_64-linux.nixos-vm-molten-module.program`: evaluates.
- `aremote 'cargo clippy --workspace --all-targets -- -D warnings'`: clean.
- `aremote 'cargo octet check --artifact-dir target/octet'`: `Status: clean`, 0 findings.
- `anix build -L .#checks.x86_64-linux.inherited-tracey-debt`: `verdict=pass`.
- `cairn validate --strict` and `cairn gate proposal|design|tasks pace-node-control-service`: pass.

## Verification (2026-11-30, review fixes)

Fixed: classify stop guard keyed on the loop and the service lock instead of `EXIT_CODE`; serve-child SIGKILL VM phase; reboot phase waits for the lock and checks the orderly-stop receipt; 4 MiB write bound; failed envelopes no longer wake idle waits; orderly stops record `pass`; classified health not replay-eligible; native hosting recorded in the 11-field service lock; foreign-startup, malformed and hosting-recording lock denial tests.

- `aremote 'cargo test -p molten --lib daemon_core::tests'`: 71 passed, 0 failed (2,431 bytes per idle tick).
- `aremote 'cargo clippy --workspace --all-targets -- -D warnings'`: clean. `aremote 'cargo octet check --artifact-dir target/octet'`: `Status: clean`.
- `anix build -L .#checks.x86_64-linux.molten-module-eval .#checks.x86_64-linux.inherited-tracey-debt`: built, `verdict=pass`. `anix eval --raw .#apps.x86_64-linux.nixos-vm-molten-module.program`: evaluates.
- `cairn validate --strict` and the three gates: pass.
