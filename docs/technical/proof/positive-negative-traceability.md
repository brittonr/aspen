# Positive Negative Traceability

Traceability connects a requirement to evidence of permitted behavior and evidence that prohibited behavior is rejected. It is more precise than a list of passing test names: coverage purpose, subject identity, artifact references, and exemptions all matter. This article builds on the [proof workflow](../../proof-workflow.md), focusing on the coverage manifest rather than the mechanics of individual subprocesses. Related articles are collected in the [Technical companion](../README.md).

## Coverage is a relation, not a test count

`TraceabilityInput` carries requirement descriptions, coverage entries, and an explicit `require_receipt_backed` policy. A `CoverageInput` separates positive and negative vectors and can carry an exemption. The [entry builder](../../../crates/molten-evidence-proof-core/src/traceability/tracking/entries.rs) treats changed requirements and requirements whose kind is `evidence` as requiring coverage. This is narrower than saying every requirement always needs a new execution in every scan.

Requirements are indexed by identity; duplicate requirement definitions and duplicate unmerged coverage entries are errors. Coverage referring to a requirement absent from the supplied requirement set becomes a stale entry rather than being silently discarded. That behavior matters during requirement renames: a valid old receipt is not automatically evidence for the new identifier. The receipt binding supplies identity, not a semantic migration rule between requirements.

The two coverage directions are independent. A positive example demonstrates an admitted behavior under its stated conditions. A negative example demonstrates a rejected behavior under its stated conditions. Neither direction is an exhaustive proof over all inputs. The [distributed-testing contract](../../distributed-testing.md) uses the same split for simulation fixtures, CI profile evidence, and unavailable platform cases; a skipped VM environment is not positive platform evidence merely because simulation coverage exists.

## Admission and precedence

The [evidence validators](../../../crates/molten-evidence-proof-core/src/traceability/tracking/entries.rs) inspect target presence, command presence, artifact references, receipt references, source labels, and expected decisions. A non-compatibility item needs a receipt reference. Duplicate receipt references are detected within each validated evidence list. This is not a global uniqueness claim over every receipt used by the repository.

When `require_receipt_backed` is true, items labeled `compatibility` receive stale diagnostics. Under a permissive policy those items remain visibly labeled in the summary; the existence of a compatibility tuple is not retroactively upgraded into a canonical verification observation. `artifact_present` and `target_exists` are supplied or derived values at this layer, not proof that the pure manifest builder performed filesystem inspection.

Status selection is ordered. Stale diagnostics take precedence over an exemption; a recognized exemption takes precedence over missing coverage; missing positive precedes missing negative; otherwise a required or populated entry can be covered. Thus an entry missing both coverage directions initially appears as missing positive, not as two independent statuses. The negative gap becomes relevant after positive coverage is supplied. The summary retains separate missing-positive and missing-negative groups, and the overall traceability decision denies when either group or the stale-reference group is nonempty.

Exemption classes are explicit: `documentation-only`, `operator-guidance`, and `non-executable`. Their evidence text is validated, and an unsupported exemption class becomes stale evidence. An exemption explains why executable coverage is inapplicable; it is not a passing run and does not transform unrelated stale evidence into acceptable coverage.

## Worked migration scenario

Consider an illustrative requirement whose admission behavior changes. A developer supplies a passing receipt for the current target and two copies of an old negative receipt, believing the duplicate strengthens confidence. Receipt derivation groups both negative entries under the requirement. During evidence validation, the duplicate receipt reference produces a stale diagnostic. Adding a documentation-only exemption would not hide that stale state because stale status wins.

After removing the duplicate, suppose the target has moved and the shell reports `target_exists = false`. The entry remains stale. Updating only a rendered summary would change no canonical evidence. The appropriate review asks whether the moved target preserves the same requirement and whether a fresh verification observation is needed; the manifest cannot answer that semantic question from a path string alone.

Finally, suppose both current receipts are present. Review still follows the negative artifact to confirm the intended denial. The [receipt conversion](../../../crates/molten-evidence-proof-core/src/traceability/tracking/runs.rs) carries the receipt's decision and its run diagnostics into coverage. Coverage admission reports any invalid run as `stale-<kind>-invalid-run`, so an invalid negative observation cannot discharge a requirement even though its decision is also `deny`. See the [verification receipt contract](verification-run-receipt-contract.md). A covered manifest still does not remove the need to inspect what the negative run actually exercised.

## Review guidance and limits

The existing tests include strict-policy rejection of raw tuples and receipt-backed positive/negative derivation. Suggested targeted checks are `cargo test --lib receipt_backed_policy_denies_raw_compatibility_tuples` and `cargo test --lib verification_run_receipts_derive_receipt_backed_coverage`; neither is claimed as executed here.

A useful review starts with the requirement set, then examines purpose-separated evidence, then exemptions and stale entries, and only afterward reads the summary. Keep the canonical manifest distinct from terminal output and retain the policy that governed its construction. Traceability demonstrates the supplied relationship between requirements and evidence. It does not grant execution authority, establish production readiness, or prove that every behavior implied by a natural-language requirement has been tested.

## Sources

- [Proof workflow](../../proof-workflow.md)
- [Distributed testing evidence](../../distributed-testing.md)
- [Traceability entry construction](../../../crates/molten-evidence-proof-core/src/traceability/tracking/entries.rs)
- [Evidence and exemption validation](../../../crates/molten-evidence-proof-core/src/traceability/tracking/entries.rs)
- [Summary decisions](../../../crates/molten-evidence-proof-core/src/traceability/tracking/assembly.rs)
- [Canonical manifest values](../../../crates/molten-evidence-proof-core/src/traceability/encode.rs)
- [Receipt conversion and regression tests](../../../crates/molten-evidence-cluster-shell/src/trace_core/tests/ledger.rs)
- [Technical companion](../README.md)
