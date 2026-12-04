## Context

A production evidence bundle (`molten.production-evidence-bundle.v1`) lists, per campaign run, retained artifacts by role, path and BLAKE3 digest, and its canonical ref is what a production policy binds for one class. Before this change, `bundle::assemble` validated the header, names, paths and byte bounds, digested every artifact, and checked any artifact that parsed as a campaign summary (`mode = live`, denied admission, the bundle's rev, environment, run and binding). `bundle::verify` re-assembled and compared. `verify-policy-evidence` re-verified each bundle, then compared refs, environment and binding (`coverage::diagnostics`). A one-file bundle holding a metadata-only summary therefore assembled for any class, and so did a bundle of files with no summary at all.

An independent review of the first content checks (`b2c6a41e9`) found that they still trusted the run for what they authenticated against: readiness proofs were verified under the probe key and challenge of the same retained observation, replay request signatures were never checked (the fixture's were `vec![nonce; 64]`), the scenario came from the editable `summary.scenario` while other families' artifacts were ignored, a replay's final reads were not tied to its steps, runbook actions were not matched to a plan, a no-fault run evidenced durable namespaces, and verification held every run's bytes at once. The operator decided (2026-12-02) that the environment declaration, whose ref a policy binds as its failure model, becomes the independent key source.

What each scenario retains (`molten reliability campaign`):

| scenario | retained content | existing judge |
| --- | --- | --- |
| `workload` | `live-reliability/{profile,targets,product-profile,operation-plan,source-artifact,history,live-receipt,teardown}.json`, `report-<checker>.json`, `effects/<fault>.json`, `readiness/<node>.json`; `import-inputs/{fault,checker,identities}.json`; `expected.json`, `observed.json`, `receipt.preserves`, `check-work/`, `import-work/`, `ledger/` | `intake::convert`, then `evidence::import` with the checker's report |
| `stale-epoch-replay` | `replay-transcript.json` | `replay::validate` |
| `membership-probes` | `membership-transcript.json` | `membership::validate` |
| `operator-recovery` | `runbook-transcript.json` | `runbook::validate` |
| `resource-soak` | `soak.json` (samples, failures, report, issue) | `soak::evaluate` |

Every scenario also retains `summary.json`, `effects.jsonl`, `import-inputs/{checker,identities}.json` and, from this change, `selection.json`.

## Goals

- A bundle proves, from its own artifacts, that each run is a bounded-valid campaign of a kind its class admits, selected for the bundle's run, environment, binding and declared cohort.
- Every signed statement a run retains (each member's readiness proof, each controller request) is authenticated against the environment declaration's keys, never against a key the bundle carries.
- One table of class → admissible run kinds; the same checks in assembly, verification and `verify-policy-evidence`; at most one run's judged files in memory at once.

## Non-goals

- Re-executing the history checker.
- Changing what a policy binds, the decision kernel, or approval semantics.

## Decisions

### Decision: One class table in the campaign module

**Choice:** `campaign::classes::CLASS_RUN_KINDS`, in `PRODUCTION_EVIDENCE_CLASSES` order. `RunKind` is a workload run's mechanism (`RunKind::of_mechanism`, with `snapshot_catch_up` its own kind) or a non-workload scenario.

| class | admissible kinds |
| --- | --- |
| `separate-process-identity` | no-fault |
| `separate-durable-namespaces` | vm-power-loss |
| `admitted-live-transport` | no-fault, temporary-partition |
| `quorum-formation-and-loss` | majority-stop |
| `elections` | majority-stop, process-restart, vm-reboot |
| `commit` | no-fault, temporary-partition |
| `read-currentness` | no-fault, temporary-partition |
| `crash-and-restart` | process-restart, vm-reboot |
| `durable-recovery` | vm-power-loss |
| `single-member-disk-loss` | disk-loss |
| `snapshot-catch-up` | snapshot-catch-up-restart |
| `stale-epoch-fencing` | stale-epoch-replay |
| `placement-and-membership` | membership-probes |
| `bounded-resources` | resource-soak |
| `operator-recovery` | operator-recovery |

**Rationale:** the table is the operator's R6 mapping (`make-inputs.py`) plus the disk-loss class, less no-fault for `separate-durable-namespaces`: a no-fault run exercises no persistence, and nothing checks a per-member namespace, so only a power cut evidences it. Every run of a bundle must be admissible; a class lists alternatives, not a required set. A test pins the class list to `PRODUCTION_EVIDENCE_CLASSES`.

### Decision: The environment declaration is the key source

**Choice:** the declaration contract (`declaration.ncl`) gains `hosts[].probe_public_key` and `topology.controller_client_public_key`, each 64 lowercase hex digits (an iroh Ed25519 public key); the probe keys are distinct and none is the client key. `onix-home-lan-3vm-v1` records the deployed cohort's public vars (onix-core `vars/per-machine/<guest>/molten-cohort-node/probe.entry.json`, `vars/per-machine/britton-desktop/molten-cohort-client/client.entry.json`). `source::parse_declaration` enforces the same, so a declaration without keys no longer loads anywhere. `evidence-bundle`, `verify-evidence-bundle` and `verify-policy-evidence` take `--environment-declaration`; the bundle's environment must be the declaration's (`declaration`), and `verify-policy-evidence` requires the declaration's ref to be the policy's `failure_model_ref` (a diagnostic otherwise).

**Rationale:** the policy already binds the declaration by ref, so keys inside it are bound by the same commit that admits production; nothing a bundle carries can substitute them.

### Decision: A run's scenario comes from its retained, digest-bound selection

**Choice:** `molten reliability campaign` writes the admitted selection to `selection.json` and its digest into the summary as `selection_ref`. Content verification requires the file (`run-content-missing`), its digest to be `selection_ref` and the selection to admit (`run-selection`), its run to be the entry's (`run-identity`), its environment, binding and rev the bundle's (`run-environment`, `run-binding`, `run-selection`), and its hosts to be exactly the declared members at their declared endpoints (`run-cohort`). The scenario family is the selection's; `summary.scenario` must agree (`summary-scenario`), and the run may list no file only another family retains (`run-scenario-conflict`): a workload's `live-reliability/`, `import-inputs/fault.json`, `expected.json`, `observed.json`, `receipt.preserves`, `import-work/`, `ledger/`, or another family's transcript or `soak.json`. The selection then supplies each judge's expectations: a workload's fault (equal to `import-inputs/fault.json`), a replay's member, the membership probes, the runbook plan and the soak bounds.

**Rationale:** the summary alone is an editable label. The selection is the record that chose the scenario, and binding it by digest and to the declaration leaves one family per run.

### Decision: Digest first, then judge one run at a time

**Choice:** `bundle::digested` validates and digests every artifact and keeps no bytes. `bundle::judged` then judges each run in bundle order through `content::Artifacts`, which re-reads only the files that run's judge needs (summary, selection, then the family's judged files), requires each to match its bundled digest (`digest`), and refuses a run whose re-read bytes exceed `MAX_JUDGED_BYTES` = 128 MiB (`run-judged-bytes`). `verify` compares the re-digested bundle first, then judges.

**Rationale:** memory is bounded by one artifact while digesting and by one run's judged files while judging, instead of every entry's every artifact (up to 64 × 64 × 64 MiB). Unjudged files are digested and never held.

### Decision: A workload run re-runs intake and import with authenticated readiness

**Choice:** `contentworkload::check` rebuilds `intake::Campaign` from `live-reliability/` and `intake::Operator` from `import-inputs/`, requires the rail's `run_scope_id` and `environment` to be the entry's and the bundle's, and runs `intake::convert`. Readiness must cover exactly the declared endpoints; for each declared member it builds the expected challenge (the declared node id and endpoint, the bundle's binding, and the nonce, startup and health refs of the proof), verifies the signed probe under the declared probe key (`run-readiness`), and substitutes that key and challenge into the import's expectation. `evidence::import` must return `bounded-valid`. The kind is the imported fault's mechanism.

**Rationale:** intake builds the expected key and challenge from the same `readiness/<node>.json` it verifies; replacing both with an attacker's key passed. Now only the declared member's key verifies.

### Decision: The checker's retained report stands in for executing it

**Choice:** the import's `CheckedReport` is built from the retained `report-<checker>.json`: its history and report refs are recomputed, its checker ref and image digest are the imported checker pin. Import requires the report's `history_id` to be the semantic history id of the retained history and its verdict `valid`.

**Rationale:** the checker image is a Nix store path on the controller; re-executing it is a soundness claim the campaign already disclaims (`no-checker-soundness-proof`).

### Decision: A replay is authenticated as far as its exchange allows

**Choice:** `contentreplay::check` requires the transcript's member to be the selection's, its final reads to name exactly the distinct endpoints its steps addressed, and `replay::validate` over the declared endpoints. Every exchange step's request must carry a signature that verifies under the declared client key over exactly that request, nonce and fence term (`authority::verify_invocation`), and name the selection's cohort run and a declared endpoint (`run-request-signature`); every response must pass `protocol::validate_response` against its request (identity, operation, and fail ⇔ pre-effect denial).

### Decision: Membership, runbook and soak runs are judged against their selection

**Choice:** a membership transcript's probes must be exactly the selected probes, and a foreign teardown's response must answer its host's endpoint in the selected cohort run. A runbook's steps must be the selected plan, in order, and each step's executed `(host, command)` list must be its actions expanded per host (`all`: every member, in selection order). A soak's report must declare exactly the selected bounds, and `soak::evaluate` over its samples must reproduce the report. Each validator runs over the declared endpoints.

## What cannot be re-judged

- **The checker's verdict** is not recomputed (see above); a report that its history does not bind is refused.
- **Readiness freshness.** The nonce is drawn by the member's own verifier, and the startup and health refs and probe state are the member's; the bundle verifies them under the declared key but did not choose them, so it proves the declared member signed readiness for its declared identity and endpoint on the bundle's binding, not when it signed relative to the run.
- **Replay outcomes.** Responses are unsigned: an `ok` or a fenced pre-effect denial is the controller's record of what a member answered, bound to its signed request's identity, not the member's signed statement. The request's `client_scope_ref` is covered by the signature but not checked against a grant, which the run does not retain.
- **A non-workload run's environment and binding (explicit non-claim, operator decision 2026-12-03).** No member signs either in a replay, membership-probe, runbook or soak run; both rest on the summary and the selection it binds. Such runs are admitted, not refused. The gap closes only when these scenarios retain each member's signed readiness proof, as a workload run does.
- **The selection** is the controller's unsigned record. The bundle binds it by digest to the summary, requires it to admit and to select the declared cohort, and requires the content to match it; it does not prove that the campaign ran exactly it beyond that consistency. Membership-probe outputs, runbook command outputs and soak samples are likewise controller records.
- **Compressed artifacts.** Content checks read `soak.json` itself, so a soak bundle must list the uncompressed file (51 MiB in R6). Unjudged files may be left out.

## Risks / Trade-offs

- **Existing bundles and runs.** A bundle assembled before this change, or of a run without `selection.json` (every R6 run), is refused. No policy is committed yet; the evidence must come from R7 campaigns.
- **The declaration changed.** Its ref (the policy's `failure_model_ref`) and the startup source binding, which covers the declaration, both change. A node loading an older export without keys refuses it and keeps the bound denial, so members must receive the re-exported declaration with the policy.
- **Memory.** One run's judged files, at most 128 MiB, plus one artifact while digesting.
- **Fixtures.** `tests/fixtures/production-evidence/` (runs and `cli-harness-lan.environment.json`) is generated by `contentfixtures` and `contentselections` and checked byte for byte; regenerate with `MOLTEN_BLESS_PRODUCTION_EVIDENCE=1`.
