## Why

Production admission of the live Raft cohort (`raft` / `live-raft-static-v1`) on `onix-home-lan-3vm-v1` now rests on the committed environment policy alone: the signed operator approval is gone, and the policy binds fifteen evidence classes by the refs of their bundles. An independent review found that nothing checks what those bundles contain:

- `bundle::assemble` and `bundle::verify` validate the header, the paths, the digests and any retained campaign summary, and nothing else;
- `molten reliability verify-policy-evidence` re-verifies each bundle that way, then compares only refs, environment and binding;
- so a bundle whose run is a metadata-only "live" summary, or holds no summary at all, is a valid bundle for **every** class. The CLI harness fixture `admission_bundle` relies on exactly that.

The policy therefore admits production on evidence nobody re-judged.

## What Changes

- **One class table** (`campaign::classes::CLASS_RUN_KINDS`): each of the fifteen production evidence classes names the campaign run kinds that evidence it (a workload run's fault mechanism, a snapshot catch-up restart, or a stale-epoch replay, membership-probe, soak or runbook scenario). Every class admits a kind a live campaign produces. The table follows the operator's R6 class mapping (`make-inputs.py`) and adds `single-member-disk-loss` → `disk-loss`.
- **Content verification** (`campaign::content`), run by bundle assembly and by bundle verification after every digest matches:
  - every artifact must lie inside its run directory `<run_id>/`;
  - every run must hold its campaign summary `summary.json`, classified `bounded-live-valid`;
  - a **workload** run's retained `live-reliability/` tree and `import-inputs/{fault,checker,identities}.json` re-run `intake::convert` and `evidence::import`, which must yield `bounded-valid`. Its rail profile must name the entry's run and the bundle's environment, and every member's signed readiness proof must name the bundle's startup source binding;
  - a **stale-epoch replay**, **membership-probe** or **operator-recovery** transcript re-runs its own validator (`replay::validate`, `membership::validate`, `runbook::validate`) over the cohort its post-phase reads observed;
  - a **resource soak**'s retained samples are re-evaluated against its declared bounds, and the result must equal its retained report;
  - the run's kind must be one its class admits.
- **Refusals** with stable diagnostics: `run-path`, `run-summary-missing`, `summary-classification`, `summary-scenario`, `run-content-missing`, `run-content-malformed`, `run-identity`, `run-environment`, `run-binding`, `run-intake`, `run-import`, `run-not-bounded-valid`, `run-transcript`, `run-soak`, `run-kind-inadmissible`; a tampered artifact stays `digest`.
- **`verify-policy-evidence`** re-verifies every bundle through the same path, so it applies the same content checks to every bundle a policy binds.
- **Fixtures**: small retained runs generated from the intake's synthetic campaign and the scenario transcripts, committed under `tests/fixtures/production-evidence/` and checked byte for byte against their generator. The CLI harness bundles them instead of metadata-only summaries.

## Impact

- **Files:** `src/reliability/campaign/{mod.rs,evidence/{bundle,bundledigest,classes}.rs,content/{content,contentworkload,contenttranscripts}.rs}`, tests `evidence/{bundletests,bundlelimittests,coveragetests}.rs` and `content/{contenttests,contentfixtures}.rs`; `src/reliability/campaign/{admission/config.rs,soaking/{soak,sampler}.rs}` (shared voter counts, soak report deserialization); test fixtures `src/reliability/import/{evidenceprooftests.rs,intake.rs,intake/fixture.rs,intake/faults/fixturefaults.rs}`; `tests/parts/cliharness/{p031,p033}`, `tests/cliharness.rs`, `tests/fixtures/production-evidence/**`; docs.
- **Behaviour:** a bundle of metadata, of a run that does not re-import or re-validate, of a run of another kind, or of a workload run on another binding or environment no longer assembles or verifies. Bundles assembled before this change must be assembled again from their full retained runs.
- **Operator procedure:** a bundle input lists every retained file of each run under `<run_id>/`, uncompressed; a soak's `soak.json` must be listed (a workload's `effects.jsonl` may be left out when it exceeds the 64 MiB artifact bound).
- **Non-claims:** the checker is not executed again (its retained report is re-bound to the history); a non-workload run's environment and binding rest on its summary, because no transcript or soak retains them; a bundle stays evidence, never admission.
