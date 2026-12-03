# Live Raft production admission across an upgrade

This is the operator procedure for keeping production admission of the live Raft coordination service (`raft` / `live-raft-static-v1`) bound to the runtime it was evidenced on. The mechanism is described in [distributed-system fabric: live Raft production admission](distributed-system-fabric.md#live-raft-production-admission). The NixOS options are in [NixOS service module](nixos-service-module.md).

## What binds what

- **Startup source binding.** A node admits one signed runtime binding at start (`molten-nix-source-binding-v2`). Its ref is the `blake3:` of that binding's `binding.json`. The node's health receipt and readiness report carry it as `source_binding_ref`.
- **Evidence.** A live cohort campaign records the binding it ran on in its summary (`source_binding_ref`), and each workload run's members sign it into their readiness proofs. An evidence bundle names one binding as `binding_ref`. `molten reliability evidence-bundle` refuses a campaign summary that ran on any other binding (`bundle-denied:summary-binding`) and a workload run whose members' signed readiness names another (`bundle-denied:run-binding`). A bundle is evidence only of what its runs' retained content re-judges to (see [What a bundle must contain](#what-a-bundle-must-contain)).
- **Policy.** A committed environment policy names one binding as `source_binding_ref`, and the evidence refs of its bundles. It admits production on a node only when that node's own startup source binding is that one. No operator approval, signature or expiry exists; the committed policy alone admits.
- **Cycle.** The binding covers the whole source tree except `config/consensus-production-admission/registration.ncl`, the file that holds policies. A commit that only authors a policy therefore builds the byte-identical binding it names.

An upgraded node runs another binding, so the old policy does not admit it. That node keeps serving in the bound production denial, the same mode a node without a selection runs in. It does not stop. Its state root records why in `production-admission-decision.json`:

```json
{"schema":"molten.production-admission-pin.v2","environment":"onix-home-lan-3vm-v1",
 "source_binding_ref":"blake3:<new>","decision":"deny","receipt_ref":"blake3:…",
 "diagnostics":["production policy <id> admits startup source binding blake3:<old>, not this node's blake3:<new>"]}
```

## Accepted risk

Operator decision (2026-12-02): anyone who can push to `molten` and deploy (or write a node's state root) can admit production.

## Procedure

Run every step for the whole cohort. `$ENV` is the declared environment (`onix-home-lan-3vm-v1`).

1. **De-admit.** Remove `services.molten-coordination.productionAdmission` (all of `environment`, `policyFile` and `environmentFile`) from every member's configuration and deploy it. The authority unit deletes `production-admission.json` and `production-admission/`, and the restarted coordination service decides nothing and keeps the bound denial. Confirm that `molten reliability verify-readiness` reports `"production_admitted": false` on every member.
2. **Upgrade.** Build the new runtime binding at the new revision, `nix build .#molten-startup-source-binding`, sign it as in [NixOS service module](nixos-service-module.md), and deploy it. Its ref is `blake3:$(b3sum --no-names result/binding.json)`; call it `$BINDING`. Confirm that each member's readiness report names `$BINDING` as `source_binding_ref`.
3. **Run the campaigns in denial mode.** Set the cohort campaign's `source_binding_ref` to `$BINDING` and run every campaign the evidence classes need with `molten reliability campaign --config … --out …`. Campaigns always run in the bound denial (`production_admission = "denied"`).
4. **Bundle.** For each of the fifteen evidence classes (`single-member-disk-loss` included), write a `molten.production-evidence-bundle-input.v1` with `binding_ref = $BINDING` that lists every retained file of each run (below), and run `molten reliability evidence-bundle --input … --root <evidence root> --out …`. Each run prints `evidence.<class> = blake3:…`. A summary from another binding, a run that does not re-judge as bounded-valid, and a run of a kind the class does not admit are refused.
5. **Author the policy.** In `config/consensus-production-admission/registration.ncl`, set the environment's policy: `schema = "molten.consensus.engine-production-policy.v2"`, `failure_model_ref` (the declaration's ref, which `checks.consensus-production-admission-policy` recomputes), `source_binding_ref = $BINDING`, the fifteen `evidence` refs and the rollback posture. Commit only that file. Rebuild the binding at that commit and confirm `binding.json` still hashes to `$BINDING`; any other change in the commit makes a new binding the policy does not admit.
6. **Export and check.**
   - `nickel export --format json config/consensus-production-admission/registration.ncl > registration.json`
   - `molten reliability production-policy-export --registration registration.json --environment $ENV --out policy.preserves` prints `policy_ref`, `descriptor_ref` and `source_binding_ref`; the last must be `$BINDING`.
   - `molten reliability verify-policy-evidence --policy policy.preserves --root <evidence root> --bundle <bundle> …` (one `--bundle` per class) re-verifies every bundle and requires them to be exactly the evidence the policy binds, each assembled for `$ENV` and `$BINDING`. Any diagnostic is an error.
   - `molten reliability verify-production-policy --environment $ENV --policy policy.preserves --environment-declaration environment.json --source-binding-ref $BINDING` must print `"decision": "pass"`.
7. **Review in place of an approval.** No approval is signed. The commit of step 5 is the reviewed artifact: review its diff (one policy, one binding, fifteen refs) before it is pushed.
8. **Re-admit.** Place the exported `policy.preserves` and the declaration's `nickel export --format json` output on every member (here under `/etc/molten/production-admission/`; any absolute path the node can read works), then set the selection and deploy it:

   ```nix
   services.molten-coordination.productionAdmission = {
     environment = "onix-home-lan-3vm-v1";
     policyFile = "/etc/molten/production-admission/policy.preserves";
     environmentFile = "/etc/molten/production-admission/onix-home-lan-3vm-v1.json";
   };
   ```

   The three options are all or none. The authority unit installs the source into the state root, and the coordination service decides once at start on its own binding. Confirm that each member's `production-admission-decision.json` says `"decision": "pass"` and that `verify-readiness` reports `"production_admitted": true`.

A member that still runs another binding after step 8 is not admitted: its record names both bindings, and it serves in the bound denial until it runs `$BINDING`.

## What a bundle must contain

Bundle assembly, `verify-evidence-bundle` and `verify-policy-evidence` re-judge every run from its retained artifacts; a summary alone is metadata and is refused. For each run, the input lists every file `molten reliability campaign --out <run_id>` retained, at path `<run_id>/<file>` beneath the evidence root (role: the file's path with `/` as `.`). Any file outside `<run_id>/` is refused (`run-path`). Files larger than the 64 MiB artifact bound may be left out only if they are not judged (`effects.jsonl`, `check-work/`, `import-work/`, `ledger/`); a compressed copy does not count, so list `soak.json` uncompressed.

| scenario (`summary.scenario`) | the run must contain | re-judged by |
| --- | --- | --- |
| every run | `summary.json`: live, denied, `bounded-live-valid`, this rev, environment, binding and run | the bundle header (`run-summary-missing`, `summary-*`) |
| `workload` | `live-reliability/` (`profile`, `targets`, `product-profile`, `operation-plan`, `source-artifact`, `history`, `live-receipt`, `teardown`, `report-<checker>`, `effects/<fault>`, `readiness/<node>`) and `import-inputs/{fault,checker,identities}.json` | `intake` and `import`, which must yield `bounded-valid` (`run-intake`, `run-import`, `run-not-bounded-valid`); the rail must name this run and `$ENV` (`run-identity`, `run-environment`), every member's signed readiness `$BINDING` (`run-binding`). The checker's retained report is re-bound to the history, not executed again |
| `stale-epoch-replay` | `replay-transcript.json` | the replay validator over the cohort its final reads observed (`run-transcript`) |
| `membership-probes` | `membership-transcript.json` | the membership-probe validator (`run-transcript`) |
| `operator-recovery` | `runbook-transcript.json` | the runbook validator, every step's cohort the same (`run-transcript`) |
| `resource-soak` | `soak.json` | its samples re-evaluated against its declared bounds must equal its report, over the whole cohort (`run-soak`) |

A missing judged file is `run-content-missing`, an unparsable one `run-content-malformed`, and a changed one `digest`. Every run must then be of a kind its class admits (`run-kind-inadmissible`):

| class | run kinds |
| --- | --- |
| `separate-process-identity` | no fault |
| `separate-durable-namespaces` | no fault, VM power loss |
| `admitted-live-transport`, `commit`, `read-currentness` | no fault, temporary partition |
| `quorum-formation-and-loss` | majority stop |
| `elections` | majority stop, process restart, VM reboot |
| `crash-and-restart` | process restart, VM reboot |
| `durable-recovery` | VM power loss |
| `single-member-disk-loss` | disk loss |
| `snapshot-catch-up` | snapshot catch-up restart |
| `stale-epoch-fencing` | stale-epoch replay |
| `placement-and-membership` | membership probes |
| `bounded-resources` | resource soak |
| `operator-recovery` | operator recovery |

**Non-claim.** A replay, membership-probe, runbook or soak run retains no signed statement of its environment or binding, so for those runs both rest on the summary: the bundle admits them on their re-judged content and does not prove the binding they ran on. The gap closes only when these scenarios retain each member's signed readiness proof, as workload runs do. Bundle them only from runs whose summary you can trace to `$BINDING` (the deployment record of step 2).
