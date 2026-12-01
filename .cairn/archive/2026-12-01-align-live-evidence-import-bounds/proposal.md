## Why

The production Molten cohort's snapshot catch-up campaign (R3) ran the `catch-up.ncl` workload: 3,072 operations, `evidence.max_events` 8,192, `evidence.max_bytes` 16 MiB and a 60 s recovery timeout. The checker's verdict was `valid`, but the campaign classified as `bounded-live-incomplete` with the import issue `evidence-denied:Bounds`.

Intake copies the admitted profile's bounds into `expected.json`, and the importer then checked them against its own literals: at most 4,096 events, 8 MiB of witness bytes and 120 s of recovery (`src/reliability/import/evidence/checks.rs`). Register profile admission (`molten-reliability-model-core::profile::admit`) and the Nickel contract (`config/live-reliability/contracts.ncl`) accept up to 131,072 events, 128 MiB and one hour. So a profile both admission layers accept could never import. The same drift exists in three more places:

- the checker runner caps its `max_bytes` at 8 MiB (`src/reliability/import/checker.rs`), below histories the profile admits;
- the readiness proof check caps endpoints with its own literal 64;
- the CLI reads `observed.json`, the retained `history.json` and reports, and `check --history` under a fixed 16 MiB frame, while `observed.json` holds a history and two reports of up to the profile's `max_bytes` each, pretty-printed;
- every canonical reference projects at most 100,000 JSON values (`checker::canonical_value`), so a history, report or receipt of an admitted run above roughly 4,500 attempts cannot be referenced; catch-up with two full witness reports needs about 105,000.

## What Changes

- **Core:** `molten-reliability-model-core::profile` exports `MAX_EVIDENCE_EVENTS`, `MAX_EVIDENCE_BYTES`, `MAX_RECOVERY_TIMEOUT_MS` and `MAX_ENDPOINTS`, and `admit` uses them.
- **Importer:** its absolute envelope comes from these constants, and it is checked first, so a value beyond a cap denies as `Bounds`. A per-run bound above the admitted profile's own bound still denies as `Identity`. The readiness endpoint cap uses `MAX_ENDPOINTS`.
- **Checker:** `checker::Admitted::is_admissible` caps `max_bytes` at `MAX_EVIDENCE_BYTES`.
- **Reports:** the reference report must fit the witness bound, like the primary report.
- **Value budget:** `checker::canonical_value_within` takes a value budget. History, report and receipt references on the live evidence path (`evidence::document_ref`, the receipt projection, the checker runner and intake's history reference) use `evidence::EVIDENCE_VALUE_BUDGET`, 29 values per admitted event plus 64 Ki. Every other caller keeps 100,000.
- **CLI input bounds:** two new pure bounds, clamped to the cap.
  - `evidence::max_input_bytes(max_bytes)`, 2 × (3 × `max_bytes` + 1 MiB), is for `observed.json`: a history and two reports plus bounded records, doubled for pretty-printed JSON. `import` reads `expected.json` first, admits its profile, then reads `observed.json` under it.
  - `evidence::max_document_bytes(max_bytes)`, 2 × `max_bytes` + 1 MiB, is for one document. `intake` admits `product-profile.json` first, then reads `history.json` and each `report-*.json` under it, and keeps at most two documents' worth of reports. `check` denies an inadmissible checker, then reads `--history` under the bound of the checker's `max_bytes`.
  - Other inputs keep the 16 MiB frame.
- **Parity guard:** a root-crate test asserts that the `RegisterProfile` contract text in `contracts.ncl` states each Rust cap exactly once, following the repository's textual source-parity tests.

## Impact

- **Files**: `crates/molten-reliability-model-core/src/profile.rs` and `src/tests/mod.rs`; `src/reliability/import/{checker,evidence,evidenceproof,evidencetests}.rs`, `src/reliability/import/evidence/{checks,reportchecks,support,boundstests}.rs` and `src/reliability/import/intake/identity.rs`; `src/cli/ops/reliability/{mod,importing,intake}.rs` and `campaigns/livecohort.rs` (it reads its checker configuration for the changed `checked` helper); `docs/fabric-port-ownership.md`; `.cairn/specs/testing-harness/spec.md` through the delta.
- **Testing**:
  - an in-memory import of the catch-up bounds and of a profile at every cap;
  - `Bounds` beyond each cap, and `Identity` above the profile;
  - the reference-report witness bound and the checker byte cap;
  - a core test that `admit` accepts each cap and denies one more;
  - a catch-up import with two reports of 3,072 witness steps each, beyond the 100,000-value budget;
  - the Nickel parity test;
  - CLI reads of a 17 MiB input, accepted under the catch-up profile and denied under a 1 MiB profile, and the two-report total.
- **Behaviour**:
  - Every profile admission accepts can import. Before this change, profiles above 4,096 events, 8 MiB or 120 s always denied as `Bounds`.
  - Values beyond the caps now deny as `Bounds` even when they also exceed the profile.
  - A reference report larger than the witness bound now denies as `Witness`.
  - `intake` denies an inadmissible `product-profile.json` before reading the other members, and denies retained reports beyond two documents' worth of bytes.
  - `check` denies an inadmissible checker before reading the history.
- **Non-claims**:
  - The parity guard is textual: it checks that `contracts.ncl` states each Rust cap, not what Nickel evaluates.
  - The pretty-layout factor of 2 is measured on the catch-up observation with two full witness reports, not proven for every JSON shape.
  - The value budget is derived from the history and report shapes (semantic history v2, ChaosControl semantic check report v1); a new field per event needs a new budget.
  - A profile at the caps is admitted for import; reading a 128 MiB history still needs that much memory and more.
  - Nothing here re-runs the live campaign or is production evidence.
