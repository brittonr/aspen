## Context

The live import path has three layers that each bound evidence:

- **Admission:** `molten-reliability-model-core::profile::admit`, mirrored by the Nickel `RegisterProfile` contract in `config/live-reliability/contracts.ncl`, decides which register profiles exist.
- **Intake:** `src/reliability/import/intake.rs` copies an admitted profile's `evidence.max_events`, `evidence.max_bytes` and `recovery.timeout_ms` into `expected.json` as `max_events`, `max_witness_bytes` and `max_recovery_ms`.
- **Import:** `src/reliability/import/evidence/checks.rs` checks those per-run bounds against the admitted profile (`Identity`) and against absolute literals (`Bounds`).

The importer's literals were written for the first small workloads and never followed admission. The catch-up profile (8,192 events, 16 MiB) is inside admission and outside the importer.

The audit of every absolute bound on the path:

| Bound | Where | Admission | Action |
| --- | --- | --- | --- |
| `max_events` ≤ 4,096 | `checks.rs` | 131,072 | derive from `MAX_EVIDENCE_EVENTS` |
| `max_witness_bytes` ≤ 8 MiB | `checks.rs` | 128 MiB | derive from `MAX_EVIDENCE_BYTES` |
| `max_recovery_ms` ≤ 120 s | `checks.rs` | 1 h | derive from `MAX_RECOVERY_TIMEOUT_MS` |
| endpoints ≤ 64 | `checks.rs`, `evidenceproof.rs` | 64 | same value; derive from `MAX_ENDPOINTS` |
| faults ≤ 64, identities ≤ 32 | `checks.rs` | not profile fields | keep |
| checker `max_bytes` ≤ 8 MiB | `checker.rs` | histories up to 128 MiB | derive from `MAX_EVIDENCE_BYTES` |
| checker `timeout_ms` ≤ 120 s | `checker.rs` | not a profile field | keep |
| checker image ≤ 128 MiB | `checker/image.rs` | unrelated | keep |
| input frame 16 MiB | CLI `read`, intake members | `observed.json` holds up to 3 × `max_bytes` | profile-derived bound for history-carrying inputs |
| profiles ≤ 4 | `comparison.rs` | one per environment, 4 environments | keep |
| canonical projection ≤ 100,000 values | `checker::canonical_value` | ~29 values per admitted event | evidence budget from `MAX_EVIDENCE_EVENTS` on the live evidence path |

## Decisions

### Decision: One exported constant per admission cap

**Choice:** `profile.rs` exports `MAX_EVIDENCE_EVENTS`, `MAX_EVIDENCE_BYTES`, `MAX_RECOVERY_TIMEOUT_MS` and `MAX_ENDPOINTS`. `admit`, the importer's envelope (`checks::within_admission_caps`), the readiness endpoint check and the checker's `is_admissible` all use them.

**Rationale:** The importer can no longer reject a profile admission accepts, and a future change to a cap moves every layer at once. The per-run checks against the admitted profile stay as they were.

### Decision: The absolute envelope is checked before the profile comparison

**Choice:** `validate_identity` first denies `Bounds` for any per-run value outside 1..=cap, or for more than 64 fault observations. Only then does it compare per-run values with the admitted profile (`Identity`).

**Rationale:** Once the caps equal admission's, a value beyond a cap also exceeds every admitted profile, so the `Bounds` branch could never fire after the `Identity` comparison. Checking the envelope first keeps both outcomes reachable and distinct: beyond the caps is `Bounds`, beyond this profile is `Identity`.

### Decision: The checker takes the evidence cap

**Choice:** `checker::Admitted::is_admissible` admits `max_bytes` in 1..=`MAX_EVIDENCE_BYTES`, and `run` uses it.

**Rationale:** The runner writes the compact history and reads back the report, each bounded by `max_bytes` with `take(max_bytes + 1)`. Memory stays bounded by that same value, and the history is already held in memory. No code depends on the smaller 8 MiB cap, and it denied histories the profile admits.

### Decision: Evidence references take a budget derived from the event cap

**Choice:** `checker::canonical_value_within(value, budget)` takes the value budget; `canonical_value` and `canonical_ref` keep 100,000 for every other caller (ChaosControl conformance, mechanism profiles, plans, probes). `evidence::EVIDENCE_VALUE_BUDGET` = `MAX_EVIDENCE_EVENTS` × 29 + 65,536 serves `evidence::document_ref` (history and report references in the checker runner, report checks and intake) and the receipt projection.

**Rationale:** The projection counts every JSON value. From the serde shapes:
- **History event:** at most 15 values. The largest is an `invoke`: the object, `kind`, eight scalar fields, and an `input` object with `function` and a tagged `Value` (object, `type`, `value`).
- **Each checker report, per event:** at most 7 values. A witness step has an object and four fields, plus one retained and one remaining attempt id.
- **Receipt:** holds the history and both reports, so at most 29 values per event. The 64 Ki allowance covers the fixed fields, identities, faults, final reads and readiness proofs.
- **Plans:** stay under 100,000 (at most 4,096 operations of 15 values each).

Catch-up with two reports of 3,072 witness steps needs about 105,000 values; the test proves the default budget cannot project it.

### Decision: The CLI bounds history-carrying inputs by the admitted profile

**Choice:** Two pure bounds, with `max_bytes` clamped to the cap.
- `evidence::max_input_bytes(max_bytes)` = 2 × (3 × `max_bytes` + 1 MiB), for `observed.json`. That file holds:
  - the compact history, at most `max_bytes` (the history audit);
  - the primary and reference reports, each at most the witness bound, which is at most `max_bytes` (the reference bound is new here);
  - records bounded by the endpoint, fault and identity caps, well under 1 MiB.
- `evidence::max_document_bytes(max_bytes)` = 2 × `max_bytes` + 1 MiB, for one retained `history.json`, one `report-*.json`, or `check --history` (with the admitted checker's `max_bytes`). Intake keeps at most two documents' worth of report bytes in total: the primary and reference reports the import reads.
- Intake writes `observed.json` pretty-printed. A test measures the pretty layout of the catch-up observation, with two reports of 3,072 witness steps each, at under twice its compact size, for the observation and for each document.
- Read order: `import` admits the profile from `expected.json` (still read under the 16 MiB frame) before reading `observed.json`. `intake` admits `product-profile.json` before reading `history.json` and the reports. `check` denies an inadmissible checker before reading the history.

**Rationale:**
- A fixed frame either rejects admitted profiles (16 MiB) or lets every small run allocate up to the largest profile's size. A bound derived from the admitted profile is as tight as that profile allows. A per-document bound and the report total keep intake from holding 128 reports of a whole observation's size each.
- Reading `expected.json` first costs nothing: its profile is admitted before `observed.json` is used anyway.

**Alternatives rejected:**
- **A global frame of 2 × (3 × 128 MiB + 1 MiB):** every run could allocate about 770 MiB, and a test of its denial would need a file of that size.
- **Writing `observed.json` compact:** changes a retained artifact's layout for no gain once the bound covers pretty layout.
- **Reading only the reports the pinned checkers name:** it would duplicate the intake's checker pin selection in the shell. The two-document total bounds memory the same way.

### Decision: A textual Nickel parity guard

**Choice:** `boundstests.rs` reads `contracts.ncl` and `catch-up.ncl` with `include_str!`. It cuts the `RegisterProfile` contract from `let RegisterProfile` to its closing `)] in`, and asserts that this text states each cap exactly once (`max_events | Bounded 131072,` and the others), so a moved or commented copy elsewhere cannot satisfy it. It also asserts that the catch-up profile still states the bounds the catch-up test uses.

**Rationale:** The repository's source-parity tests compare checked-in text (`pilots/schema-migration/tests/pilot.rs` matches `source.ncl` against `flake.nix`). Nickel evaluation is not available to unit tests. `checks.live-reliability-profiles` evaluates the contract itself.

## Risks / Trade-offs

- **Larger allocations.** A profile near the caps makes the CLI read hundreds of MiB and parse them into `serde_json::Value`. That is the size admission allows. The catch-up profile reads at most about 98 MiB.
- **Changed denial outcome.** An `expected.json` beyond a cap that also exceeds its profile now reports `Bounds`, not `Identity`; no caller branches on which.
- **Reference reports.** A reference report larger than the witness bound now denies as `Witness`. Both reports describe the same history under the same bounds, so they are the same order of size.
- **Pretty-layout factor.** Measured, not proven: deeply nested small values could exceed 2×. The history and report schemas have fixed, shallow depth.
- **Value budget tied to schemas.** A new per-event field in the semantic history or checker report raises the per-event count. The budget's comment states the count it assumes; no test catches a schema that outgrows it at the cap.
- **More than two retained reports.** A rail that retains more report bytes than two documents' worth is denied at intake, even if the import would read only two of them.

## Open questions

None.
