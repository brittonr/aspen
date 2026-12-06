# Aspen agent-context ablation

| Condition | Root bytes | Successful replicates | Scores /10 | Median |
| --- | ---: | ---: | --- | ---: |
| A — full root, skills and reference docs on demand | 23,136 | 3/3 | 10, 10, 10 | 10 |
| B — domain-only root and testing guide on demand | 3,246 | 3/3 | 10, 10, 10 | 10 |
| C — minimal root, no other guidance | 66 | 3/3 | 10, 10, 10 | 10 |

C wins under the preregistered +2 median rule. For this CI task, the extra root text made no observed difference to quality, and A injected 23,070 more root bytes per call than C. All nine scored patches compiled, passed the repository script suite and eight behavioral probes, and received 2/2 from the separate slow judge. This is a ceiling result, not evidence that context never helps. No second task or agent-model generalization was tested.

No optional text was opened in any scored replica. The root was injected and was not counted as a file open. Only `scripts/ci-coverage.py` and `scripts/test_ci_coverage.py` were requested and opened. The four repo-local OpenSpec skills and 3,272 tracked text files other than the root were never opened; the actual paths and every requested/opened record are in `scorecard.json`. This does not warrant deleting human reference manuals, accepted requirements, local ignored files, or historical receipts. No tracked Cursor rule or skill was present at the pinned revision. The broker deliberately does not model instructions inherited from external harness or parent directories.

The first transport yielded nine invalid raw diffs and no decision. The separately preregistered structured rerun used fresh replicas. Two scoring-environment defects (absent fixture `/bin/sh`, stray `PY` at end of the wrapper) were corrected uniformly and the same submitted patches were rebuilt; probe assertions did not change. Expired judge handles were replaced by the same blind requests, without re-running workers or changing their diffs. The separate judge saw only sanitized diffs and built-artifact probe results.

Portable artifacts: `preregistration.md`, `transport-rerun.md`, `inventory.tsv`, `claims.md`, `requirements.tsv`, `broker.py`, `probes.py`, `scorecard.json`. The requirement index identifies 3,221 accepted claim occurrences: 833 have source and test trace markers, and 2,388 require review. A marker is an owner lead, not proof the prose is redundant. Raw transcripts are local-only; the scorecard contains patch, exposure, and grade evidence, plus the post-judgment condition map.

Verification on the pruned candidate: 44 coverage-script tests, `release-overflow`, `ignored-tests`, `hegel-coverage`, `nextest-scope`, Nix syntax parse, and strict Cairn validation (zero findings). Full Nix realization was not run.

## Authority-boundary replication

The original membership shell compiled and passed six of eight fixture probes; the local-only commit and malformed-evidence probes both failed as expected. All nine isolated worker patches compiled, passed all eight probes, and earned 2/2 from the separate blinded judge. A, B, and C each scored `[10, 10, 10]`. The registered +2 median rule again selected C; the 66-byte guide remains unchanged.

One B replica opened `docs/fabric-port-ownership.md`; no A or C replica opened optional text. The four repo-local skills were not opened. The result is another task-level ceiling, not proof that reference guidance has no value. `authority-scorecard.json` records patch, built-artifact outcome and file-access evidence. `authority-claims.md` classifies the exercised authority slice. The Rust fixture compiles the real shell with controlled ports; no production persistence, network or deployment behavior was tested.

The new suppression ratchet checks literal `allow` and `expect` attributes (including nested `cfg_attr` and protected broad lint groups), tracks allowances by file and lint, and rejects increased or stale allowances. Nine fixture tests passed. The source-snapshot scan passed across 4,769 owned Rust files with 20 existing occurrences. It does not inspect Rust macro expansion or command-line lint flags.

Focused Nix gate `.#checks.x86_64-linux.ci-coverage-audit` realized on staged candidate `6aac4d117a`: 44 coverage tests, nine suppression fixtures and the full owned-source inventory passed. No trunk integration was performed: the R7 protected soak stopped before sampling with `preflight-residual-fault-table`, and the cohort policy is still unregistered.
