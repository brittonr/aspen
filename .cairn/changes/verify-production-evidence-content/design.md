## Context

A production evidence bundle (`molten.production-evidence-bundle.v1`) lists, per campaign run, retained artifacts by role, path and BLAKE3 digest, and its canonical ref is what a production policy binds for one class. Before this change, `bundle::assemble` validated the header, names, paths and byte bounds, digested every artifact, and checked any artifact that parsed as a campaign summary (`mode = live`, denied admission, the bundle's rev, environment, run and binding). `bundle::verify` re-assembled and compared. `verify-policy-evidence` re-verified each bundle, then compared refs, environment and binding (`coverage::diagnostics`). A one-file bundle holding a metadata-only summary therefore assembled for any class, and so did a bundle of files with no summary at all.

What each scenario retains (`molten reliability campaign`, R6 runs under `onix-core` `runs-r6/`):

| scenario | retained content | existing judge |
| --- | --- | --- |
| `workload` | `live-reliability/{profile,targets,product-profile,operation-plan,source-artifact,history,live-receipt,teardown}.json`, `report-<checker>.json`, `effects/<fault>.json`, `readiness/<node>.json`; `import-inputs/{fault,checker,identities}.json`; `expected.json`, `observed.json`, `receipt.preserves`, `check-work/`, `import-work/`, `ledger/` | `intake::convert`, then `evidence::import` with the checker's report |
| `stale-epoch-replay` | `replay-transcript.json` | `replay::validate` |
| `membership-probes` | `membership-transcript.json` | `membership::validate` |
| `operator-recovery` | `runbook-transcript.json` | `runbook::validate` |
| `resource-soak` | `soak.json` (samples, failures, report, issue) | `soak::evaluate` |

Every scenario also retains `summary.json`, `effects.jsonl` and `import-inputs/{checker,identities}.json`.

## Goals

- A bundle proves, from its own artifacts, that each run is a bounded-valid campaign of a kind its class admits, on the bundle's environment and binding wherever the content states them.
- One table of class → admissible run kinds.
- The same checks in assembly, verification and `verify-policy-evidence`.

## Non-goals

- Re-executing the history checker, or retaining what a scenario does not retain today.
- Changing what a policy binds, the decision kernel, or approval semantics.

## Decisions

### Decision: One class table in the campaign module

**Choice:** `campaign::classes::CLASS_RUN_KINDS`, in `PRODUCTION_EVIDENCE_CLASSES` order. `RunKind` is a workload run's mechanism (`RunKind::of_mechanism`, with `snapshot_catch_up` its own kind) or a non-workload scenario.

| class | admissible kinds |
| --- | --- |
| `separate-process-identity` | no-fault |
| `separate-durable-namespaces` | no-fault, vm-power-loss |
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

**Rationale:** the table is the operator's R6 mapping (`make-inputs.py`), which mapped each class to the runs that evidence it, plus the disk-loss class. Every run of a bundle must be admissible; a class lists alternatives, not a required set. The kinds are campaign concepts, so the table sits beside the bundle, not in the coordination kernel, and a test pins its class list to `PRODUCTION_EVIDENCE_CLASSES`.

### Decision: Re-judge content after every digest

**Choice:** `bundle::digested` validates and digests every entry and keeps each run's bytes keyed by their path inside `<run_id>/` (an artifact elsewhere is `run-path`). `bundle::judged` then runs `content::check` on each run. `assemble` is digested then judged; `verify` compares the re-digested bundle first (`digest`), then judges. `verify-policy-evidence` already re-verifies each bundle, so it inherits the checks unchanged.

**Rationale:** structure and tampering are reported before content, so a changed artifact is `digest`, not whatever its altered content fails. Content runs only on bytes whose digests the bundle binds.

### Decision: A workload run re-runs intake and import

**Choice:** `contentworkload::check` rebuilds `intake::Campaign` from `live-reliability/` and `intake::Operator` from `import-inputs/` (no reference checker; the campaign never runs one), requires the rail profile's `run_scope_id` to be the entry's run and its `environment` the bundle's, runs `intake::convert`, requires every member's signed readiness proof (`ReadinessEvidence.source_binding_ref`) to name the bundle's binding, and runs `evidence::import`, which must return `bounded-valid`. The kind is the imported fault policy's mechanism, which intake binds to the effect record and the history's fault stages.

**Rationale:** this is the live import, minus the effect of executing the checker (below). The readiness proof is the only content a member signs that names the binding it ran on, so the binding is checked there, not in the summary.

### Decision: The checker's retained report stands in for executing it

**Choice:** the import's `CheckedReport` is built from the retained `report-<checker>.json`: its history and report refs are recomputed (`evidence::document_ref`), its checker ref and image digest are the imported checker pin. Import then requires the report's `history_id` to be the semantic history id of the retained history, its profile, bounds and completeness to be the history's, its witness to be bounded and its verdict `valid`.

**Rationale:** the checker image is a Nix store path on the controller; bundle verification must run on any host. Re-executing it is a soundness claim the campaign already disclaims (`no-checker-soundness-proof`). The intake's own tests build the checked report the same way.

### Decision: A transcript is validated over the cohort it observed

**Choice:** a replay, membership-probe or runbook transcript re-runs its validator. Because no transcript retains the campaign selection, the endpoint set the validator requires every read on is the set the transcript's post-phase cohort reads name: every such observation (one per runbook step) must read the same set, of a static voter count (3 or 5, `config::VOTER_COUNTS`). The transcript's `run_id` must be the entry's.

### Decision: A soak is re-evaluated against its declared bounds

**Choice:** `soak.json` (now `Deserialize`) must be the soak run schema, name the entry's run, carry a report and no issue, declare a static voter count of hosts, and `soak::evaluate(report.declared, samples)` must equal its report exactly.

## What cannot be re-judged

- **The checker's verdict** is not recomputed (see above); a report that its history does not bind is refused.
- **A non-workload run's environment and binding (explicit non-claim, operator decision 2026-12-03).** No transcript or soak names either: requests carry the cohort's run id, soak samples and runbook outputs carry neither. For these runs both rest on the summary, which the bundle still binds to its header; the bundle does not prove them. Such runs are admitted, not refused. The gap closes only when these scenarios retain each member's signed readiness proof, as a workload run does; that is a campaign change, not this one.
- **A transcript's cohort.** The endpoint set comes from the transcript itself, bounded to one static voter set, because the selection is not retained.
- **A soak's declared bounds** come from its own report; the bundle checks the samples against them and that the whole cohort was sampled, not that the bounds were the selection's.
- **Compressed artifacts.** The R6 record stores large `soak.json` and `effects.jsonl` zstd-compressed. Content checks read `soak.json` itself, so a soak bundle must list the uncompressed file (51 MiB in R6, under the 64 MiB bound). `effects.jsonl` is not judged and may be left out.

## Risks / Trade-offs

- **Existing bundles stop verifying.** Any bundle assembled from summaries alone, or from runs whose artifacts sit outside `<run_id>/`, is refused. No policy is committed yet, so nothing admitted changes; the R6 bundles must be re-assembled from full runs (R7 runs, since the runtime changed).
- **Memory.** Assembly now holds every run's bytes until its content is judged, at most the existing entry and artifact bounds; a real soak bundle holds about 51 MiB.
- **Fixtures.** `tests/fixtures/production-evidence/` is generated by `contentfixtures` and checked byte for byte; regenerate with `MOLTEN_BLESS_PRODUCTION_EVIDENCE=1` when the intake fixture or a transcript schema changes.
