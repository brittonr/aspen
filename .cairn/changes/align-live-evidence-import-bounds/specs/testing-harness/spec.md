# Testing harness deltas

## ADDED Requirements

### Requirement: Live evidence import admits every admitted profile
r[molten.testing.live_reliability_import_bounds] The live reliability evidence importer MUST derive every absolute event, witness-byte, recovery-time and endpoint bound, the checker's byte bound, and the value budget of its history, report and receipt references from the register profile admission caps (`MAX_EVIDENCE_EVENTS`, `MAX_EVIDENCE_BYTES`, `MAX_RECOVERY_TIMEOUT_MS`, `MAX_ENDPOINTS`), so that evidence for any profile admission accepts can import. A per-run value outside those caps MUST deny as `Bounds`; a per-run bound above the admitted profile's own bound MUST deny as `Identity`. Both checker reports MUST fit the witness bound. The shell MUST read every history-carrying input under a byte bound derived from the admitted profile's `evidence.max_bytes` (or the checker's `max_bytes`), never under a fixed frame smaller than what that profile admits, and MUST bound each retained history or report as one document and the retained reports together. The Nickel `RegisterProfile` contract MUST state the same caps.

#### Scenario: The snapshot catch-up profile imports
- GIVEN a complete valid run of a profile with 8,192 events, 16 MiB of evidence and a 60 s recovery timeout
- WHEN offline import runs
- THEN it imports as `bounded-valid`, and so do a profile at every admission cap and a catch-up run whose primary and reference reports each carry 3,072 witness steps.

#### Scenario: Bounds beyond admission or the profile deny
- GIVEN expected bounds one beyond an admission cap, or within the caps but above the admitted profile's own bounds
- WHEN offline import runs
- THEN the first denies as `Bounds` and the second as `Identity`.

#### Scenario: Shell inputs follow the admitted profile
- GIVEN an evidence input and a retained history above 16 MiB
- WHEN `import` or `intake` reads them under the catch-up profile, and under a profile admitting 1 MiB of evidence
- THEN the first reads succeed and the second deny before parsing.

#### Scenario: Retained reports stay within two documents
- GIVEN a campaign under a profile admitting 1 MiB of evidence with two, then three, retained reports of 2.5 MiB each
- WHEN `intake` reads the campaign
- THEN it keeps the two reports and denies the third.
