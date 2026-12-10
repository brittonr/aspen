## ADDED Requirements

### Requirement: Wasm component profile identity uses canonical packed Preserves and local Tracey guard handles macro-wrapped markers
r[molten.evidence_gates.canonical_wasm_ref_and_tracey_sync] `wasm_component::r#ref` MUST compute profile identity as BLAKE3 over canonical packed Preserves bytes (`molten-preserves-core`) rather than Rust `Debug`-formatted strings. Aspen's `tools/tracey/inherited_debt_guard.rs` MUST handle macro-wrapped verify-traceability markers cleanly (verified with both compiled-macro positive controls and uncompiled-module negative controls) so previously stripped D1 markers are restored without false positives; any update to the pinned `cairn-validator` input MUST occur only through a reviewed pin, re-vendor, re-export, and drift check rather than requiring ambient `main` agreement. Detached pilots (`pilots/orchestration`, `spacewasm-pilot`) MUST carry an explicit reviewed disposition (graduate into an admitted extension or archive cleanly out of the root repository).

#### Scenario: Wasm component profile ref is invariant to Rust Debug formatting
- GIVEN two canonical Wasm component profiles encoding identical Preserves fields
- WHEN `wasm_component::r#ref` computes their identity
- THEN it produces the exact BLAKE3 digest of canonical packed Preserves bytes independent of Rust `Debug` output.

#### Scenario: Repaired inherited_debt_guard admits compiled macro markers and rejects uncompiled modules
- GIVEN `tools/tracey/inherited_debt_guard.rs` running against compiled macro-wrapped tests (restored D1 verify markers) and a planted uncompiled-module verify marker
- WHEN `checks.inherited-tracey-debt` executes
- THEN compiled macro markers are recognized accurately and the planted uncompiled-module marker fails closed.
