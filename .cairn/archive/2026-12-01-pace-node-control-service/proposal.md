## Why

At R2 the node daemon's `node serve` ran `max_ticks` ticks with no wait, and the NixOS module looped it back to back: each guest wrote 19-34 MB/s of heartbeats that nothing reads. The unit was ordered only after `network-online.target`, so at guest shutdown the serve run's source verifier lost the nix daemon, the loop exited 1 and no shutdown receipt was written. ExecStop ran `node stop` while a serve run could still be mid-tick. After any unclean stop (power loss, SIGKILL) restart was refused, so every VM power loss needed a human.

## What Changes

- `node serve --tick-interval-ms <1..=60000>` (CLI default 1000) waits one interval after an idle tick, polling every 100 ms for ingress, a control request or `--stop-marker <state-root-relative path>`. The wait sits behind an injectable clock port. The interval is bound into every heartbeat, every service-run receipt and the supervisor run key.
- `nixosModules.molten`: options `tickIntervalMs` (default 5000) and `uncleanRestart` (`deny` | `classify`, default `deny`); ordering after `nix-daemon.socket` and `nix-daemon.service`; the loop exits 0 when a serve run fails while the stop marker exists; ExecStop waits up to 20 s for the main process before `node stop`.
- `node run --unclean-restart deny|classify`. `classify` writes a receipted `node-unclean-run-classification-v1` from state-root evidence and restarts only when no control work, open job or adapter with unknown effects was pending. It never writes a shutdown receipt.
- Each runtime adapter gets a declared crash class.

## Impact

- **Files**: `src/node/daemon/{service,lifecycle,records,state,stamping,vocabulary,listen,live}/**`, `src/node/daemon.rs`, `src/node/daemon/tests/**`, `src/cli/ops/node/{command/base.rs,parts/lifecycle/p000/body.rs}`, `nix/modules/molten.nix`, `nix/vm-molten-module.nix`, the `molten-module-eval` check in `flake.nix`, `docs/nixos-service-module.md`, `docs/handbook/node-workflows/diagnosing-restart-and-lock-inconsistency.md`, `docs/technical/operations/node-lifecycle-and-recovery.md`.
- **Behaviour**: `deny` stays R2's refusal byte for byte. Service-run receipts grow an 18-field form and heartbeats a 10-field form; the 15/17- and 9-field forms still parse.
- **Non-claims**: no crash-consistency theorem for the state root (writes are not individually synced); a node with native service hosting selected always denies classification; the VM rail's new phases have not run.
