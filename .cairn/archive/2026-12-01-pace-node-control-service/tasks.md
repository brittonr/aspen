## Phase 1: Paced serve (A1)

- [x] [serial] Add `--tick-interval-ms` (1..=60000, CLI default 1000) and `--stop-marker` to `node serve`, the `ServiceWaitPort` clock port and `wait_for_work` (`src/node/daemon/service/{pacing,ticking,serving}.rs`), and refuse bad pacing before any effect. r[molten.node.control_service_pacing]
- [x] [serial] Bind the interval into heartbeats, service-run receipts and the supervisor run key; parsers accept the older arities (`stamping/{services,phrasing,narration}.rs`, `lifecycle/supervision.rs`, `live/attestation.rs`, `service/restarts.rs`). r[molten.node.control_service_pacing]
- [x] [parallel] Tests in `src/node/daemon/tests/services/paced.rs` (idle N-1 intervals with interval-bound heartbeats, busy tick no wait, ingress within one poll, stop marker during a wait and at start, refusals before effect, distinct receipts per interval, idle write volume); supervisor tests still pass. r[molten.node.control_service_pacing]

## Phase 2: Module (A2)

- [x] [serial] `nix/modules/molten.nix`: `tickIntervalMs`, `uncleanRestart`, nix-daemon ordering, loop exit on stop marker, ExecStop waits for the main process before `node stop`. r[molten.node.nixos_service_lifecycle]
- [x] [parallel] Extend `checks.molten-module-eval` (ordering, flags, stop ordering, refused options). r[molten.node.nixos_service_lifecycle]
- [x] [parallel] Run the opt-in `nixos-vm-molten-module` reboot, SIGKILL, power-loss and write-volume phases. r[molten.node.nixos_service_lifecycle]

## Phase 3: Unclean-run classification (A3)

- [x] [serial] `node run --unclean-restart deny|classify`, `lifecycle/recovery.rs`, adapter crash classes in `records/crashes.rs`, terminal observation in `state/tracking.rs`. r[molten.node.unclean_run_classification]
- [x] [parallel] Tests in `tests/shutdown/{unclean,unrecovered}.rs`: recovery, killed serve lock, idempotent restart; denials for pending request, open job, unknown adapter, startup/current-run mismatch, tampered startup, and `deny`, each with a byte-identity snapshot. r[molten.node.unclean_run_classification]
- [x] [parallel] Docs: `docs/nixos-service-module.md`, the restart handbook page, `docs/technical/operations/node-lifecycle-and-recovery.md`. r[molten.node.unclean_run_classification]

## Phase 4: Validation

- [x] [serial] Repository-wide validation, review, sync and archive (parent). r[molten.node.control_service_pacing] r[molten.node.nixos_service_lifecycle] r[molten.node.unclean_run_classification]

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

## Verification (2026-12-01, module VM rail on R3 `936111363`)

- `anix run .#nixos-vm-molten-module` on leviathan: the VM test built and passed (`test script finished in 137.58s`), reusing the binding the coordination check built.
  - **Clean reboot:** the next start reports `unclean_classification=none`.
  - **Idle writes:** one idle serve run wrote 344,064 bytes in 60 s, under the 4 MiB bound (R2 wrote 19-34 MB/s).
  - **`systemctl kill --signal=KILL molten.service`** and **SIGKILL of the serve child:** the next start records `unclean_classification=blake3:…` and no denial receipt.
  - **Power loss (the VM killed and restarted):** the next boot classifies the run (`unclean_classification=blake3:…`) and writes no denial receipt.

## Verification (2026-12-01, Aspen R4 integration)

R3 ran this change on the production cohort `onix-home-lan-3vm-v1`. The paced loop ran as declared, and the receipted unclean-run classification restarted molten-vm-bd1 after the vm-power-loss cut without an operator step. One defect it exposed is closed by the archived `pace-denied-serve-runs`: the module loop reran a run denied before its first tick at once. On the integrated R4 tree (the five R4 changes merged on `9b6747e17`):

- `cargo fmt --all --check`: clean. Strict `cairn validate` and the proposal, design and tasks gates of every current change: pass.
- `aremote 'cargo octet check --artifact-dir target/octet'`: `Status: clean`, 0 findings. `aremote 'cargo nextest run --profile ci'`: 2955 passed, 43 skipped.
- `anix build --keep-going` of all 138 `checks.x86_64-linux.*`: 137 built. `cap-std-store-authority` rejected the ambient `std::fs` calls of the new chunk-store repair tests in `src/chunk/store/layout/tests.rs`. After they moved to `layout/tests/repair.rs` (`650bef04a`), `cap-std-store-authority`, `cap-std-test-workspaces` and `clippy` build, the 8 `blocks::layout` tests pass and Octet stays clean.
- `anix run .#nixos-vm-molten-module`: passed.
