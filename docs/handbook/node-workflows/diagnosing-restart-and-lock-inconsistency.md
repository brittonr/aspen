# Diagnosing restart and lock inconsistency

Mode: Troubleshooting

A node restart error is a reason to identify the last observed boundary, not permission to clear a lock. Preserve the selected root, non-secret lifecycle artifacts, and collection context before attempting further effects. This guide is source-checked and was not executed for this document. The [operator runbooks](../../production-operator-runbooks.md) remain the operational review authority; the [lifecycle companion](../../technical/operations/node-lifecycle-and-recovery.md) supplies background rather than an automatic repair procedure.

## First distinguish observation from mutation

`node status` is not a neutral diagnostic: it writes health and control receipts and imports them. Prefer inspecting existing captured artifacts before creating a new observation. `node show` reads a supplied Preserves artifact and prints its supported summary; the summary is not canonical verification or a process probe.

For a reviewed non-secret artifact, this command's spelling and behavior are supported by the [Show declaration](../../../crates/molten-cli/src/cli/ops/node/command/base.rs), [main alias](../../../src/main.rs), and [show shell](../../../crates/molten-cli/src/cli/ops/node/lifecycle/status.rs). Source-checked; not executed.

```sh
: "${LIFECYCLE_ARTIFACT:?Set a preserved non-secret lifecycle artifact path}"
molten node show "$LIFECYCLE_ARTIFACT"
```

Record configuration, identity receipt, startup, shutdown, and active-lock presence separately. Also record permission or read failures: an inaccessible root is not evidence of an empty root. The path-based compatibility inspector returns `Empty` if opening fails, whereas the root-bearing inspection API exposes errors. Do not use that convenience classification as an incident inventory by itself.

## Symptom: restart lacks a clean shutdown receipt

**Discriminating evidence:** restart requires clean completion for the exact current run and no active lock. Startup and shutdown filenames alone are insufficient: missing, unreadable or conflicting run/completion records reject restart. Separate runs may have identical startup bytes, so compare the run binding and its previous-run link as well as startup content.

**Safe next action:** identify the previous startup and retain any control, adapter, and shutdown-attempt evidence. Determine whether shutdown admission was denied, never attempted, or interrupted during effects. A human recollection that the process ended cannot substitute for the missing boundary evidence.

**Stop condition:** if effect completion is unknown, stop before another run or stop attempt. Do not delete the lock, synthesize shutdown receipts, or initialize over the root. The only automatic path is the receipted classification below; outside it there is no arbitrary-crash recovery recipe.

### Receipted classification (`node run --unclean-restart classify`)

`node run` defaults to `--unclean-restart deny`, which keeps the refusal above. With `classify` (the NixOS module's `uncleanRestart = "classify"`), the start gathers evidence from the state root only and writes `node-unclean-run-classification-v1`. It recovers the run only when the previous startup and current-run binding parse and agree and the run was active, no control request is pending, any leftover control-service lock binds that startup, the last health receipt records no open job, and every started adapter has a `stateless` or `durable-local` crash class (see the [service module](../../nixos-service-module.md#unclean-restart-classification)). A recovery imports the classification, retires a killed serve run's service lock, writes a restart health receipt whose heads name the classification, and starts; it never writes a shutdown receipt. Any failed check writes only `unclean-run-classification-denial.preserves` and returns the unchanged refusal with the denial ref.

**Discriminating evidence:** the classification or denial receipt names each check and the refs it examined; the denial's diagnostics say which check failed. Read the record itself: `node show` prints no summary for this receipt kind.

**Safe next action:** after a denial, follow the human path above: the denial is evidence, not a repair. Never run `classify` while any process of the previous run may still be alive; it asserts that none is, which systemd guarantees for the module unit through `KillMode=control-group`.

**Stop condition:** a node whose root holds the `service-host-startup` selector always denies, because hosted native services act outside the state root. Its power loss stays an operator step.

## Symptom: the classification names a torn record

**Discriminating evidence:** a classification denial whose diagnostics contain `torn node-state record <path>: empty (0 bytes)` or `torn node-state record <path>: undecodable (<n> bytes)`, for example `startup-run-bound: preserves error: torn node-state record control/node.lock.preserves: empty (0 bytes)`. A supervised `node serve` that fails naming a torn `control/service/<ref>.service-run-receipt.preserves`, or a serve run whose ingress scan names a torn `control/iroh-ingress/<topic>/<ref>.envelope.preserves`, is the same condition. The record lost its bytes, typically to a power cut while an older binary wrote it in place; current binaries [publish](../../../src/node/daemon/state/storage.rs) every record a start or serve run reads through a synchronized stage, so a cut leaves the previous or the new whole record. A diagnostic without `torn`, such as `control-service lock binds another startup`, is a record that decodes to a conflicting value and belongs to the symptoms above. Every start repeats the same denial, and under the module systemd restarts it every `restartSeconds`.

**Safe next action:** the torn record is not evidence of the run it would have recorded, so neither `classify` nor a hand edit can recover the root. Stop the unit and move the node root aside whole, keeping every file as incident evidence, then start the unit again: the module initializes a fresh root because no node config exists. Source-checked against the [module](../../../nix/modules/molten.nix) and the [coordination module](../../../nix/modules/molten-coordination.nix); not executed for this document.

On a member that also runs the coordination module, the node root holds the member's Raft durable state too. Before moving the root aside, stop and mask `molten-coordination.service`, `molten-coordination-authority.service` and `molten-coordination-renew.timer`, so nothing starts coordination on the fresh root. Leave them masked until the cohort re-admits the member through its own procedure; that procedure resets all members together, never a subset, and unmasking happens only after it.

```sh
: "${STATE_DIR:?Set the node state root, for example /var/lib/molten}"
# Coordination members only:
systemctl stop molten-coordination-renew.timer molten-coordination.service molten-coordination-authority.service
systemctl mask molten-coordination-renew.timer molten-coordination.service molten-coordination-authority.service
# Every member:
systemctl stop molten.service
mv -- "$STATE_DIR" "$STATE_DIR.torn-$(date -u +%Y%m%dT%H%M%SZ)"
systemctl start molten.service
```

The start script recreates the state directory with `install -d -m 0700` and runs `node init` when `config.preserves` is absent. For a custom `stateDir` whose parent the `molten` user cannot write, recreate it empty, owned by `molten` with mode `0700`, before the start. The fresh root resolves a new node identity and has no ledger, run or service history.

**Stop condition:** do not truncate, delete or rewrite the torn file, copy records between roots, or initialize over the old root. Anything bound to the old root's identity or history (cohort membership, coordination state, retained evidence) must be re-established through its own procedure.

## Symptom: dispatch requires an active node lock

**Discriminating evidence:** the dispatcher calls `require_active_lock` before selecting a pending request. Missing `control/node.lock.preserves` is distinct from an empty inbox. A stopped node normally has shutdown evidence and no active lock; an initialized node has neither startup nor shutdown. A denied startup can already have published a startup receipt before lock installation.

**Safe next action:** classify the complete lifecycle set and inspect the startup decision. Match the intended root against the root used to collect evidence. If this is a genuinely new local exercise, choose a separate fresh root rather than repurposing the incident root.

**Stop condition:** do not create a lock by hand or dispatch against another root merely because it contains a similarly named request. Capability-bound entries are scoped to their originating root and namespace.

## Symptom: lock is stale for the current startup

**Discriminating evidence:** `require_active_lock` compares both startup and run refs against the current canonical run binding. An old run cannot borrow a new run's identity even when their startup refs match. A readable stale lock is distinct from a missing lock, malformed artifact or observation read error.

**Safe next action:** retain both artifacts and identify whether they came from different attempts, an incomplete restore, or concurrent writes. These are hypotheses to investigate, not diagnoses proved by the message. Compare canonical content and provenance rather than modifying the lock to match the latest filename.

**Stop condition:** suspend dispatch while startup binding remains unresolved. Renaming host directories is not a reliable retargeting mechanism for a process that already holds an open `DirectoryRoot`.

## Symptom: stop failed, but some shutdown artifacts exist

**Discriminating evidence:** admission denial and effect failure have different consequences. Denial returns before executing a shutdown plan and writes control-denial evidence. An admitted plan can publish adapter, node shutdown, control and exact run-completion evidence before removing the lock. An I/O error can follow earlier completed writes. A later denied repeat stop does not invalidate successful completion: status/restart resolve the immutable control receipt named by that completion, not the mutable latest stop-control file.

**Safe next action:** inspect the decision and referenced results in `stop-control-receipt.preserves`; inventory individual adapter and node shutdown artifacts. The [shutdown regression cases](../../../src/node/daemon/tests/shutdown/halts.rs) distinguish preservation on denial from effect errors and reverse adapter shutdown order.

**Stop condition:** do not interpret an unsuccessful command as proof that nothing happened. Do not retry uncertain effects unconditionally or delete partial evidence to make the directory look consistent.

## Worked case: old shutdown success while the current lock remains

Shutdown request R completes in run A, then the node restarts as run B. Exact R remains a duplicate with the original result; it does not execute again or stop B's loop. A consistent B remains active even if A and B have identical startup content. Stopping B requires a distinct request and fresh admission, not an unconditional retry of R.

Preserve both run contexts and their original receipts. If an old completion is placed beside B's active lock, current observation rejects the conflicting evidence without new shutdown effects or lock mutation. Conversely, a service can correctly report current completion while denying because other queued work exceeded its bound. Inspect its decision and stopped observation separately. None of these labels establishes process liveness, durable completion of every external effect, or safe replay; runbook backup, retention, source-candidate and recovery authority remain separate.

## Sources

- [Handbook](../README.md)
- [Production operator runbooks](../../production-operator-runbooks.md)
- [Lifecycle companion](../../technical/operations/node-lifecycle-and-recovery.md)
- [Restart and classification](../../../src/node/daemon/records/inspection.rs)
- [Lock validation](../../../src/node/daemon/state/leases.rs)
- [Status and shutdown ordering](../../../src/node/daemon/lifecycle/running.rs)
- [Shutdown regression cases](../../../src/node/daemon/tests/shutdown/halts.rs)
- [Current-run observations](../../../src/node/daemon/state/tracking.rs)
- [Run-bound regression cases](../../../src/node/daemon/tests/shutdown/succession.rs)
- [Power-cut and torn restart record regressions](../../../src/node/daemon/tests/lifecycle/powercuts.rs)
