# Live Raft production admission across an upgrade

This is the operator procedure for keeping production admission of the live Raft coordination service (`raft` / `live-raft-static-v1`) bound to the runtime it was evidenced on. The mechanism is described in [distributed-system fabric: live Raft production admission](distributed-system-fabric.md#live-raft-production-admission). The NixOS options are in [NixOS service module](nixos-service-module.md).

## What binds what

- **Startup source binding.** A node admits one signed runtime binding at start (`molten-nix-source-binding-v2`). Its ref is the `blake3:` of that binding's `binding.json`. The node's health receipt and readiness report carry it as `source_binding_ref`.
- **Evidence.** A live cohort campaign records the binding it ran on in its summary (`source_binding_ref`) and its retained selection, and each workload run's members sign it into their readiness proofs. An evidence bundle names one binding as `binding_ref`. `molten reliability evidence-bundle` refuses a campaign summary that ran on any other binding (`bundle-denied:summary-binding`), a run selected for another (`bundle-denied:run-binding`), and a workload run whose members' signed readiness names another (`bundle-denied:run-binding`). A bundle is evidence only of what its runs' retained content re-judges to (see [What a bundle must contain](#what-a-bundle-must-contain)).
- **Keys.** The environment declaration, whose ref the policy binds as `failure_model_ref`, names each member's readiness probe public key (`hosts[].probe_public_key`) and the campaign controller's client public key (`topology.controller_client_public_key`), from the deployed cohort's public vars. Bundles are authenticated against these keys only: a readiness proof must verify under its member's declared key (`bundle-denied:run-readiness`), and a replay's signed requests under the declared client key (`bundle-denied:run-request-signature`). A declaration without these keys no longer loads, on a node or in the bundle tools.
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
4. **Bundle.** Export the declaration, `nickel export --format json config/consensus-production-admission/environments/$ENV.ncl > environment.json`. For each of the fifteen evidence classes (`single-member-disk-loss` included), write a `molten.production-evidence-bundle-input.v1` with `binding_ref = $BINDING` that lists each run's judged files (below), and run `molten reliability evidence-bundle --input … --environment-declaration environment.json --root <evidence root> --out …`. Each run prints `evidence.<class> = blake3:…`. A summary from another binding, a run that does not re-judge as bounded-valid, content that does not verify under the declared keys, and a run of a kind the class does not admit are refused. `molten reliability verify-evidence-bundle --bundle … --environment-declaration environment.json --root …` re-verifies one bundle.
5. **Author the policy.** In `config/consensus-production-admission/registration.ncl`, set the environment's policy: `schema = "molten.consensus.engine-production-policy.v2"`, `failure_model_ref` (the declaration's ref, which `checks.consensus-production-admission-policy` recomputes), `source_binding_ref = $BINDING`, the fifteen `evidence` refs and the rollback posture. Commit only that file. Rebuild the binding at that commit and confirm `binding.json` still hashes to `$BINDING`; any other change in the commit makes a new binding the policy does not admit.
6. **Export and check.**
   - `nickel export --format json config/consensus-production-admission/registration.ncl > registration.json`
   - `molten reliability production-policy-export --registration registration.json --environment $ENV --out policy.preserves` prints `policy_ref`, `descriptor_ref` and `source_binding_ref`; the last must be `$BINDING`.
   - `molten reliability verify-policy-evidence --policy policy.preserves --environment-declaration environment.json --root <evidence root> --bundle <bundle> …` (one `--bundle` per class) re-verifies every bundle against the declaration's keys and requires the declaration's ref to be the policy's `failure_model_ref` and the bundles to be exactly the evidence the policy binds, each assembled for `$ENV` and `$BINDING`. Any diagnostic is an error.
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

Bundle assembly, `verify-evidence-bundle` and `verify-policy-evidence` re-judge every run from its retained artifacts, against the environment declaration's keys; a summary alone is metadata and is refused. Each file is listed at path `<run_id>/<file>` beneath the evidence root (role: the file's path with `/` as `.`); any file outside `<run_id>/` is refused (`run-path`). Every listed file is digested first; then each run is judged on its own, re-reading only its judged files (each must still match its digest), at most 128 MiB of them per run (`run-judged-bytes`).

- **Mandatory, judged:** every file in the table below for the run's scenario. A missing one is `run-content-missing`, an unparsable one `run-content-malformed`, and a changed one `digest`. A compressed copy does not count, so list `soak.json` uncompressed.
- **Optional, never judged:** `effects.jsonl`, `check-work/`, `import-work/`, `ledger/`, and a workload's `expected.json`, `observed.json` and `receipt.preserves`. List them or leave them out; a listed file is still digested and bound into the evidence ref, and must fit the 64 MiB artifact bound like any other, so leave out any optional file larger than that. Do not list another scenario's files: a run that lists files only another scenario retains (`live-reliability/`, `import-inputs/fault.json`, `expected.json`, `observed.json`, `receipt.preserves`, `import-work/` or `ledger/` in a non-workload run, or another scenario's transcript or `soak.json`) is refused (`run-scenario-conflict`).

| scenario (from `selection.json`) | the run must contain | re-judged by |
| --- | --- | --- |
| every run | `summary.json`: live, denied, `bounded-live-valid`, this rev, environment, binding and run, stating the selection's scenario; `selection.json`: the admitted selection whose digest the summary names as `selection_ref`, of this run, rev, `$ENV` and `$BINDING`, serving exactly the declared members at their declared endpoints | the bundle header (`run-summary-missing`, `summary-*`), the selection (`run-selection`, `run-identity`, `run-environment`, `run-binding`, `run-cohort`) |
| `workload` | `live-reliability/` (`profile`, `targets`, `product-profile`, `operation-plan`, `source-artifact`, `history`, `live-receipt`, `teardown`, `report-<checker>`, `effects/<fault>`, `readiness/<node>`) and `import-inputs/{fault,checker,identities}.json` | `intake` and `import`, which must yield `bounded-valid` (`run-intake`, `run-import`, `run-not-bounded-valid`) under the selected fault (`run-selection`); the rail must name this run and `$ENV` (`run-identity`, `run-environment`); every declared member's readiness proof must name `$BINDING` (`run-binding`) and verify under its declared probe key for its declared node id and endpoint (`run-readiness`). The checker's retained report is re-bound to the history, not executed again |
| `stale-epoch-replay` | `replay-transcript.json` | the replay validator over the declared endpoints, the selected member, final reads on exactly the endpoints its steps addressed, responses that answer their requests (`run-transcript`), and every request signed by the declared client key for the selected cohort run (`run-request-signature`) |
| `membership-probes` | `membership-transcript.json` | exactly the selected probes, each denied, the cohort serving after (`run-transcript`) |
| `operator-recovery` | `runbook-transcript.json` | exactly the selected steps, each having run its actions on every host they name, all succeeding, the cohort serving after each (`run-transcript`) |
| `resource-soak` | `soak.json` | its report declares exactly the selected bounds, and its samples re-evaluated against them must equal its report (`run-soak`) |

Every run must then be of a kind its class admits (`run-kind-inadmissible`):

| class | run kinds |
| --- | --- |
| `separate-process-identity` | no fault |
| `separate-durable-namespaces` | VM power loss |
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

**Non-claims.** A replay, membership-probe, runbook or soak run retains no member's signed statement of its environment or binding, so for those runs both rest on the summary and the selection it binds: the bundle admits them on their re-judged content and does not prove the binding they ran on. The gap closes only when these scenarios retain each member's signed readiness proof, as workload runs do. Bundle them only from runs whose summary you can trace to `$BINDING` (the deployment record of step 2). A replay's requests are authenticated, but its responses are unsigned: each `ok` or fenced denial is the controller's record of a member's answer. A signed request's `client_scope_ref` is covered by the signature but never checked against a grant, which a run does not retain. A replay attempt the controller never sent (no fence term, or signing refused) carries no request and is admitted as its own pre-effect failure; it evidences nothing. A readiness proof's nonce is drawn by the member's own verifier, so a bundle proves which declared member signed readiness on `$BINDING`, not when. Campaign runs from before the retained selection (R6 and earlier) cannot be bundled.
