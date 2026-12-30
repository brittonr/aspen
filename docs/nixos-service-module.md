# NixOS service module

The flake exports `nixosModules.molten` for one explicitly supported local
profile: a bounded control-service loop on the loopback transport. It is not a
WAN, consensus, actor-recovery, or production-readiness profile. The separate
[`nixosModules.molten-coordination`](#live-raft-coordination-module) runs the
live Raft coordination service of a static three-voter cohort beside it.

## Supported lifecycle

The module runs a dedicated `molten` system user and a systemd service that:

1. Initializes the exact state root once, if no node config exists.
2. Copies the operator-selected `source-gate-trust.json` into the state root.
3. Runs startup admission (`node run --unclean-restart <uncleanRestart>`) and
   records `startup.preserves`. After an unclean stop, `deny` refuses the start;
   `classify` starts only through a receipted classification (see below).
4. Runs `molten node serve --tick-interval-ms <tickIntervalMs> --stop-marker stop`
   in bounded runs of `maxTicks` ticks. An idle tick waits one interval before the
   next; pending ingress, a pending control request or the stop marker ends the
   wait within 100 ms, and a tick that did work does not wait. The supervised loop
   restarts a completed or failed bounded run according to `Restart`. A run that
   fails while the stop marker exists lost the shutdown race (for example its
   source verifier lost the nix daemon), so the loop exits 0 instead of failing.
   A serve run that returns its receipt before using all its ticks, without doing
   work and not at the stop marker, returns no sooner than one interval after it
   began. That covers a run denied before ticking because any
   `control/service/service.lock.preserves` already exists (for example one an
   earlier startup's killed run left), and a run that fails on a tick, such as an
   unparsable envelope under `control/iroh-ingress/<topic>/`. Such a run still
   prints `decision=deny`, writes its receipt and exits 0. Only the stop marker
   ends the wait (within 100 ms); pending work does not, since the run cannot
   serve it. A persistent lock denial therefore repeats once per interval with
   the same receipt ref, instead of about three runs a second, and the unit stays
   `active`: watch the journal for `decision=deny`. A leftover lock does not clear
   itself; see
   [diagnosing restart and lock inconsistency](handbook/node-workflows/diagnosing-restart-and-lock-inconsistency.md).
5. On stop, writes the stop marker, waits up to 20 s for the main process to exit
   (the serve run ends at the next tick boundary, within one 100 ms poll when idle),
   and only then runs `molten node stop`, retaining the bounded shutdown and control
   receipts. Stop-command failures remain failures. Under `classify`, `node stop` runs
   only when the main process has exited and no `control/service/service.lock.preserves`
   remains, which is the state a serve run that ended at the stop marker leaves. A
   SIGKILL of the unit or of the serve child, an OOM kill, a panic, an `Err` that
   left the lock, or a serve run still busy (for example in source admission) after
   the 20 s wait, all leave the run unclean for the next start to classify, whatever
   exit status the loop reported. A crash between serve runs, when no service lock
   exists and the loop has exited, still gets a `node stop`: no serve run was active.
6. Signals whatever remains of the owned service control group; the loop's
   termination trap exits instead of waiting for another source-admission/tick
   iteration.

The unit is ordered after `network-online.target`, `nix-daemon.socket` and
`nix-daemon.service`, so at shutdown the nix daemon outlives the node's stop. It
does not `Require` the daemon: without it, source admission fails closed anyway.

The loop is deliberately bounded per run. The service does not claim an
unbounded daemon, continuous lease ownership, or a production SLO.
The unchanged 30-second shutdown budget remains a hard bound. A forced timeout
is not a clean stop; the VM rail checks the service's actual successful stop
result and inactive state, not just the presence of a shutdown receipt.

### Write volume

Each idle tick writes one content-addressed heartbeat bound to the interval, a
control-loop heartbeat and loop receipt, and their ledger imports. The unit test
`idle_ticks_write_a_bounded_volume` measures 2,425 bytes of new or changed state
per idle tick (19,401 bytes over 8 ticks, including the run's lock and receipt).
At the default 5,000 ms interval that is about 0.5 KiB/s of new state, about
40 MiB a day that stays in the state root, since nothing collects old heartbeats.
Rewrites with identical bytes (the loop heartbeat, loop receipt and their import
receipts) are invisible to that measurement and add a few KiB per tick of
device writes [inference, not measured]. R2's unpaced loop wrote 19-34 MB/s per
guest. The opt-in VM rail prints the serve process's `write_bytes` over 60 idle
seconds and fails above 4 MiB.

### Unclean restart classification

With `uncleanRestart = "classify"`, a start that finds a startup receipt without
a clean shutdown receipt gathers durable evidence from the state root only and
writes `node-unclean-run-classification-v1`, naming the previous startup and run,
the evidence refs it checked, the classifier's source binding and its decision.
It recovers (`recovered-after-unclean-stop`) only when all of these hold:

- the previous startup and current-run binding parse and agree, and the run was
  active (its node lock binds it, with no shutdown or completion recorded);
- no control request is pending, which also covers a request a killed serve run
  processed but never archived;
- a leftover control-service lock binds the previous startup (recovery retires it);
- the last health receipt, if any, records no open job;
- every adapter the startup started has crash class `stateless` or `durable-local`.

A recovery imports the classification, records it as the run's terminal
observation, writes a restart health receipt whose heads bind the classification
and which names no shutdown receipt, and continues startup. A denial writes only
`unclean-run-classification-denial.preserves` and fails with the unchanged
restart error plus the denial ref, leaving the human recovery path. No path ever
writes `shutdown-receipt.preserves`. `classify` asserts that no process of the
previous run is still alive; under systemd, `KillMode=control-group` ensures that
before `ExecStartPre`.

Crash classes of the twelve adapters a node starts (starting one only writes its
start receipt; the class describes what this binary does under the adapter's name):

| Adapters | Class | Why |
| --- | --- | --- |
| `ledger`, `registry`, `chunks`, `jobs`, `control` | `durable-local` | Control dispatch and the service loop write only content-addressed or state-root-confined records, and readers verify refs or parse bytes. |
| `storage` | `durable-local` | Addressable-actor stores in the state root, used only under native hosting. |
| `cache`, `remote-dataspace`, `coordination`, `plugin-host`, `catalog-mcp` | `stateless` | The node daemon performs no effect for them; coordination runs in its own unit over its own durable log. |
| `services` | `stateless`, or `unknown` when the interrupted serve run recorded native hosting in its service lock (`native-hosting "true"`) or the root holds the `service-host-startup` selector at classification | Hosted native services perform collaboration effects outside the state root. |

State-root writes are not individually synced, so power loss can drop or tear
recent writes; a read that then fails to parse or to match its binding denies the
classification. A node with native service hosting selected always denies, and
its power loss stays an operator step.

### Continuous event-driven daemon mode and `classify-v2` WAL recovery

Alongside the legacy bounded `--max-ticks` loopback profile used by `nixosModules.molten`, the node daemon runtime (`src/node/daemon/`) implements continuous event-driven serving and additive WAL intent reconciliation:

- **Continuous event-driven router (`ContinuousDaemonRouter`).** [`src/node/daemon/listen/router.rs`](../src/node/daemon/listen/router.rs) and [`src/node/daemon/service/continuous.rs`](../src/node/daemon/service/continuous.rs) run `serve_control_live_continuous` past legacy `--max-ticks` bounds until an explicit shutdown signal, stop marker, or control `shutdown` request arrives, with zero steady-state idle disk writes (remaining within the `<= 0.5 KiB/s` steady new-state and `<= 4 MiB / 60 s` VM process-write ceiling). A single shared native `iroh::protocol::Router` mounts only explicitly enabled, currently implemented ALPN handlers (`molten/mesh-pool/2`, handle-rooted `/iroh-bytes/4`, and Aspen-scoped `/iroh-gossip/1` with plaintext `PeerData` and stock `GossipAddressLookup` suppressed, plus optional `molten/fabric-wit-rpc/1` or `molten/observe/1` only when an implemented handler is supplied); disabled or unimplemented ALPNs are never advertised and fail closed at QUIC TLS handshake. Legacy bounded `--max-ticks` serving remains unchanged.
- **WAL intent reconciliation (`--unclean-restart classify-v2`).** [`src/node/daemon/lifecycle/recovery_v2/mod.rs`](../src/node/daemon/lifecycle/recovery_v2/mod.rs) and [`src/node/daemon/lifecycle/wal.rs`](../src/node/daemon/lifecycle/wal.rs) add the CLI mode `node run --unclean-restart classify-v2`, leaving `--unclean-restart deny` and legacy `--unclean-restart classify` (`v1`, `node-unclean-run-classification-v1`) untouched. `classify-v2` emits `node-unclean-run-classification-v2` (and never writes `shutdown-receipt.preserves`): cleanly checksummed `node-wal-intent-v1` records bound to the interrupted startup in local domains (`node-metadata`, `raft-log-hard-state`, `local-dataspace-checkpoint`) are reconciled; interrupted pre-effect external intents (`external-effect` in `pre-effect-pending`) are projected strictly as `Uncertain` without silent replay; and any WAL/Redb truncation, frame corruption, BLAKE3 checksum mismatch, startup or service-lock binding mismatch, tampered startup receipt, or unknown adapter crash class fails closed into [`crates/molten-playback/src/wal_quarantine/mod.rs`](../crates/molten-playback/src/wal_quarantine/mod.rs) (`<wal-quarantine-record-v1 "aspen.wal-quarantine-record.v1" ...>`, `WalQuarantineReason`). `services.molten.uncleanRestart` in `nixosModules.molten` currently continues to accept `"deny"` and `"classify"` for the bounded loopback profile.


## Options

| Option | Meaning |
| --- | --- |
| `services.molten.enable` | Enable the service. |
| `services.molten.package` | Exact signed source-binding output containing `bin/molten`, identical to the operator-selected trust document's `output`. Required; the ordinary development `default` package is not interchangeable with the selected output. |
| `services.molten.nodeId` | Node identity used only for the first `node init`. |
| `services.molten.stateDir` | Absolute state directory. Defaults to `/var/lib/molten`. |
| `services.molten.sourceTrustFile` | Operator-selected `source-gate-trust.json`. Required. The file is copied at start; it is not embedded in the Nix store. |
| `services.molten.linuxObservationSelection` | Optional state-root-relative signed observer selection; switches to one bounded serve per explicit start. Defaults to unset. |
| `services.molten.maxTicks` | Bounded ticks per service run. Defaults to 3600, about five hours per idle run (and per source admission) at the default interval. |
| `services.molten.tickIntervalMs` | Wait between idle ticks, 1-60000 ms. Defaults to 5000. Bound into every heartbeat, service-run receipt and the supervisor run key. |
| `services.molten.uncleanRestart` | `deny` (default) or `classify`; how a start treats a previous run without a clean shutdown receipt. |
| `services.molten.maxRequestsPerTick` | Bounded requests per tick. Defaults to 16. |
| `services.molten.restartSeconds` | Delay before restarting a failed bounded run. |
| `services.molten.timeoutStartSeconds` | Startup budget for source-closure measurement. |

A custom `stateDir` must already exist and be writable by the `molten` user;
the default `/var/lib/molten` is created and owned through `StateDirectory`.
The service sets `ProtectSystem=strict`, `ProtectHome=true`, `PrivateTmp=true`,
`NoNewPrivileges=true`, and writes only the selected state directory. It does
not open a firewall port or inherit the VM fixture's fixed peers.

With `linuxObservationSelection` set, the unit is not wanted at boot and NixOS
does not restart it on a configuration switch. Systemd does not retry a failed
run, and a successful serve does not enter the normal loop. Provision a current
boot-bound selection and a fresh independently signed reader grant before each
explicit start or restart. The module only forwards the locator; node admission
still checks trust, the exact window, and readiness. This does not provision,
rotate, or collect observation windows.

## Example

```nix
{
  imports = [ inputs.molten.nixosModules.molten ];

  services.molten = {
    enable = true;
    package = inputs.molten.packages.${pkgs.system}.molten-startup-source-binding;
    nodeId = "node:example";
    sourceTrustFile = "/run/secrets/molten-source-gate-trust.json";
  };
}
```

The selected trust file must name this exact output, its signer, binding, policy, and profile. It is authenticated startup evidence, not authority. A fixture signer or synthetic grant is not a supported operator configuration. The module refuses a build attestation output as `package`.

### Provenance: runtime binding and build attestation

`packages.<system>.molten-startup-source-binding` is one hermetic derivation (`nix/startup-source-binding.nix`, producer profile `molten-nix-source-binding-v2`) with two outputs. The operator signs both with the source-signer key.

- **Runtime binding (`out`, shipped to nodes).** `bin/`, `policy`, `profile`, the gate cohorts and receipts, `binding.json`, and `runtime-closure`: the measured listing of the candidate's runtime closure, the paths its binaries load. `binding.json` names the attestation only by `provenance_ref`, the BLAKE3 of the attestation's `build-closure` bytes. The derivation's `outputChecks` refuse a reference from `out` to the attestation or to a candidate or gate derivation, and `checks.<system>.startup-source-binding-runtime-closure` requires that `out`'s whole closure contains no `.drv`, equals its listing plus itself, and stays under the declared size bound.
- **Build attestation (`attestation`, `packages.<system>.molten-startup-source-attestation`, never deployed).** The six measured build, compiler and runtime graphs, `build-closure` with a BLAKE3 NAR identity for every build input, `candidate.drv`, and `attestation.json`, which names the candidate, source, toolchain, policy and profile identities. Its closure is the whole build closure (about 78.5 GiB and 21,249 paths at 2026-11-30), so it stays on the build or approval host.

Node startup verifies, by itself: the output signature by the selected key; `binding.json` against the trust selection; the retained policy, profile and runtime-closure bytes; the executing ELF bytes; the gate cohorts and the Octet receipt; that the output's signed Nix closure is exactly its runtime listing plus itself; and the NAR identity of every listed runtime path. It records `node-source-binding-validation-v2` with the producer profile and `provenance_ref`. It never reads the build closure. That the binary was built from the attested source, toolchain and closure is taken on the operator's signature; re-measuring the build closure on a node would only show that the node's copy of the build inputs is intact.

The approval host checks the build provenance before it signs or approves:

```sh
molten source-binding verify-attestation \
  --nix "$(command -v nix)" --public-key "$(cat source-signer.pub)" \
  --runtime /nix/store/…-molten-node-source-binding-v2 \
  --attestation /nix/store/…-molten-node-source-binding-v2-attestation \
  --rebuild --out attestation-verification.preserves
```

It authenticates both outputs by the key, requires the runtime output's closure to be its listing, requires `provenance_ref` to name the attestation's `build-closure` bytes and the attestation's candidate to be the binding's, checks that both `bin/molten` copies are the bound executable, and NAR-measures every runtime and build path. `--rebuild` also rebuilds the candidate derivation (`nix build --rebuild`) and requires bit-identical outputs: the one check that does not rest on the signer. The `node-source-attestation-verification-v1` record it writes is approval evidence only; it grants no startup admission and no production authority.

### Packaged consumers without the module

A downstream system that runs `molten` directly, such as an OnixOS service unit, needs the same inputs as the module:

- **Executable.** Use `bin/molten` from the signed runtime binding, `packages.<system>.molten-startup-source-binding`. The same output serves hosts and VM guests: its closure is the candidate runtime closure, not the build closure. Startup measures `/proc/self/exe` and admits only the executable bytes the binding measured. `packages.<system>.molten` (`default`) is the candidate that the binding compiles and copies into its `bin/`. Pin the binding output, not the candidate, so that the executable and the trust file's `output` name one selected store path. Never deploy the attestation output.
- **Trust.** Install the operator-selected `source-gate-trust.json` (schema `molten-node-source-trust-v1`) in the initialized state root before `node run`. It names the absolute `nix` verifier, the exact binding output, the signer's public key, and the binding, policy and profile refs. The output must be signed by that key.
- **Verifier.** The `nix` named in the trust file must support `nix-command` and the `blake3-hashes` feature.
- **State root.** Pass an explicit absolute `--state-root` to every command: `node init` once with `--node-id`, then `node run`, `node serve` and `node stop`.
- **Working directory.** Any directory works. The node reads no repository files: its in-node source-gate consumers validate receipts against the Octet configuration compiled into the executable (see [startup source evidence](node-state-filesystem-authority.md#startup-source-evidence-and-operator-refresh)).

Without trust, or with trust that does not authenticate the running executable, `node run` and `node serve` both perform source admission and exit non-zero before they write a startup receipt or lock.

## Live Raft coordination module

`nixosModules.molten-coordination` runs `molten reliability service` for one
member of a static three-voter `molten.live-cohort.v1` cohort. It runs beside
`services.molten`, never instead of it: coordination startup admits the node's
startup source gate and reads the node daemon's current startup and health
receipts in the same state root (`services.molten.stateDir`), so the module
asserts that `services.molten` is enabled and that both use the same package.

| Unit | Runs |
| --- | --- |
| `molten-cohort-keys.service` | Oneshot, as root. Copies the operator, probe and transport seeds into `keysDir` (`operator.key`, `probe.key`, `transport.key`, mode 0400) and the public manifest into `keysDir/public/keys.json`, all owned by `molten`. The sources may stay root-owned. |
| `molten-coordination-authority.service` | Oneshot, as `molten`, after `molten.service`. Retires the root's previous grant-bound authority (`identity/coordination-{operator,policy,grant,probe}.json` and `coordination-bootstrap.preserves`), then runs `reliability live-authority --cohort --keys --node --out`, `reliability provision --state-root --operator-key --policy --grant --probe-key`, `reliability transport-key --state-root --key` (only when no transport key is installed; a different installed key fails the unit), installs or retires the production-admission selection, records the node's current health receipt with `node status --state-root`, and runs `reliability service init --state-root`. Seed copies are deleted from `/run/molten-artifacts/molten-coordination-authority`; `policy.json`, `grant.json` and `readiness-admission.json` remain there. |
| `molten-coordination.service` | `reliability service serve --state-root`, stopped by `reliability service stop --state-root`, `Restart=on-failure`. It has the node unit's hardening (`ProtectSystem=strict`, `ProtectHome`, `PrivateTmp`, `NoNewPrivileges`, `RestrictAddressFamilies`, writes only the state root) and declared `MemoryMax=`, `TasksMax=` and `LimitNOFILE=`. It is `PartOf` the authority unit. |
| `molten-coordination-renew.timer` | `renewOnCalendar` (daily, `Persistent=true`). Restarts the authority unit, which issues a fresh grant and then restarts a running coordination service on it. A stopped coordination service stays stopped. |

Every authority start, including boot and renewal, lowers a fresh grant: the
cohort caps a grant at 24 hours, `reliability provision` refuses to replace an
installed authority, and `service init` refuses a bootstrap bound to another
grant. The transport key and the Raft durable state are kept. If the authority
unit fails after retiring the old grant, the coordination service cannot start:
renewal fails closed. Grants run from issue time, so with the 24-hour maximum a
late daily renewal can leave a member without a current grant for up to the
timer's one-minute accuracy; the next renewal or a manual
`systemctl restart molten-coordination-authority` recovers it.

| Option | Meaning |
| --- | --- |
| `services.molten-coordination.enable` | Enable the coordination units. |
| `services.molten-coordination.package` | Defaults to, and must equal, `services.molten.package`. |
| `services.molten-coordination.member` | This host's member name in the cohort and in the key manifest. |
| `services.molten-coordination.cohortFile` | The `molten.live-cohort.v1` document that every member and the controller lower identically. |
| `services.molten-coordination.operatorKeyFile`, `probeKeyFile`, `transportKeyFile` | Absolute runtime paths of 32-byte Ed25519 seeds, each a JSON byte array. Nix path literals are refused so seeds never enter the store. |
| `services.molten-coordination.publicKeysFile` | The cohort's `onixos.live-public-keys.v1` manifest. |
| `services.molten-coordination.keysDir` | Assembled key directory under `/run`. Defaults to `/run/molten-cohort/keys`. |
| `services.molten-coordination.productionAdmission.{environment,policyFile,environmentFile}` | All or none. When set, the authority unit replaces `production-admission/` with exactly `{policy.preserves,environment.json}` and then installs the `molten.production-admission-selection.v1` selection `production-admission.json` naming `environment`. When unset, it deletes the selection and `production-admission/`, so the service keeps the bound production denial. The module only installs files; the service verifies the policy and decides on its own startup source binding, admitting only when the policy names it ([procedure](live-raft-production-admission.md)). |
| `services.molten-coordination.memoryMax`, `tasksMax`, `limitNOFILE` | Declared limits: `4G`, 1024 and 8192 by default. |
| `services.molten-coordination.renewOnCalendar` | Renewal schedule. Defaults to `daily`. |

The module opens no firewall port. A deployment opens each member's peer and
client-bind UDP ports to the other members and its public endpoint to the
controller. The coordination operator seed sits on every member, as in the
campaign rail: it is coordination authority, not production approval.

```nix
{
  imports = [
    inputs.molten.nixosModules.molten
    inputs.molten.nixosModules.molten-coordination
  ];

  services.molten-coordination = {
    enable = true;
    member = "aspen1";
    cohortFile = ./cohort.json;
    operatorKeyFile = "/run/secrets/vars/molten-cohort-operator/operator.key";
    probeKeyFile = "/run/secrets/vars/molten-cohort-node/probe.key";
    transportKeyFile = "/run/secrets/vars/molten-cohort-node/transport.key";
    publicKeysFile = ./keys.json;
  };
}
```

### After a member's disk is replaced

A member whose Raft namespace is empty when the service starts rebuilds on its own. The other members keep running, and membership does not change:

1. Replace the disk and restore or re-provision the member's node state root, grant and keys as for a new host, so `molten-coordination-authority.service` runs `reliability service init` as usual. Do not copy another member's Raft namespace, and do not restore an old copy of this member's own.
2. Start the service; it also starts on its own at boot. The first durable record it writes is the rebuild marker. The member is not ready while it rebuilds: health reports `rebuilding` and signed readiness is denied. It votes again after one election, at its fence term, once that term's leader has committed an entry.
3. Wait until readiness passes before stopping any other member. In a three-member cohort, the rebuild needs both other members up; a member that stays down only delays it.

A cohort whose members all start with empty namespaces (the full-cohort reset) takes the same path: every member hears that every other one is empty and the cohort elects normally, in whatever order the members start. It needs all members up before its first election.

Outside the declared failure model:

- **Two members losing their state at once**, or a member losing it while another has never joined. The cohort stays safe but may stay unavailable; reset the whole cohort.
- **Restoring a member from a stale backup** of its own Raft namespace. It is not empty, so it starts as a voter. Its leader moves it into a rebuild (`RebuildRequired`) when it fails an append below what it acknowledged, but a vote it grants before that is not prevented. Wipe the namespace instead.

## Validation boundary

`checks.x86_64-linux.molten-module-eval` consumes the public, system-independent
`nixosModules.molten` export and forces complete NixOS configuration admission
with both explicit package/trust inputs, rejecting either missing input. It also
requires the unit to be ordered after both nix-daemon units without requiring
them, the serve command to carry `--tick-interval-ms` and `--stop-marker stop`,
`node run` to carry the selected `--unclean-restart`, the stop script to wait for
the main process before `node stop` (and, only under `classify`, to skip it while
the main process lives or the service lock remains), and refuses an interval of 0 or 60001 and an unknown restart
mode. The VM fixture consumes that same export. Evaluation does not prove a boot or service.
The [external-consumer readback](../evidence/integrated-cutover-2026-11-16/public-module-consumer.json)
also evaluates the example's exported module into a complete NixOS system
derivation, separately from the retained VM execution below.

`checks.x86_64-linux.molten-coordination-module-eval` evaluates
`nixosModules.molten-coordination` beside `nixosModules.molten` into a complete
NixOS system with and without a production-admission selection. It refuses a
partial selection, a missing cohort or seed, a seed given as a Nix path
literal, a key directory outside `/run`, a second package, a build attestation
selected as the node package, an invalid member
name and a disabled node service. It also checks the declared limits, the
copied hardening, the unit dependencies and the daily timer.

`checks.x86_64-linux.nixos-vm-molten-coordination` boots three VMs from one
fixture cohort with the v2 runtime binding, a build-local binding
signature and build-generated cohort keys (operator decision 4's disposable
campaign material). Every member must reach a quorum-ready
`reliability service status`. The test then renews one member's grant and
requires a different grant and quorum again, stops two voters and requires the
third to lose readiness, and restarts them and requires quorum again. It is
fixture execution on one KVM host: not operator trust, production admission,
a multi-host claim or release evidence.

The opt-in `apps.x86_64-linux.nixos-vm-molten-module` builds a NixOS VM test using the selected binding output, with `uncleanRestart = "classify"`. It boots the module, checks startup, restarts and stops the service, then reboots cleanly during a ticking serve run and requires a fresh shutdown receipt, a service-run receipt that records `<stopped "true">`, the stop marker and a `pass` decision, and an ordinary start. It prints the idle serve process's `write_bytes` over 60 s (failing above 4 MiB), SIGKILLs the whole unit and then the serve child alone and requires each to restart automatically through a receipted classification, and cuts power during an idle serve run (after a `sync`) and requires the next boot to classify and start. It then checks absent, stale-binding, wrong-key and wrong-output trust, an altered executing binary, and a privately bind-mounted altered retained policy before new startup evidence. Its fixture signer stays root-only under `/var/lib/molten-trust-fixture`, outside the service state root; only the public trust selection is made accessible to the service. This VM-local signer does not establish independent operator selection. The VM rail is deliberately not a flake check because its cold closure is large. The reboot, SIGKILL and power-loss phases were added with `pace-node-control-service` and have not yet run.

The declared test profile supplies 8 vCPUs and 8 GiB and copies the complete
closure into a local read-only Nix store image instead of accessing it through
host-store 9p. Every retained member is still measured. Each startup wait and
the service startup deadline remain 3,600 seconds; the aggregate driver bound
is 14,400 seconds, raised from 7,200 for the three extra starts of the reboot,
SIGKILL and power-loss phases. Substituters remain disabled inside the fixture.

The image is a read-only lower layer. An explicit private writable overlay
permits Nix boot registration and `.links` bookkeeping; source verification
still measures the guest's actual store view. The first
[store-image attempt](../.cairn/archive/2026-11-16-observe-real-vm-storage-denial/evidence/module-store-image-readonly-failure-2026-11-16.json)
failed at that registration/signing step because the overlay defaulted off.

An earlier run booted/restarted/stopped the module but failed an incidental negative assertion. A later [2-vCPU/2-GiB attempt](../.cairn/archive/2026-11-16-observe-real-vm-storage-denial/evidence/module-vm-startup-timeout-2026-11-16.json), including the shutdown correction, timed out during initial source admission before lifecycle or trust-denial assertions. The new profile captures bounded, best-effort read-only unit/journal/process diagnostics if startup fails; neither the larger resources nor the store image proves the timeout's cause or a passing rerun. A completed exact-package/profile run, successful bounded stop and all trust/source denials remain required before external qualification.

The [completed store-image/overlay attempt](../.cairn/archive/2026-11-16-observe-real-vm-storage-denial/evidence/module-store-image-overlay-pass-2026-11-16.json)
passed startup, restart, successful bounded shutdown and all six trust/source
denial controls with the unchanged deadlines. Its exact test derivation and
selected binding are recorded; the private original driver log is content-bound
by BLAKE3. This is fixture execution evidence, not independent operator trust,
qualification of later builds/profiles, or a production startup-latency claim.
