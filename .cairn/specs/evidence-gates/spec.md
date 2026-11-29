# Evidence Gates

## Purpose

Evidence gates define how Molten receipts are attributed, verified, chained, and kept separate from subsystem authority.

## Requirements

### Requirement: Signed envelopes preserve subject hashes
r[molten.evidence.signed_receipts.envelope] A signed receipt envelope MUST wrap a canonical receipt without changing the subject receipt's canonical ref.

#### Scenario: Signing a gate receipt preserves gate receipt ref
- GIVEN a canonical `<gate-receipt-v1 ...>`
- WHEN the receipt is signed
- THEN the signed envelope names the same gate receipt ref
- AND the signature covers the canonical bytes of that receipt

### Requirement: Signature verification is fail-closed
r[molten.evidence.signed_receipts.verify] Evidence profiles that require signatures MUST reject missing, malformed, unauthorized, or stale signatures before accepting pass evidence.

#### Scenario: Wrong key purpose is rejected
- GIVEN a signed receipt using a key authorized only for diagnostics
- WHEN a production gate profile requires pass-evidence signing
- THEN the receipt is rejected

#### Scenario: Mismatched subject ref is rejected
- GIVEN a signed envelope whose subject ref does not hash to the embedded receipt
- WHEN verification runs
- THEN verification fails closed

### Requirement: Local signer fixtures
r[molten.evidence.signed_receipts.key_fixtures] Molten SHOULD provide deterministic local signer, key, purpose, and trust-root fixtures for harness and CLI verification without treating those fixtures as production trust.

#### Scenario: Local fixture signs pass evidence
- GIVEN a local development receipt and fixture signer settings
- WHEN signing runs in the harness or CLI
- THEN the signed envelope verifies under the matching fixture purpose, trust root, and key
- AND production profiles MAY still require non-fixture trust roots

### Requirement: Generic signed receipt CLI
r[molten.evidence.signed_receipts.cli] Molten MUST provide CLI commands to sign canonical receipts and verify signed receipt envelopes with configured purpose, trust root, key, signer, and subject constraints.

#### Scenario: CLI verifies configured signature policy
- GIVEN a signed receipt envelope
- WHEN the CLI verifies it with an expected signer, subject ref, purpose, trust root, and key
- THEN verification passes only when all configured signature policy fields match

### Requirement: Signed receipt test coverage
r[molten.evidence.signed_receipts.tests] Molten SHOULD cover wrong signer, wrong purpose, wrong key, mismatched subject ref, malformed envelope, unsupported algorithm, and missing trust-root failures in automated tests.

#### Scenario: Signature negative tests fail closed
- GIVEN malformed or policy-mismatched signed receipt envelopes
- WHEN verification runs
- THEN tests assert verification fails closed with diagnostics before the receipt is accepted

### Requirement: Receipt chains are explicit
r[molten.evidence.signed_receipts.chain] Signed receipt envelopes SHOULD name parent receipt refs when one receipt depends on another.

#### Scenario: Verify receipt chains to report gate receipt
- GIVEN a sealed repro verify receipt
- WHEN it is signed
- THEN the signed envelope names the embedded report gate receipt as a parent
- AND chain verification can reconstruct the gate-to-verify dependency

### Requirement: Operator receipt signing CLI
r[molten.evidence.signed_receipts.operator_receipts_cli] Molten MUST expose top-level receipt signing and signed receipt verification commands for canonical dogfood and release evidence artifacts.

#### Scenario: Operator signs and verifies a release receipt
- GIVEN a canonical dogfood or release receipt file
- WHEN an operator runs receipt signing and signed verification with a signer, purpose, trust root, key, and optional expected subject ref
- THEN Molten emits or verifies a `signed-receipt-v1` envelope that binds the subject ref, signer identity, purpose, trust root, parent refs, and canonical subject bytes

### Requirement: Signed release bundle members
r[molten.evidence.signed_receipts.release_bundle_members] Release evidence bundle verification MAY require signed Preserves member receipts and MUST deny the bundle review when required signatures are missing, malformed, signed by the wrong signer, scoped to the wrong purpose, or bound to a subject ref outside the bundle.

#### Scenario: Bundle verification requires signed member receipts
- GIVEN a release evidence bundle with dogfood report, release gate, Nix evidence, and Nix verify Preserves members
- WHEN verification is run with signed members required
- THEN every Preserves member ref has a verified signed envelope for the configured signer, purpose, trust root, and key before the bundle receipt can pass

#### Scenario: Wrong signer denies bundle review
- GIVEN a signed member envelope from a signer that is not configured for the release review profile
- WHEN release bundle verification requires signed member receipts
- THEN it emits a `release-evidence-bundle-verify-receipt-v1` with decision `deny` and diagnostics identifying the signer mismatch

### Requirement: Signed receipt keyring records
r[molten.evidence.signed_receipts.keyring_records] Molten MUST represent signed receipt verification keys and key revocations as canonical evidence artifacts with stable refs, signer identity, trust root, key id, generation or revocation reason, and evidence-only checks.

#### Scenario: Key import writes auditable evidence
- GIVEN a signer id, trust root, key id, and local fixture verification key
- WHEN an operator imports the key into the signed receipt keyring
- THEN Molten stores a canonical `signed-receipt-key-v1` artifact in the ledger
- AND the artifact binds the signer, trust root, key id, generation, predecessor ref, and evidence-only caveat

#### Scenario: Revocation writes immutable evidence
- GIVEN an imported signed receipt key
- WHEN an operator revokes the key
- THEN Molten stores a canonical `signed-receipt-key-revocation-v1` artifact naming the revoked key ref
- AND future keyring verification treats that key as ineligible without mutating the original key record

### Requirement: Signed receipt keyring CLI
r[molten.evidence.signed_receipts.keyring_cli] Molten MUST expose ledger-backed CLI commands to import, list, show, revoke, and rotate signed receipt verification keys.

#### Scenario: Operator rotates a signing key
- GIVEN a current signed receipt key record
- WHEN an operator rotates it with a new key id and key material
- THEN Molten stores a new key record with a predecessor ref
- AND Molten stores a revocation record for the old key that names the new key as its successor

### Requirement: Signed receipt keyring verification
r[molten.evidence.signed_receipts.keyring_verify] Signed receipt verification MAY resolve keys from a ledger keyring and MUST fail closed when the selected key is missing, ambiguous, stale, revoked, scoped to the wrong signer, scoped to the wrong trust root, or unable to verify the envelope signature.

#### Scenario: Revoked key denies signed receipt verification
- GIVEN a signed receipt envelope that verifies with an imported key
- AND a key revocation record for that key is present in the keyring ledger
- WHEN verification runs with that keyring
- THEN verification fails closed with diagnostics that identify the revocation

#### Scenario: Ambiguous keyring denies verification
- GIVEN multiple current unrevoked key records for the same signer and trust root
- WHEN verification runs without a key id or key ref disambiguator
- THEN verification fails closed and requires an explicit key id or key ref

### Requirement: Release bundle signed members use keyring policy
r[molten.evidence.signed_receipts.keyring_release_bundle] Release evidence bundle verification MAY require signed member receipts to verify through a ledger keyring and MUST deny the bundle review when a required member is signed by a missing, ambiguous, stale, revoked, wrong-signer, wrong-purpose, or wrong-trust-root key.

#### Scenario: Bundle verification uses current keyring key
- GIVEN a release evidence bundle with signed Preserves members
- AND a keyring ledger containing the current unrevoked signer key
- WHEN release bundle verification runs with `--require-signed-members` and keyring inputs
- THEN every signed member must verify through the current key before the bundle verify receipt can pass

### Requirement: Signed receipt keyring remains evidence only
r[molten.evidence.signed_receipts.keyring_evidence_only] Signed receipt key records, revocation records, and keyring verification decisions MUST NOT grant authority, policy, provenance, resource, transport, source-gate, retention, destructive-operation trust, or permission to bypass subsystem gates.

#### Scenario: Current key does not grant release authority
- GIVEN a current unrevoked keyring key and passing signed receipt verification
- WHEN a subsystem performs privileged, destructive, transport, provenance-sensitive, source-gated, or retention-sensitive work
- THEN it still requires its own matching gate receipts and MUST NOT treat the keyring record or signed envelope as subsystem authority

### Requirement: Release promotion gate receipt
r[molten.evidence.release_promotion.receipt] Molten MUST emit a canonical `release-promotion-gate-receipt-v1` that aggregates release bundle verification, signed keyring currentness, source evidence, Octet evidence, Cairn evidence, diagnostics, and evidence-only caveats.

#### Scenario: Promotion receipt passes for complete evidence graph
- GIVEN a passing release evidence bundle verification receipt
- AND a current unrevoked signed receipt key selected from the keyring
- AND source, Octet, and Cairn evidence markers
- WHEN release promotion verification runs
- THEN Molten emits a `release-promotion-gate-receipt-v1` with decision `pass`
- AND the receipt binds the bundle verify ref, selected key ref, source evidence ref, Octet evidence ref, and Cairn evidence ref

### Requirement: Release promotion CLI
r[molten.evidence.release_promotion.cli] Molten MUST expose `molten dogfood release-promote` to create release promotion receipts from a realized dogfood output, bundle verification receipt, signed keyring ledger, and explicit source/Octet/Cairn evidence markers.

#### Scenario: CLI writes pass or deny receipt
- GIVEN promotion inputs that are complete or incomplete
- WHEN the CLI runs
- THEN it writes a canonical promotion receipt to the requested output path
- AND denial diagnostics are stored in the receipt rather than only in logs

### Requirement: Promotion binds signed keyring currentness
r[molten.evidence.release_promotion.keyring] Release promotion MUST fail closed when the selected signed receipt key is missing, ambiguous, stale, revoked, scoped to the wrong signer, or scoped to the wrong trust root.

#### Scenario: Revoked key denies promotion
- GIVEN a release bundle verification receipt that otherwise passes
- AND a keyring ledger containing a revocation record for the selected signed receipt key
- WHEN release promotion runs with that key selected
- THEN the promotion receipt decision is `deny`
- AND diagnostics identify the signed keyring currentness failure

### Requirement: Promotion binds bundle verification and output path
r[molten.evidence.release_promotion.bundle] Release promotion MUST bind the release bundle verification receipt and the realized output path ref and MUST deny promotion when the bundle verification receipt is not passing or was produced for a different output path.

#### Scenario: Stale bundle verification denies promotion
- GIVEN a bundle verification receipt for one output path
- WHEN promotion is run against a different realized output path
- THEN the promotion receipt decision is `deny`
- AND diagnostics identify the output path ref mismatch

### Requirement: Promotion binds source, Octet, and Cairn evidence markers
r[molten.evidence.release_promotion.source_gates] Release promotion MUST bind explicit source, Octet, and Cairn evidence markers as deterministic refs and MUST deny promotion when any required marker is missing.

#### Scenario: Missing source gate marker denies promotion
- GIVEN a passing bundle verification receipt and current signed key
- WHEN the source evidence marker is empty
- THEN the promotion receipt decision is `deny`
- AND diagnostics identify the missing source evidence marker

### Requirement: Signed release promotion receipt
r[molten.evidence.release_promotion.signed_receipt] Molten's dogfood release evidence MUST sign the final `release-promotion-gate-receipt-v1` with a distinct `release-promotion` signed receipt purpose.

#### Scenario: Promotion receipt is signed after promotion passes
- GIVEN a dogfood release output with a passing release promotion gate receipt
- WHEN the dogfood release check finishes
- THEN it emits a signed receipt envelope for `release-promotion-gate.preserves`
- AND the signed envelope uses purpose `release-promotion`

### Requirement: Signed promotion receipt keyring verification
r[molten.evidence.release_promotion.signed_receipt_verify] Molten's dogfood release evidence MUST verify the signed release promotion receipt through the signed receipt keyring and fail the check when verification does not pass.

#### Scenario: Keyring verifies signed promotion receipt
- GIVEN a signed promotion receipt envelope and the dogfood signed receipt keyring
- WHEN signed receipt verification runs with the selected key id, signer, trust root, and purpose
- THEN verification passes
- AND the verification log is preserved with the dogfood release output

### Requirement: Release promotion summary record
r[molten.evidence.release_promotion.summary_record] Molten MUST emit a canonical `release-promotion-summary-v1` artifact that summarizes promotion receipt, signed promotion envelope, selected keyring key, source evidence, Octet evidence, Cairn evidence, diagnostics, and evidence-only checks.

#### Scenario: Summary binds promotion readback refs
- GIVEN a realized dogfood release output with promotion evidence
- WHEN release promotion summary generation runs
- THEN the summary binds the promotion receipt ref, signed envelope ref, signed subject ref, signed key ref, source ref, Octet ref, and Cairn ref

### Requirement: Release promotion summary CLI
r[molten.evidence.release_promotion.summary_cli] Molten MUST expose `molten dogfood release-promotion-summary` to write promotion summaries from a realized dogfood output and signed receipt keyring.

#### Scenario: CLI writes summary artifact
- GIVEN a dogfood release output and signed receipt keyring
- WHEN the summary CLI runs
- THEN it writes `release-promotion-summary-v1` to the requested output path
- AND prints a status line containing the summary decision and refs

### Requirement: Signed promotion summary readback
r[molten.evidence.release_promotion.summary_signed_readback] Release promotion summaries MUST verify the signed promotion envelope through the selected keyring key and require the signed subject ref to match the promotion receipt ref.

#### Scenario: Signed promotion readback passes
- GIVEN a passing promotion receipt and signed promotion envelope over that receipt
- AND a current unrevoked signed receipt key
- WHEN summary generation runs
- THEN the summary decision is `pass`
- AND it binds the signed envelope and key refs

### Requirement: Promotion summary denies stale or missing readback
r[molten.evidence.release_promotion.summary_deny_readback] Release promotion summaries MUST emit deny evidence when the promotion receipt is missing, not passing, bound to another output path, unsigned, signed for another subject, or signed by a missing/stale/revoked key.

#### Scenario: Missing signed promotion denies summary
- GIVEN a passing promotion receipt
- AND no signed promotion envelope in the dogfood output
- WHEN summary generation runs
- THEN the summary decision is `deny`
- AND diagnostics identify signed promotion verification failure

### Requirement: Promotion summary remains evidence only
r[molten.evidence.release_promotion.summary_evidence_only] Release promotion summaries MUST NOT grant authority, policy, provenance, resource, transport, source-gate, retention, destructive-operation trust, release publication authority, or permission to bypass subsystem gates.

#### Scenario: Summary does not replace subsystem gates
- GIVEN a passing release promotion summary
- WHEN a subsystem or release publisher requires its own authority or gate evidence
- THEN the summary MUST NOT be sufficient authority
- AND the subsystem MUST still require its own gate evidence

### Requirement: Signed promotion subject binding
r[molten.evidence.release_promotion.signed_subject_binding] Molten's dogfood release evidence MUST verify the signed release promotion receipt against the exact subject ref emitted by `molten dogfood release-promote`.

#### Scenario: Signed promotion subject matches emitted promotion receipt
- GIVEN a release promotion gate receipt emitted by dogfood release promotion
- AND a signed receipt envelope for release promotion
- WHEN signed promotion verification runs
- THEN verification requires the signed envelope subject ref to equal the emitted promotion receipt ref
- AND verification fails when the signed envelope subject ref differs

### Requirement: Signed promotion subject binding remains evidence only
r[molten.evidence.release_promotion.signed_subject_evidence_only] Signed promotion subject-ref binding MUST NOT grant authority, policy, provenance, resource, transport, source-gate, retention, destructive-operation trust, release publication authority, or permission to bypass subsystem gates.

#### Scenario: Subject binding does not grant publication authority
- GIVEN a signed promotion receipt whose subject ref matches the emitted promotion receipt
- WHEN release publication or a subsystem operation requires authority
- THEN the matching subject binding MUST NOT be treated as sufficient authority
- AND the subsystem MUST still require its own gate evidence

### Requirement: Signed promotion receipt remains evidence only
r[molten.evidence.release_promotion.signed_receipt_evidence_only] Signed release promotion receipts MUST NOT grant authority, policy, provenance, resource, transport, source-gate, retention, destructive-operation trust, release publication authority, or permission to bypass subsystem gates.

#### Scenario: Signed promotion is not release authority
- GIVEN a verified signed release promotion receipt
- WHEN a subsystem or release publisher requires its own authority or gate evidence
- THEN it MUST NOT treat the signed promotion receipt as sufficient authority
- AND it MUST still require the subsystem or publication gate evidence

### Requirement: Release promotion remains evidence only
r[molten.evidence.release_promotion.evidence_only] Release promotion receipts MUST NOT grant authority, policy, provenance, resource, transport, source-gate, retention, destructive-operation trust, or permission to bypass subsystem gates.

#### Scenario: Promotion pass does not replace subsystem gates
- GIVEN a passing release promotion receipt
- WHEN a subsystem performs privileged, destructive, transport, provenance-sensitive, source-gated, or retention-sensitive work
- THEN it still requires its own matching gate receipts and MUST NOT treat the promotion receipt as subsystem authority

### Requirement: Signed evidence remains evidence only
r[molten.evidence.signed_receipts.evidence_only] Signed receipt envelopes and signed release bundle member checks MUST NOT grant authority, policy, provenance, resource, transport, source-gate, retention, destructive-operation trust, or permission to bypass subsystem gates.

#### Scenario: Signature does not replace subsystem gates
- GIVEN a signed release evidence receipt passes verification
- WHEN a subsystem performs privileged, destructive, transport, provenance-sensitive, source-gated, or retention-sensitive work
- THEN it still requires its own matching gate receipts and MUST NOT treat the signed envelope as subsystem authority

### Requirement: Release export manifest
r[molten.evidence.release_export.manifest] Release evidence export manifests MUST bind a realized dogfood output path, the release promotion summary ref, deterministic member path/content refs, and evidence-only/no-authority checks in canonical Preserves.

#### Scenario: Manifest binds portable release evidence members
- GIVEN a realized dogfood output with pass promotion summary evidence
- WHEN an operator creates a release export manifest
- THEN the manifest records the output path ref, promotion summary ref, member refs, deterministic layout check, evidence-only check, and no-release-authority check

### Requirement: Release export archive
r[molten.evidence.release_export.archive] Release evidence archives MUST use deterministic member ordering and file metadata so the same manifest and member bytes produce a stable portable review artifact.

#### Scenario: Deterministic archive export
- GIVEN a release export manifest and its listed members
- WHEN an operator writes the release evidence archive
- THEN the archive contains the manifest and listed payload members with deterministic tar metadata and without using logs as primary evidence

### Requirement: Release export verification
r[molten.evidence.release_export.verify] Release export verification MUST recompute member refs from the archive and emit a pass/deny receipt instead of relying on archive command logs.

#### Scenario: Tampered export denies
- GIVEN a release evidence archive with a missing, extra, stale, or tampered payload member
- WHEN an operator verifies the archive
- THEN verification emits `release-export-verify-receipt-v1` with decision `deny` and diagnostics identifying the member binding failure

### Requirement: Release export dogfood
r[molten.evidence.release_export.dogfood] The Nix dogfood release check MUST emit a portable release evidence archive, manifest, and verification receipt while preserving the evidence-only boundary.

#### Scenario: Dogfood emits portable export evidence
- GIVEN the dogfood release flow has produced signed promotion and promotion summary evidence
- WHEN the Nix dogfood check completes
- THEN it emits `release-evidence.tar.zst`, `release-export-manifest.preserves`, and `release-export-verify.preserves` with pass verification and no release authority granted

### Requirement: Malformed release export archives deny with receipts
r[molten.evidence.release_export.malformed_archive_denies] Release export verification MUST emit a canonical deny receipt, rather than relying on process failure or logs, when an archive is structurally readable but missing its manifest.

#### Scenario: Missing manifest emits deny receipt
- GIVEN a release evidence archive without `release-export-manifest.preserves`
- WHEN an operator runs `molten dogfood release-export-verify`
- THEN Molten emits `release-export-verify-receipt-v1` with decision `deny`
- AND diagnostics identify the missing manifest

### Requirement: Release export member diagnostics
r[molten.evidence.release_export.member_diagnostics] Release export verification MUST diagnose duplicate archive paths, extra unlisted members, missing listed members, stale member refs, and tampered member bytes in the verification receipt.

#### Scenario: Archive member mismatch emits diagnostics
- GIVEN a release evidence archive with duplicate, extra, missing, stale, or tampered members
- WHEN release export verification runs
- THEN the verification receipt has decision `deny`
- AND diagnostics identify the archive member binding problem

### Requirement: Gate receipts bind executor execution receipts
r[molten.evidence.executor_resource_gate_receipts.aggregate_ref] Gate receipts MUST include a canonical aggregate ref for all executor execution receipts embedded in the validated report.

#### Scenario: Execution receipt aggregate is named
- GIVEN a report with Steel or Wasm execution receipt events
- WHEN a gate receipt is emitted
- THEN its artifact refs include `executor-execution-receipts`
- AND the ref is derived from the canonical sequence of execution receipt events

### Requirement: Gate receipts expose executor resource checks
r[molten.evidence.executor_resource_gate_receipts.checks] Gate receipts MUST explicitly include checks for executor resource and ABI bounds that are required for pass evidence.

#### Scenario: Steel resource bounds are visible at the gate
- GIVEN a report containing reviewed Steel execution receipts
- WHEN a gate receipt is parsed
- THEN the receipt includes `steel-resource-bounds`

#### Scenario: Wasm ABI bounds are visible at the gate
- GIVEN a report containing reviewed Wasm ABI execution receipts
- WHEN a gate receipt is parsed
- THEN the receipt includes `wasm-abi-byte-bounds` and `wasm-guest-memory-bounds`

### Requirement: Basalt/UCAN authority receipts bind all admission inputs
r[molten.evidence.basalt_ucan.authority_receipt_binding] Pass-evidence gates MUST require Basalt/UCAN authority receipts for Basalt-governed capability admission, and those receipts MUST bind request ref, contract id, resource, ability, Basalt policy/source/export refs, UCAN proofset ref, UCAN verification receipt refs, derived grant refs, Basalt enforcement result, decision, diagnostics, and evidence-only caveats.

#### Scenario: Gate receipt includes Basalt/UCAN authority refs
- GIVEN a deterministic report whose side effects were admitted through Basalt/UCAN authority
- WHEN pass-evidence gate checking emits a gate receipt
- THEN the receipt includes artifact refs for the UCAN proofset, UCAN verification receipts, Basalt enforcement receipt, derived grant refs, and request ref
- AND each ref is recomputed or validated before the gate passes.

#### Scenario: Tampered authority binding fails gate
- GIVEN a report whose Basalt/UCAN authority receipt names a stale proofset ref, derived grant ref, Basalt policy ref, enforcement receipt, or request ref
- WHEN pass-evidence gate checking runs
- THEN the gate fails closed before accepting the report as pass evidence.

### Requirement: Authority receipt replay remains evidence-only
r[molten.evidence.basalt_ucan.replay_evidence_only] Basalt/UCAN authority receipts used during replay MUST validate historical decisions without minting new current authority, bypassing current revocation/replay checks, or replacing subsystem-specific gates.

#### Scenario: Replay validates old decision without current authority
- GIVEN a historical report with a passing Basalt/UCAN authority receipt
- AND the underlying token is now expired or revoked
- WHEN deterministic replay validates the historical report
- THEN replay may accept the historical receipt as recorded evidence
- AND a new current operation with the same token must still deny unless current UCAN/Basalt admission passes.

### Requirement: Missing executor resource checks fail closed
r[molten.evidence.executor_resource_gate_receipts.validation] Gate receipt parsing MUST reject receipts missing the execution receipt aggregate ref or required executor resource checks.

#### Scenario: Tampered gate receipt drops resource check
- GIVEN a valid gate receipt
- WHEN `steel-resource-bounds` or `wasm-abi-byte-bounds` is removed
- THEN receipt parsing fails closed

### Requirement: Chain links preserve payload identity
r[molten.evidence.chain_hashing.link_model] Evidence chain links MUST be canonical Preserves artifacts whose refs are computed from the link bytes while preserving the canonical refs of linked payload artifacts.

#### Scenario: Linking a gate receipt does not change the receipt ref
r[molten.evidence.chain_hashing.link_model.preserve_payload]
- GIVEN a canonical `<gate-receipt-v1 ...>` with a known receipt ref
- WHEN a chain link names that receipt as its payload
- THEN the link has its own canonical link ref
- AND the payload ref inside the link equals the original gate receipt ref

#### Scenario: Link identity is stable
r[molten.evidence.chain_hashing.link_identity.stable]
- GIVEN the same chain scope, sequence, previous ref, payload ref, context refs, producer refs, and checks
- WHEN the link is encoded canonically twice
- THEN both encodings produce the same link ref

### Requirement: Chain appends are scoped and monotonic
r[molten.evidence.chain_hashing.genesis_append] Chain append validation MUST enforce genesis shape, same-scope previous-link binding, and monotonic sequence numbers within a chain scope/id/epoch.

#### Scenario: Genesis starts a scoped chain
r[molten.evidence.chain_hashing.genesis_append.genesis]
- GIVEN a chain link with sequence `0`
- WHEN the link has no previous ref and has an admitted chain scope/id/epoch
- THEN append validation accepts it as a genesis link

#### Scenario: Non-genesis links bind the previous link
r[molten.evidence.chain_hashing.genesis_append.previous]
- GIVEN an existing link at sequence `41` for a chain scope/id/epoch
- WHEN a new link for the same chain names the existing link as `prev` and uses sequence `42`
- THEN append validation accepts the continuity check

#### Scenario: Sequence gaps are rejected
r[molten.evidence.chain_hashing.genesis_append.gap]
- GIVEN an existing link at sequence `41`
- WHEN a new link for the same chain names that link as `prev` but uses sequence `43`
- THEN append validation fails closed with a gap diagnostic

### Requirement: Chain verification detects tampering and forks
r[molten.evidence.chain_hashing.verify_receipts] Chain verification MUST emit canonical verification receipts that identify verified links, payload refs, accepted anchor/head refs, and any tamper, gap, stale-head, missing-payload, or fork diagnostics.

#### Scenario: Previous-ref tampering is rejected
r[molten.evidence.chain_hashing.verify_receipts.prev_tamper]
- GIVEN a chain segment from an accepted anchor to a claimed head
- WHEN a link in the segment names a previous ref that does not match the prior verified link
- THEN verification rejects the segment
- AND the verification receipt names the first divergent link

#### Scenario: Fork is rejected under no-fork policy
r[molten.evidence.chain_hashing.verify_receipts.fork]
- GIVEN two links in the same chain scope/id/epoch that both name the same previous link
- WHEN the chain policy requires no forks
- THEN verification rejects the claimed head
- AND emits fork evidence naming both child link refs

#### Scenario: Diagnostic profile can retain fork evidence
r[molten.evidence.chain_hashing.verify_receipts.fork_diagnostic]
- GIVEN a detected fork
- WHEN the active evidence profile is diagnostic-only
- THEN the ledger may retain both fork links and the fork diagnostic receipt
- AND those artifacts do not satisfy production pass evidence gates

### Requirement: Gate profiles may require chain continuity
r[molten.evidence.chain_hashing.gate_receipts] Evidence gates SHOULD be able to require selected pass artifacts to descend from trusted chain anchors or fresh control-plane checkpoints.

#### Scenario: Production gate requires anchored receipt
r[molten.evidence.chain_hashing.gate_receipts.anchor_required]
- GIVEN a production evidence profile that requires chain-hashed receipts
- WHEN a valid gate receipt is not reachable from an accepted chain anchor or checkpoint
- THEN the production gate rejects the receipt as insufficient pass evidence

#### Scenario: Stale head is rejected
r[molten.evidence.chain_hashing.gate_receipts.stale_head]
- GIVEN a verified chain segment that descends from a trusted anchor
- AND a control-plane checkpoint names a newer accepted head for the same chain
- WHEN a gate attempts to use the older head without an admitted historical policy
- THEN the gate rejects the evidence as stale

### Requirement: Trellis predicates bound chain continuity
r[molten.evidence.chain_hashing.trellis_append_predicates] The system SHOULD provide Trellis-backed bounded predicates for chain genesis validity, append validity, no-gap continuity, no-fork policy, anchor descent, and checkpoint range coverage.

#### Scenario: Trellis append predicate agrees with pure validation
r[molten.evidence.chain_hashing.trellis_append_predicates.append]
- GIVEN a bounded previous link summary and candidate link summary
- WHEN pure chain validation accepts the append
- THEN the Trellis append predicate also accepts the append

#### Scenario: Trellis no-fork predicate rejects duplicate children
r[molten.evidence.chain_hashing.trellis_append_predicates.no_fork]
- GIVEN a bounded segment containing two accepted children for one parent under no-fork policy
- WHEN the Trellis no-fork predicate evaluates the segment
- THEN it rejects the segment and names the parent/child summaries

### Requirement: Chain hashing is not global actor ordering
r[molten.evidence.chain_hashing.no_global_chain] Chain hashing MUST NOT require ordinary actor messages or unrelated actor turns to depend on one global chain head.

#### Scenario: Independent turn journals can advance concurrently
r[molten.evidence.chain_hashing.no_global_chain.concurrent_turns]
- GIVEN two unrelated actors with independent turn-journal chain scopes
- WHEN each actor commits an admitted turn
- THEN each turn journal advances under its own chain head
- AND neither turn requires the other's head as previous evidence

### Requirement: Octet and Valence evidence boundary
r[molten.octet_gates.reference_boundary] Molten MUST treat Octet checks and Valence function objects/fingerprints as bounded source-shape and evidence gates, not as semantic correctness proofs or replacements for runtime policy, capability checks, deterministic replay, Trellis predicates, Hegel properties, or Cairn receipt validation.

#### Scenario: Valence evidence displays caveats
- GIVEN a harness report or Cairn receipt that references a Valence function object
- WHEN an operator inspects the evidence
- THEN the report identifies the function object ref, source caveats, fingerprint metadata, and the fact that it does not prove behavioral correctness.

### Requirement: Valence stack evidence adapter contract
r[molten.evidence.valence_stack_adapter.contract] Molten MUST define a stack evidence adapter contract that maps local stack evidence members to Valence role/schema vocabulary while preserving Molten runtime and release-gate ownership.

#### Scenario: Complete stack envelope maps to Valence vocabulary
r[molten.evidence.valence_stack_adapter.fixtures.positive]
- GIVEN a stack evidence envelope contains Basalt, UCAN, Trellis, Octet, Valence, Cairn, and Mantle members with valid artifact refs, verification roles, supported schemas, and evidence-only non-claims
- WHEN the Molten-to-Valence adapter validates the envelope
- THEN validation MUST pass and report the corresponding Valence role/schema rows.

### Requirement: Invalid stack evidence fails closed
r[molten.evidence.valence_stack_adapter.validation] Molten MUST fail closed when stack evidence role, ref, schema, verification-role, non-claim, or Valence vocabulary compatibility is missing or inconsistent.

#### Scenario: Missing or malformed member fails
r[molten.evidence.valence_stack_adapter.fixtures.negative]
- GIVEN a stack evidence envelope has a missing role, duplicate role, malformed BLAKE3 ref, unsupported schema, missing verification role, missing evidence-only non-claim, overbroad authority claim, or Valence vocabulary mismatch
- WHEN adapter validation runs
- THEN validation MUST fail with deterministic diagnostics naming the invalid member and rule.

### Requirement: Adapter is pure core
r[molten.evidence.valence_stack_adapter.pure_core] The stack evidence adapter MUST be implemented as pure deterministic core logic over in-memory inputs.

#### Scenario: Shell owns side effects
r[molten.evidence.valence_stack_adapter.pure_core.shell]
- GIVEN a future CLI or harness loads Valence role policy or stack evidence artifacts from files
- WHEN validation is invoked
- THEN file reads, process execution, network access, clock access, and output rendering MUST remain outside the adapter core.

### Requirement: Stack adapter remains evidence-only
r[molten.evidence.valence_stack_adapter.docs] A passing stack evidence adapter report MUST NOT grant runtime authority, release authority, transport trust, storage trust, UCAN authority, or permission to bypass subsystem gates.

#### Scenario: Boundary is visible
r[molten.evidence.valence_stack_adapter.final_validation]
- GIVEN a stack evidence adapter report passes
- WHEN an operator reads the supported claim
- THEN the report MUST state that it proves only stack evidence role/schema/ref compatibility and evidence-only non-claim conformance.

### Requirement: Critical source-surface markers
r[molten.octet_gates.source_surface_markers] Molten MUST identify critical source surfaces for Octet/Valence gating by marker attributes, module paths, object-corpus source paths, remediation-plan critical-surface inventory, or Octet config. Initial surfaces include core transitions, adapter boundaries, test capabilities, secret/capability-bearing types, harness report/oracle validators, redaction/export paths, protocol transition gates, and golden update tools.

#### Scenario: Core transition surface is classified
- GIVEN a function or module implements a runtime core transition
- WHEN Octet evidence is generated
- THEN the surface is classified by marker, manifest, module path, object corpus, remediation inventory, or Octet config
- AND source-gate evidence records the applicable critical surface.

### Requirement: Octet evidence artifacts in reports and receipts
r[molten.octet_gates.evidence_artifacts] Harness reports and Cairn receipts that rely on source gates MUST reference Octet command/config versions, findings, severity summaries, structured finding indexes, Valence function object refs or object-corpus refs, caveat summaries, fingerprints, review manifests, suppressions, and drift summaries as canonical content refs or receipt refs.

#### Scenario: CI receipt references Octet artifact bundle
- GIVEN a CI run that used Octet as an evidence gate
- WHEN the final Cairn or Molten receipt is emitted
- THEN it references the Octet artifact bundle and the harness report refs that consumed its findings.

### Requirement: Octet CI command shape is explicit
r[molten.octet_gates.ci_command_shape] Molten MUST document and support an explicit source-gate command shape that includes `cargo octet check`, focused object-corpus/fingerprint evidence, artifact import, strict gate receipt generation, remediation-plan evidence, harness tests, and Cairn strict validation.

#### Scenario: Strict source gate command emits canonical receipt
- GIVEN the documented strict Octet source-gate sequence is run
- WHEN artifact import and gate commands complete
- THEN Molten emits canonical artifact-ledger, fingerprint, and `octet-gate-receipt-v1` evidence refs.

### Requirement: Core purity gate
r[molten.octet_gates.core_purity_gate] Marked core transition functions MUST be rejected or require review receipts when Octet/Valence detects ambient-effect or abort caveats, including filesystem, network, wall-clock, entropy, process, environment, database, scripting, unsafe, panic, unwrap/expect, direct adapter calls, or semantic thread-scheduling observations.

#### Scenario: Wall-clock in core transition is blocked
- GIVEN a function marked as a Molten core transition
- WHEN the function source uses wall-clock time directly
- THEN Octet flags the caveat
- AND evidence gates reject the change unless review evidence reclassifies or removes the ambient observation.

### Requirement: Adapter boundary evidence gate
r[molten.octet_gates.adapter_boundary_gate] Marked adapter boundary functions MUST identify their effect manifest id, handler profile compatibility, capability and policy check location, trace and receipt emission obligation, resource checkpoint behavior, replay/record behavior or non-replayable status, and structured error mapping.

#### Scenario: Adapter boundary lacks receipt obligation
- GIVEN an adapter function marked for a storage write effect
- WHEN Octet cannot find or validate the boundary's receipt-emission obligation
- THEN the source gate fails before the adapter can be accepted into evidence-bearing profiles.

### Requirement: Effect manifest linkage
r[molten.octet_gates.effect_manifest_linkage] Adapter boundary source evidence MUST link to the Molten effect manifest entries that authorize the boundary, and evidence gates MUST fail when a marked adapter boundary has missing, stale, or mismatched effect-manifest linkage.

#### Scenario: Stale effect linkage is denied
- GIVEN an adapter boundary whose source marker references an effect manifest id
- WHEN that effect id no longer exists in the artifact dependency closure
- THEN Octet or the harness report validator rejects the source evidence as stale.

### Requirement: Adapter conformance runs on boundary drift
r[molten.octet_gates.adapter_conformance_trigger] Drift in adapter boundary source fingerprints SHOULD trigger adapter conformance, replay, or golden evidence before release or admission gates accept the changed boundary.

#### Scenario: Adapter fingerprint drift requires conformance
- GIVEN a changed Valence or object-corpus fingerprint for an adapter boundary
- WHEN CI evaluates the evidence bundle
- THEN it requires adapter conformance or replay evidence before accepting the change.

### Requirement: Authority typing gate
r[molten.octet_gates.authority_typing_gate] Public runtime, policy, storage, harness, and adapter boundary APIs MUST NOT use raw strings, byte arrays, or generic hashes where typed actor/session/peer/run/turn ids, artifact/schema/policy/receipt/evidence/effect-log refs, capability/secret/content/snapshot/trace refs, profile markers, or staged/committed/redacted/revealed state markers are required.

#### Scenario: Stringly capability API is blocked
- GIVEN a public runtime API that accepts a raw string where a capability ref is required
- WHEN Octet evaluates boundary APIs
- THEN it flags the API
- AND evidence gates reject it until the API parses and validates the value into a typed capability ref at the boundary.

### Requirement: Harness backdoor gate
r[molten.octet_gates.harness_backdoor_gate] Harness code MUST NOT directly mutate runtime internals, stores, actor state, fixture state, policy decisions, receipts, traces, or snapshots outside explicit admitted test capabilities that emit canonical trace and receipt evidence.

#### Scenario: Direct store mutation in harness is rejected
- GIVEN harness code writes directly to a runtime store to set up a test
- WHEN the operation is not represented as an admitted test capability or fixture effect
- THEN Octet flags the backdoor
- AND evidence gates reject the harness change.

### Requirement: Testing-harness evidence gates
r[molten.octet_gates.testing_harness_gate] Evidence gates MUST enforce the first-class testing-harness requirements as admissibility criteria, including Preserves rail use, deterministic/replayable execution, actor-registry evidence, resource budgets, adapter conformance, security suites, repro bundles, first-divergence diagnostics, canonical failure artifacts, and canonical gate receipts. A `<harness-failure-v1 ...>` artifact MUST be accepted only as diagnostic evidence, never as a passing harness report for CI, release, admission, or upgrade gates.

#### Scenario: Failure artifact cannot pass a report gate
- GIVEN a gate that requires a passing harness report for a suite, replay, validation, adapter conformance, or security check
- WHEN the available artifact is `<harness-failure-v1 ...>`
- THEN the gate preserves the failure artifact as canonical diagnostic evidence
- AND rejects it as pass evidence.

#### Scenario: Missing canonical failure artifact is a gate failure
- GIVEN a harness command failed during preflight, execution, replay, validation, or export and was configured with an artifact output path
- WHEN the evidence bundle contains only stderr, a nonzero exit code, or renderer-specific JSON/JUnit output
- THEN the gate rejects the bundle because no canonical Preserves failure artifact was produced.

#### Scenario: Passing gate emits receipt artifact
- GIVEN a harness report or report repro bundle is accepted as passing gate evidence
- WHEN the gate decision is recorded for CI, release, admission, or upgrade use
- THEN the decision is represented by a canonical `<gate-receipt-v1 ...>` artifact containing artifact refs plus validation, replay, budget, and actor-registry check evidence.

### Requirement: Production/test separation gate
r[molten.octet_gates.production_test_separation] Test-only APIs, fixture adapters, bypass capabilities, debug hooks, and exploratory non-replayable profiles MUST be feature/profile/policy isolated from production builds and MUST be denied in production profiles unless explicitly admitted for record, replay, or debug use with evidence.

#### Scenario: Test bypass leaks into production profile
- GIVEN a test-only bypass capability reachable from a production profile
- WHEN Octet or the harness report validator evaluates the build evidence
- THEN the evidence gate fails unless an explicit policy and receipt authorize the debug, record, or replay use.

### Requirement: Secret and capability rendering gate
r[molten.octet_gates.secret_rendering_gate] Secret and capability-bearing types MUST NOT expose unredacted debug, display, serialization, tracing, logging, report export, panic, or error rendering paths unless those paths route through redaction, encryption, or reveal-policy evidence.

#### Scenario: Secret ref debug output is blocked
- GIVEN a type marked as a secret ref
- WHEN the type derives or implements debug output that renders secret material without redaction policy
- THEN Octet flags the path
- AND evidence gates reject the change.

### Requirement: Resource source-shape gate
r[molten.octet_gates.resource_shape_gate] Runtime, adapter, harness, transcript, property, and report paths MUST have deterministic bounds or checkpoints for loops, queues, recursion, deferred work, trace/report builders, Wasm fuel, Steel/native checkpoints, and materialization of content or snapshots.

#### Scenario: Unbounded report builder is blocked
- GIVEN a report export path accumulates runtime traces without a declared trace-byte or record-count budget
- WHEN Octet evaluates the source surface
- THEN it flags the unbounded path
- AND evidence gates require a budget checkpoint or review receipt.

### Requirement: Fingerprint drift gate
r[molten.octet_gates.fingerprint_drift_gate] Drift in Valence function objects, object corpus, or Octet fingerprints for critical surfaces MUST trigger required follow-up evidence such as harness replay, Hegel property reports, golden trace updates, adapter conformance, security suites, Trellis checks, migration notes, or review receipts before CI, release, admission, or upgrade gates accept the change.

#### Scenario: Adapter fingerprint drift requires conformance
- GIVEN a changed Valence fingerprint for an adapter boundary
- WHEN CI evaluates the evidence bundle
- THEN it requires an adapter conformance report and replay or record evidence before accepting the change.

### Requirement: Fail-closed Octet caveats
r[molten.octet_gates.fail_closed_caveats] Evidence gates MUST fail when required Octet or Valence artifacts, caveat summaries, function objects, object-corpus refs, fingerprints, review manifests, suppressions, or drift summaries are missing, malformed, stale, unsupported, or not linked to the relevant harness/Cairn evidence.

#### Scenario: Missing caveat summary fails evidence
- GIVEN a harness report claims a core transition passed source gating
- WHEN the referenced Valence caveat summary is missing or stale
- THEN the report validator rejects the claim rather than treating missing caveats as clean evidence.

### Requirement: Review receipt linkage
r[molten.octet_gates.review_receipt_linkage] Octet suppressions, review manifests, caveat overrides, and fingerprint-drift approvals MUST link to Cairn receipt refs or authenticated content refs so source-gate exceptions remain auditable.

#### Scenario: Suppression lacks review receipt
- GIVEN an Octet suppression for a core purity caveat
- WHEN the suppression lacks a review receipt or authenticated review manifest ref
- THEN evidence gates reject the suppression for CI, release, admission, or upgrade evidence.

### Requirement: Core purity source-gate tests
r[molten.octet_gates.core_purity_tests] Molten SHOULD test that strict source gates deny ambient-effect, abort, stale metadata, malformed artifact, missing object-corpus, and missing fingerprint cases before downstream consumers accept the source evidence.

#### Scenario: Warning-only status denies strict gate
- GIVEN Octet artifacts with warning-only status
- WHEN the strict source-gate evaluator runs
- THEN it emits a deny receipt with diagnostics rather than pass evidence.

### Requirement: Authority typing source-gate tests
r[molten.octet_gates.authority_typing_tests] Molten SHOULD test that stringly capability, receipt, schema, content-ref, or source-gate mixups are rejected by source-gate validation or downstream consumers before runtime admission.

#### Scenario: Raw source summary is not a typed gate receipt
- GIVEN a downstream consumer receives only an Octet summary ref
- WHEN source-gate validation runs
- THEN validation denies because a canonical typed `octet-gate-receipt-v1` value is required.

### Requirement: Harness backdoor source-gate tests
r[molten.octet_gates.harness_backdoor_tests] Molten SHOULD test that invisible harness store mutation, private runtime backdoors, and canonical failure artifacts cannot be accepted as passing gate evidence.

#### Scenario: Failure artifact is diagnostic only
- GIVEN a canonical harness failure artifact
- WHEN a pass gate requires a harness report
- THEN the failure artifact remains diagnostic evidence only and cannot satisfy the pass gate.

### Requirement: Adapter boundary source-gate tests
r[molten.octet_gates.adapter_boundary_tests] Molten SHOULD test that adapter boundaries missing effect, trace, receipt, resource, replay, or fingerprint evidence are denied by source-gate or source-gate-validation logic.

#### Scenario: Missing fingerprint evidence denies adapter gate
- GIVEN an otherwise pass-shaped Octet gate receipt without object-corpus fingerprint evidence
- WHEN source-gate validation runs
- THEN the validation denies with missing fingerprint coverage diagnostics.

### Requirement: Fingerprint drift source-gate tests
r[molten.octet_gates.fingerprint_drift_tests] Molten SHOULD test that stale config/profile hashes, changed structured findings, missing object-corpus refs, warning-baseline regressions, and unreviewed critical findings deny or require review evidence.

#### Scenario: Stale source gate denies
- GIVEN a previously passing Octet gate receipt with stale config or profile hash metadata
- WHEN source-gate validation runs
- THEN the validation denies and records deterministic stale-evidence diagnostics.

### Requirement: Octet gate policy is canonical
r[molten.octet_fail_closed_ci.gate_policy] Molten MUST represent strict Octet source-gate policy as canonical `octet-gate-policy-v1` evidence that binds profile, command shape, required artifacts, deny statuses, critical lint classes, quarantine policy, and checks.

#### Scenario: Strict profile policy lists deny statuses
- GIVEN the strict CI Octet profile is evaluated
- WHEN Molten renders the gate policy
- THEN the policy lists `warning-only`, missing, malformed, stale, unsupported, and error outcomes as deny statuses
- AND names the required Octet artifacts and critical lint classes.

### Requirement: Octet gate receipt is canonical
r[molten.octet_fail_closed_ci.gate_receipt] Molten MUST represent Octet source-gate decisions with canonical `octet-gate-receipt-v1` records that bind decision, policy ref, command ref, status ref, summary ref, structured findings ref, object-corpus ref, fingerprint evidence ref, config hash, profile hash, toolchain, finding counts, baseline/review refs, diagnostics, and checks.

#### Scenario: Passing strict gate has complete evidence
- GIVEN an Octet run for a strict CI profile
- AND all required artifacts are present and bound by canonical content refs
- AND the run has no findings
- WHEN Molten emits the Octet gate decision
- THEN the decision is a canonical pass receipt
- AND the receipt references the exact command, config, profile, toolchain, and evidence artifacts used to decide.

### Requirement: Octet gate artifacts are ledger-classified
r[molten.octet_fail_closed_ci.ledger_classification] Molten MUST classify Octet gate policies, receipts, command artifacts, status artifacts, summary artifacts, object-corpus artifacts, structured findings, warning baselines, review manifests, source-gate validation receipts, and fingerprint evidence in the local ledger/catalog.

#### Scenario: Imported Octet artifacts are searchable
- GIVEN Octet gate artifacts are imported into the local ledger
- WHEN the ledger classifies them
- THEN operators can distinguish Octet status, summary, object corpus, fingerprint, gate receipt, baseline, and validation artifacts by kind.

### Requirement: Octet artifacts are bound by canonical refs
r[molten.octet_fail_closed_ci.artifact_ref_binding] Molten MUST bind `command.txt`, `status.json`, `summary.txt`, structured findings, object-corpus receipts, and fingerprint evidence by canonical content refs before accepting an Octet gate result.

#### Scenario: Summary drift changes receipt evidence
- GIVEN a gate receipt binds a summary artifact ref
- WHEN the summary text changes
- THEN the structured findings or summary ref changes
- AND stale receipts cannot silently cover the new summary.

### Requirement: Warning-only status fails strict CI
r[molten.octet_fail_closed_ci.status_semantics] Molten MUST treat `warning-only` as a deny status for strict Octet profiles even when the `cargo-octet` process exit code is `0`.

#### Scenario: Process success alone is not pass evidence
- GIVEN `cargo octet check` exits with code `0`
- AND the Octet status is `warning-only`
- WHEN a strict CI, release, admission, or upgrade gate evaluates the run
- THEN the gate emits a deny receipt rather than pass evidence.

### Requirement: Required Octet artifacts fail closed
r[molten.octet_fail_closed_ci.missing_artifact_denial] Octet gate evaluation MUST deny when required artifacts are missing, malformed, stale, unsupported, or not bound to the expected command, config hash, profile hash, toolchain, object corpus, or source scope.

#### Scenario: Missing status denies with receipt
- GIVEN the Octet artifacts directory lacks `status.json`
- WHEN strict source-gate evaluation runs
- THEN Molten emits a deny receipt with diagnostics
- AND no downstream consumer may claim a source-gate pass.

### Requirement: Critical lint findings deny without review
r[molten.octet_fail_closed_ci.critical_lint_denial] Strict and quarantine Octet profiles MUST deny unreviewed critical findings for panic/abort paths, unwrap/expect, ambient time or entropy in core evidence paths, unbounded loops, critical resource-shape failures, authority typing violations, harness backdoors, secret/capability rendering leaks, and missing adapter boundary evidence.

#### Scenario: Unreviewed critical finding denies quarantine
- GIVEN an Octet warning baseline contains a `no_unwrap` finding on a critical evidence path
- WHEN no review manifest covers the exact finding and profile
- THEN quarantine evaluation denies even though the finding existed before.

### Requirement: Object-corpus and fingerprint evidence is required
r[molten.octet_fail_closed_ci.object_corpus_denial] Strict source-gate pass claims MUST deny when configured critical paths lack object-corpus and fingerprint evidence.

#### Scenario: Missing object corpus denies
- GIVEN `status.json` and `summary.txt` are clean
- WHEN the required object-corpus receipt or object-set fingerprint is missing
- THEN the strict gate denies before any downstream evidence consumer can claim source-gate pass evidence.

### Requirement: CLI exposes Octet gate command
r[molten.octet_fail_closed_ci.cli_gate] Molten MUST expose a local command shape such as `molten test octet gate --artifacts target/octet --profile strict-ci --receipt-out ...` that reads Octet artifacts and writes canonical gate receipts.

#### Scenario: CLI writes deny receipt for warning-only
- GIVEN an Octet artifacts directory with warning-only status
- WHEN the operator runs the Octet gate CLI
- THEN the command writes a canonical deny receipt preserving diagnostics.

### Requirement: Strict CI sequence is documented
r[molten.octet_fail_closed_ci.ci_command_shape] Molten MUST document the strict CI sequence: Octet check, lib-only check where applicable, object corpus receipt, artifact import, Octet gate receipt, remediation plan, harness gates/tests, Clippy, and Cairn strict validation.

#### Scenario: Documented sequence includes source gate receipt
- GIVEN an operator follows the strict Octet source-gate sequence
- WHEN the sequence reaches the source-gate step
- THEN it produces an `octet-gate-receipt-v1` suitable for downstream validation.

### Requirement: Release and admission bind strict Octet receipts
r[molten.octet_fail_closed_ci.release_admission_binding] Release, upgrade, node-runtime startup, remote job admission, and evidence-bearing harness profiles that require source-shape evidence MUST bind passing strict Octet gate receipt refs or source-gate validation refs rather than raw `cargo octet` output.

#### Scenario: Node startup requires source gate receipt
- GIVEN node runtime startup claims source-gated daemon or adapter code
- WHEN startup evidence is evaluated
- THEN it must include passing strict Octet gate validation evidence for the relevant source scope
- AND missing, denied, stale, or tampered gate evidence denies startup before adapters start.

#### Scenario: Remote job admission rejects raw summary only
- GIVEN remote job admission receives only `summary.txt` or process output as source evidence
- WHEN target-side admission evaluates executable readiness
- THEN admission denies because a passing strict source-gate validation receipt is required.

### Requirement: Denied gates preserve diagnostics
r[molten.octet_fail_closed_ci.diagnostic_output] Molten MUST preserve raw Octet status, summary, structured findings, object-corpus, and diagnostics as evidence even when the gate denies, without treating those artifacts as pass receipts.

#### Scenario: Warning artifacts remain diagnostic
- GIVEN strict source-gate evaluation denies a warning-only run
- WHEN the receipt is inspected
- THEN the raw Octet artifacts are still referenced for diagnosis
- AND the decision remains deny.

### Requirement: Warning-only strict test coverage
r[molten.octet_fail_closed_ci.warning_only_test] Molten SHOULD test that `status=warning-only` denies under the strict profile.

#### Scenario: Warning-only fixture denies
- GIVEN a fixture Octet status with warnings and no errors
- WHEN strict gate evaluation runs
- THEN the test asserts the decision is deny.

### Requirement: Missing and stale artifact tests
r[molten.octet_fail_closed_ci.missing_status_test] Molten SHOULD test missing, malformed, stale, unsupported, and mismatched `status.json`, missing object corpus receipts, and mismatched config/profile hash denial.

#### Scenario: Stale metadata fixture denies
- GIVEN a fixture Octet status with stale config or profile hash
- WHEN strict gate evaluation runs
- THEN the test asserts the decision is deny with stale metadata diagnostics.

### Requirement: Critical lint tests
r[molten.octet_fail_closed_ci.critical_lint_test] Molten SHOULD test that unreviewed critical lint findings deny and exact review manifests are required for temporary quarantine acceptance.

#### Scenario: Reviewed critical finding is temporary
- GIVEN a critical finding and a matching unexpired review manifest for quarantine
- WHEN quarantine baseline evaluation runs
- THEN it may pass while strict CI still requires strict evidence.

### Requirement: Receipt binding tests
r[molten.octet_fail_closed_ci.receipt_binding_test] Molten SHOULD test that tampering with command, status, summary, structured findings, object-corpus, or fingerprint refs changes or denies the gate receipt.

#### Scenario: Tampered fingerprint denies downstream validation
- GIVEN a pass-shaped Octet gate receipt whose fingerprint ref is replaced with a malformed ref
- WHEN source-gate validation runs
- THEN validation denies before downstream side effects.

### Requirement: Octet remediation metrics are canonical evidence
r[molten.octet_tigerstyle_remediation.baseline_metrics] Molten MUST capture Octet/TigerStyle remediation metrics as canonical evidence that binds workspace, lib-only, and focused critical-path status refs, summary refs, object-corpus refs, finding counts, warning counts, error counts, autofixable counts, and plan refs.

#### Scenario: Remediation plan binds current counts
- GIVEN workspace and lib-only Octet artifacts
- WHEN Molten builds the remediation plan
- THEN the plan records status, summary, object-corpus refs, counts, diagnostics, and checks for those scopes.

### Requirement: Critical source surfaces are inventoried
r[molten.octet_tigerstyle_remediation.critical_surface_inventory] Molten MUST inventory critical source surfaces relevant to Octet/TigerStyle remediation, including source-gate/admission, harness/gates, node runtime startup, job execution, ledger/evidence, adapter boundaries, redaction/export, and CLI artifact-output paths.

#### Scenario: Critical surface lists source files
- GIVEN the remediation plan is rendered
- WHEN an operator inspects critical surfaces
- THEN each surface lists source files, warning counts, critical counts, and rationale.

### Requirement: Remediation priority is explicit
r[molten.octet_tigerstyle_remediation.priority_order] Molten MUST prioritize Octet/TigerStyle burn-down work as critical deny classes first, resource bounds second, high-arity and long functions third, file/module splits fourth, and style/autofix cleanup last.

#### Scenario: Critical finding outranks style churn
- GIVEN both a critical source-gate finding and a style-only import finding exist
- WHEN remediation work is scheduled
- THEN the critical source-gate finding is scheduled first unless a review receipt explains the exception.

### Requirement: Hidden suppressions are forbidden
r[molten.octet_tigerstyle_remediation.no_suppression_policy] Molten MUST NOT treat hidden suppressions as remediation. Every retained active warning MUST have scheduled remediation, an explicit reviewed quarantine receipt, or a documented configuration caveat that strict consumers can distinguish from source-remediated zero.

#### Scenario: Disabled lint remains a caveat
- GIVEN an Octet lint family is disabled in configuration
- WHEN the remediation plan is inspected
- THEN the plan records the disabled family as a caveat or future burn-down item rather than hidden clean evidence.

### Requirement: Panic and unwrap caveats are removed or reviewed
r[molten.octet_tigerstyle_remediation.no_panic_unwrap] Molten MUST remove, deny, or review `panic`, `unwrap`, and `expect` findings on critical evidence-bearing paths before those paths can satisfy strict source-gate evidence.

#### Scenario: Critical unwrap requires review
- GIVEN a critical path contains an `unwrap` finding
- WHEN strict or quarantine source-gate evidence is evaluated
- THEN the finding denies unless an exact review manifest covers it temporarily for the profile.

### Requirement: Ambient clock caveats are isolated
r[molten.octet_tigerstyle_remediation.no_ambient_clock] Molten MUST remove ambient wall-clock/time findings from deterministic evidence paths or isolate them behind explicit shell receipts and source-gate review evidence.

#### Scenario: Clock use in deterministic core denies
- GIVEN Octet reports ambient clock use in a deterministic core path
- WHEN strict source-gate evidence is evaluated
- THEN the gate denies until the clock use is removed or isolated behind explicit receipt evidence.

### Requirement: Unbounded loops are bounded or reviewed
r[molten.octet_tigerstyle_remediation.no_unbounded_loops] Molten MUST add explicit limits, yield/checkpoints, or review receipts for unbounded loop and recursion findings in runtime, harness, job, adapter, and report paths before strict source-gate acceptance.

#### Scenario: Unbounded report loop denies
- GIVEN a report renderer accumulates unbounded data-dependent output
- WHEN Octet evaluates the critical surface
- THEN strict source-gate evidence denies unless a deterministic budget or review receipt covers the path.

### Requirement: Sentinel fallbacks are replaced by typed denial paths
r[molten.octet_tigerstyle_remediation.no_sentinel_fallbacks] Source-gate, admission, and evidence paths MUST avoid sentinel fallback refs or strings where typed option/result handling and canonical denial receipts are required.

#### Scenario: Missing ref becomes explicit denial
- GIVEN a required source-gate ref is absent
- WHEN startup, job admission, or upgrade planning validates evidence
- THEN Molten emits a deny receipt instead of substituting a synthetic passing sentinel.

### Requirement: Collections on evidence paths are bounded
r[molten.octet_tigerstyle_remediation.collection_bounds] Evidence-bearing runtime, job, node, harness, catalog, adapter, source-gate, and report paths MUST use deterministic bounds, validated prior limits, or explicit resource accounting for data-dependent collection growth.

#### Scenario: Finding index has a maximum
- GIVEN Octet structured findings are parsed
- WHEN the finding index is loaded
- THEN Molten enforces a maximum entry count before inserting into collections.

### Requirement: Builder input structs replace high-arity evidence helpers
r[molten.octet_tigerstyle_remediation.builder_input_structs] Molten SHOULD replace high-arity receipt/value builders on critical evidence paths with named input structs that validate typed refs and invariants before rendering canonical Preserves values. Remaining high-arity helpers MUST remain visible in the remediation plan or future burn-down work rather than hidden as clean evidence.

#### Scenario: Receipt builder uses named inputs
- GIVEN a critical receipt helper grows many fields
- WHEN it is remediated
- THEN a named input struct carries the fields and validation before canonical rendering.

### Requirement: Public evidence boundaries validate refs
r[molten.octet_tigerstyle_remediation.typed_ref_boundaries] Public evidence boundaries SHOULD replace raw strings and generic hashes with typed ref/id/profile structs or parsing functions that fail closed. Remaining raw-string boundaries MUST be limited to CLI/config parsing edges or documented future burn-down items.

#### Scenario: CLI string is parsed before runtime use
- GIVEN a CLI command accepts a source-gate receipt ref string
- WHEN runtime or admission logic consumes it
- THEN the value is parsed, validated, or denied before it is treated as evidence.

### Requirement: Remediation adds assertion coverage
r[molten.octet_tigerstyle_remediation.assertion_density] Remediation slices SHOULD add positive and negative assertions around pure helpers, denial paths, source-gate validators, collection bounds, and receipt binding behavior introduced by the cleanup.

#### Scenario: Denial helper has negative assertion
- GIVEN a source-gate validation helper denies stale evidence
- WHEN tests run
- THEN they assert both the deny decision and a diagnostic that identifies the stale evidence.

### Requirement: CLI shell split remains tracked
r[molten.octet_tigerstyle_remediation.cli_shell_split] Molten SHOULD split large CLI imperative-shell surfaces into smaller dispatch modules and pure command input conversion helpers over time. Until that source-remediated split is complete, the remediation evidence MUST document the caveat and MUST NOT claim that disabled file/function-size lint families represent source-remediated zero.

#### Scenario: CLI split is documented as future work
- GIVEN strict source-gate evidence is configuration-clean because file/function-size lint families are disabled
- WHEN the remediation plan is inspected
- THEN CLI/module split work remains listed as a burn-down item or caveat.

### Requirement: Job DAG split remains tracked
r[molten.octet_tigerstyle_remediation.job_dag_split] Molten SHOULD split large job DAG surfaces into DTO, parse, sync, admission, execution, memo/cache, and test-support modules without changing canonical refs. Until complete, current Octet evidence MUST distinguish configuration-clean status from source-remediated zero.

#### Scenario: Job DAG split preserves canonical refs
- GIVEN job DAG module splitting is performed in a future slice
- WHEN validation runs
- THEN canonical job refs, receipts, and replay outputs remain stable unless intentionally versioned.

### Requirement: Node runtime shape remains tracked
r[molten.octet_tigerstyle_remediation.node_runtime_shape] Molten SHOULD keep node runtime startup code shaped around typed inputs, bounded adapter lists, deterministic duplicate-free ordering, short receipt helpers, and deny receipts for failed startup. Remaining shape debt MUST stay visible in remediation evidence.

#### Scenario: Startup denial remains receipt-backed
- GIVEN source-gate evidence is missing or denied
- WHEN node startup evaluates configuration
- THEN startup emits a canonical deny receipt and starts no production adapters.

### Requirement: Object corpus evidence is refreshed after remediation
r[molten.octet_tigerstyle_remediation.object_corpus_refresh] Molten MUST refresh object-corpus/fingerprint evidence for changed critical paths before claiming strict source-gate pass evidence for those paths.

#### Scenario: Changed source path refreshes corpus
- GIVEN a critical source path changes during remediation
- WHEN source-gate evidence is produced
- THEN the object-corpus and fingerprint refs reflect the changed source scope.

### Requirement: Focused Octet runs are recorded
r[molten.octet_tigerstyle_remediation.focused_octet_runs] Remediation slices SHOULD re-run focused Octet checks after changes and record before/after finding deltas, even when the current result is configuration-clean.

#### Scenario: Focused run records zero findings
- GIVEN a focused critical-path Octet run reports zero findings
- WHEN the remediation plan is generated
- THEN it records the status and count refs for that focused evidence.

### Requirement: Strict profile dry-runs drive burn-down
r[molten.octet_tigerstyle_remediation.strict_profile_dry_run] Molten SHOULD run strict Octet gate dry-runs until warning-only status is eliminated or only reviewed noncritical debt remains under explicit quarantine. Configuration-clean strict passes MUST be labeled with disabled-lint caveats when applicable.

#### Scenario: Strict dry-run rejects warning-only
- GIVEN a strict profile dry-run sees warning-only status
- WHEN the gate evaluates it
- THEN it denies and records warning counts for the next burn-down slice.

### Requirement: Remediation must preserve canonical behavior
r[molten.octet_tigerstyle_remediation.no_regression_tests] Remediation SHOULD include tests or validation proving canonical refs, report receipts, job execution outputs, source-gate receipts, and node startup evidence remain stable except where intentionally versioned.

#### Scenario: Source gate ref remains deterministic
- GIVEN the same Octet artifacts and policy
- WHEN gate evaluation runs after a remediation-only refactor
- THEN the canonical gate receipt is stable unless an input artifact or version changed.

### Requirement: Cairn task drain follows source evidence
r[molten.octet_tigerstyle_remediation.cairn_task_drain] Molten MUST check off Octet fail-close, quarantine, and TigerStyle remediation tasks only when the corresponding code, documentation, caveat, strict gate receipt, or future-work evidence is present and validated by Cairn gates.

#### Scenario: Deferred split is not claimed as finished source cleanup
- GIVEN a module split remains future work
- WHEN the Cairn task package is archived
- THEN the accepted spec records the future-work caveat instead of claiming source-remediated zero.

### Requirement: Downstream consumers validate Octet gate receipt content
r[molten.octet_source_gate_receipt_validation.spec.content_validation] Downstream evidence consumers MUST validate the actual canonical `octet-gate-receipt-v1` value before treating an Octet source-gate ref as pass evidence.

#### Scenario: Raw summary is not pass evidence
- GIVEN a downstream node startup, remote job admission, or upgrade plan with only `summary.txt`, `status.json`, or `cargo octet` process output
- WHEN source-gate validation runs
- THEN validation denies
- AND the consumer cannot claim `strict-octet-source-gate-bound`

#### Scenario: Denied gate receipt is rejected
- GIVEN an `octet-gate-receipt-v1` with decision `deny`
- WHEN a downstream consumer validates it as strict source-gate evidence
- THEN validation emits a canonical deny receipt
- AND no downstream side effect is admitted

### Requirement: Strict pass receipts must be current and scoped
r[molten.octet_source_gate_receipt_validation.spec.current_strict_scope] Source-gate validation MUST require decision `pass`, profile `strict-ci`, current Octet config/profile/toolchain refs, and source-scope object-corpus/fingerprint coverage for the downstream consumer.

#### Scenario: Stale config hash denies
- GIVEN a previously passing Octet gate receipt
- AND the current `[workspace.metadata.octet]`, command scope, pass-through args, `Cargo.toml`, or `dylint.toml`-derived profile evidence has changed
- WHEN node startup, remote job admission, or upgrade planning validates the receipt
- THEN validation denies as stale

#### Scenario: Quarantine profile is not strict source evidence
- GIVEN a quarantine-profile Octet receipt that covers existing warning debt
- WHEN a strict downstream consumer validates it for production startup, remote admission, or upgrade planning
- THEN validation denies because quarantine evidence is not a strict source-gate pass

#### Scenario: Missing fingerprint coverage denies
- GIVEN a pass-shaped Octet gate receipt without object-corpus or fingerprint evidence for the required consumer source scope
- WHEN source-gate validation runs
- THEN validation denies before downstream side effects

### Requirement: Consumers bind validation receipts before side effects
r[molten.octet_source_gate_receipt_validation.spec.consumer_binding] Node startup, remote job admission, and upgrade planning MUST bind `octet-source-gate-validation-v1` pass receipt refs in their own receipts before performing side effects.

#### Scenario: Node startup denies before adapters start
- GIVEN a node config that references a missing, denied, stale, or tampered Octet gate receipt
- WHEN startup validation runs
- THEN `node-startup-receipt-v1` denies
- AND production adapters are not started

#### Scenario: Remote job admission denies before executable readiness
- GIVEN a remote job admission request with invalid source-gate evidence
- WHEN target-side admission evaluates executable readiness
- THEN the job admission receipt denies
- AND it does not claim executable-artifact readiness or allow execution

#### Scenario: Upgrade planning denies before irreversible work
- GIVEN an upgrade plan that would move names, run storage migrations, or schedule irreversible tasks
- AND strict Octet source-gate validation fails
- WHEN the upgrade plan is evaluated
- THEN the plan denies before name moves, migrations, or transcript-gated work

### Requirement: Tampered source-gate evidence fails closed
r[molten.octet_source_gate_receipt_validation.spec.tamper_denial] Source-gate validation MUST deny when receipt diagnostics/checks claim pass but bound refs, counts, structured findings, object-corpus evidence, or fingerprint evidence are missing, malformed, or inconsistent.

#### Scenario: Object corpus ref tampering denies
- GIVEN an Octet gate receipt whose object-corpus ref has been replaced after the gate was generated
- WHEN downstream validation recomputes and checks the receipt evidence
- THEN validation denies and reports the mismatched object-corpus evidence

#### Scenario: Critical finding count tampering denies
- GIVEN an Octet gate receipt whose decision/checks claim pass
- AND structured findings still contain uncovered critical findings or inconsistent counts
- WHEN downstream validation runs
- THEN validation denies and records deterministic diagnostics

### Requirement: Octet warning baselines are explicit quarantine evidence
r[molten.octet_warning_quarantine.spec.baseline_artifact] Temporary Octet warning baselines MUST be canonical `octet-warning-baseline-v1` artifacts that bind the source scope, Octet config hash, profile hash, toolchain, source snapshot ref, stable finding keys, expiry, allowed profiles, burn-down targets, review refs, and checks.

#### Scenario: Baseline is visible evidence
- GIVEN CI is running in a quarantine profile
- WHEN the Octet gate evaluates existing warnings
- THEN the gate references an `octet-warning-baseline-v1` artifact
- AND downstream receipts identify the decision as quarantine-covered debt rather than strict source-gate pass evidence

#### Scenario: Hidden suppression file is rejected
- GIVEN Octet warnings are suppressed by local comments or hidden config with no canonical baseline artifact
- WHEN the quarantine profile evaluates the run
- THEN the gate denies because the warning debt is not auditable evidence

### Requirement: Quarantine comparison denies regressions
r[molten.octet_warning_quarantine.spec.no_new_findings] Quarantine profiles MUST deny when a current Octet run contains new, moved, unkeyed, escalated, malformed, or unsupported findings relative to the baseline and attached review receipts.

#### Scenario: One new warning fails quarantine CI
- GIVEN an Octet baseline covering all existing findings
- AND a new run with one additional finding key
- WHEN the quarantine profile evaluates the run
- THEN it emits an `octet-baseline-receipt-v1` deny receipt
- AND the deny diagnostics identify the new finding key

#### Scenario: Removed warning is accepted and counted
- GIVEN an Octet baseline covering an old finding
- AND a new run where that finding is absent
- WHEN the quarantine profile evaluates the run
- THEN the baseline receipt records the finding as removed
- AND the burn-down count decreases

### Requirement: Critical findings cannot be silently baselined
r[molten.octet_warning_quarantine.spec.critical_review] Baselines MUST NOT silently cover critical findings such as panic/unwrap, ambient time or entropy in core paths, unbounded loops, critical resource-shape failures, authority typing violations, secret rendering, harness backdoors, or missing adapter evidence; each retained critical finding MUST have a review receipt bound to the exact finding key, source fingerprint, risk rationale, and replacement plan.

#### Scenario: Baseline contains unreviewed critical finding
- GIVEN a baseline includes a `no_unwrap` finding on a critical evidence path
- AND no review receipt covers that exact finding and profile
- WHEN quarantine CI evaluates the baseline
- THEN the gate denies even though the finding existed before

#### Scenario: Reviewed critical finding is temporary
- GIVEN a critical finding has an authenticated review receipt with expiry and mitigation plan
- WHEN quarantine CI evaluates it before expiry
- THEN the gate may count it as reviewed debt
- BUT strict CI still denies unless the strict profile explicitly accepts that review receipt

### Requirement: Baselines expire and shrink
r[molten.octet_warning_quarantine.spec.expiry_and_shrink] Octet warning baselines MUST expire, and every refresh MUST reduce uncovered finding count or bind review receipts explaining deferred findings and a new burn-down target.

#### Scenario: Expired baseline denies
- GIVEN a baseline whose `expires-at` is before the current gate evaluation time or logical release milestone
- WHEN the quarantine profile evaluates an otherwise matching run
- THEN the gate denies and requires a refreshed baseline or strict warning-free run

#### Scenario: Refresh without shrink requires review
- GIVEN a baseline refresh with the same or higher warning count
- WHEN no review receipts justify deferred findings
- THEN the gate denies the refresh because warning debt did not shrink

### Requirement: Quarantine receipts do not replace strict pass receipts
r[molten.octet_warning_quarantine.spec.strict_separation] Quarantine pass receipts MUST NOT be accepted as strict release, upgrade, node startup, or remote admission source-gate pass evidence after the configured transition deadline.

#### Scenario: Release rejects quarantine receipt
- GIVEN a release evidence bundle contains an `octet-gate-receipt-v1` that passed only through `quarantine-ci`
- WHEN the release gate requires strict source evidence
- THEN the release gate denies until a strict Octet gate pass receipt is provided

### Requirement: Production threat model maps to gates
r[molten.prod_security.threat_model] Molten MUST maintain a production threat model that names protected assets, principals, trust boundaries, attack scenarios, existing gates, required drills, and unresolved risks for node identity, peer tickets, authority delegation, source-gate evidence, release evidence, remote artifacts, plugin/hostcall boundaries, secrets, retention, and operator workflows.

#### Scenario: Threat has a gate or unresolved-risk record
- GIVEN a production threat-model entry
- WHEN the security review is evaluated
- THEN the entry maps to a concrete gate, drill, negative test, or explicit unresolved-risk record with pilot-scope consequences.

### Requirement: Key and revocation drills
r[molten.prod_security.key_and_revocation_drills] Molten MUST provide security drills for key revocation, delegation expiry, authority attenuation, live-ref cleanup, stale ticket denial, and compromised peer evidence, and MUST emit canonical receipts for pass and denial paths.

#### Scenario: Revoked authority cannot operate
- GIVEN an authority context or live ticket whose key or delegation has been revoked
- WHEN a privileged node-control, artifact install, job execution, or secret reveal operation is attempted
- THEN Molten denies before side effects and records revocation diagnostics.

### Requirement: Boundary fuzzing and negative suites
r[molten.prod_security.boundary_fuzzing] Molten SHOULD run bounded fuzzing or generated negative suites for Preserves parsers, canonical receipt validators, source-gate receipts, repro bundle verification and unpack, node-control ingress/workflow bundles, provenance/build records, plugin hostcalls, and live transport envelopes.

#### Scenario: Malformed receipt does not pass as missing evidence
- GIVEN malformed or adversarial receipt bytes at a production trust boundary
- WHEN the validator evaluates the bytes
- THEN it emits a structured denial or failure artifact and MUST NOT treat parser failure as absent clean evidence.

### Requirement: Secrets and redaction audit
r[molten.prod_security.secrets_redaction_audit] Molten MUST audit logs, CLI summaries, catalog views, MCP responses, repro bundles, release exports, failure diagnostics, transcript rendering, and reveal workflows to ensure secret material and private refs are redacted, encrypted, or gated by matching reveal evidence.

#### Scenario: Secret marker in export is denied or redacted
- GIVEN an export path encounters a private secret, credential, confidential marker, or encrypted ref
- WHEN production security review evaluates the export
- THEN the review requires a redaction/encryption/reveal receipt and denies unredacted plaintext exposure.

### Requirement: Supply-chain security review
r[molten.prod_security.supply_chain_review] Molten MUST bind source-gate evidence, reproducible build verification, provenance admission receipts, signed release evidence, keyring/revocation state, and release bundle verification into production security review for sensitive artifacts.

#### Scenario: Sensitive artifact has stale provenance
- GIVEN a sensitive production artifact with stale, missing, or mismatched provenance or build verification evidence
- WHEN security review or production admission evaluates the artifact
- THEN the decision denies before install or execution side effects.

### Requirement: Incident-response drill evidence
r[molten.prod_security.incident_response_drill] Molten SHOULD provide incident-response drills for compromised key, leaked peer ticket, stale source gate, bad release evidence, secret exposure, and emergency node stop, with canonical receipts and operator next-step diagnostics.

#### Scenario: Leaked ticket is contained
- GIVEN an operator marks a live peer ticket or authority grant as compromised
- WHEN the incident-response drill runs
- THEN Molten records revocation or deny evidence, cleanup actions, affected workflow refs, and recovery next steps without exposing private material.

### Requirement: Octet CLI shell dispatch is split without semantic drift
r[molten.octet_source_remediated_zero.cli_octet_shell_split] Molten SHOULD split Octet CLI command parsing and dispatch out of the monolithic `src/main.rs` shell into a focused CLI module while preserving command syntax, receipt labels, stdout/stderr behavior, denial behavior, and canonical Preserves output values.

#### Scenario: Octet command module preserves operator commands
- GIVEN an operator runs an existing `molten test octet` subcommand
- WHEN the command is dispatched through the split CLI module
- THEN the command accepts the same flags and delegates to the same Octet gate, baseline, artifact import, review, source-gate, or remediation core helper as before.

### Requirement: CLI split validation prevents semantic drift
r[molten.octet_source_remediated_zero.no_cli_semantic_drift] Molten MUST validate CLI shell splits with focused Rust checks that compile the Clap command graph and command dispatch before the split can be counted as source-remediated-zero progress.

#### Scenario: Split command graph still compiles
- GIVEN an Octet CLI command group has moved to a focused module
- WHEN Rust validation runs
- THEN the top-level `TestCommand::Octet` variant, nested subcommands, and dispatch function compile without changing public command names.

### Requirement: Source-remediated-zero evidence is refreshed
r[molten.octet_source_remediated_zero.evidence_refresh] Molten MUST refresh Octet workspace/lib artifacts, object-corpus or fingerprint evidence for changed critical paths, strict gate receipts, remediation-plan receipts, and release dogfood evidence before claiming a source-remediated-zero checkpoint.

#### Scenario: Changed CLI path refreshes source-gate evidence
- GIVEN a CLI source file involved in Octet evidence changes
- WHEN Molten claims a source-gate checkpoint for the change
- THEN the Octet artifact import, strict gate, remediation plan, and release dogfood evidence reflect the changed source scope.

### Requirement: Disabled lint family burn-down remains explicit
r[molten.octet_source_remediated_zero.disabled_lint_burndown] Molten MUST keep disabled Octet lint families visible as configuration-clean caveats until source splits and code-shape changes allow those families to be removed or narrowed without hiding findings.

#### Scenario: Configuration-clean is not source-remediated zero
- GIVEN a broad Octet lint family remains disabled in `dylint.toml`
- WHEN remediation evidence is reported
- THEN Molten labels the result as configuration-clean with a remaining burn-down item rather than source-remediated zero for that family.

### Requirement: Remaining Octet burn-down is delegated by category
r[molten.octet_source_remediated_zero.categorized_followups] Molten SHOULD split unfinished no-disabled Octet burn-down work into focused Cairn follow-up packages so completed source-shape foundation work can sync and archive without claiming source-remediated zero for unfinished lint families.

#### Scenario: Categorized follow-ups preserve caveats
- GIVEN the foundation Octet source-shape change has completed its scoped refactors
- AND no-disabled Octet evidence still reports warning-only categories
- WHEN the foundation change is prepared for archive
- THEN active follow-up Cairn packages track import hygiene, path shape, size shape, source-scope/tooling, and safety polish separately
- AND remediation docs continue to label the overall state as configuration-clean rather than source-remediated zero.

### Requirement: Octet safety-polish burn-down is tested
r[molten.octet_burndown.safety_polish] Molten MUST track lower-count no-disabled warning families that can affect correctness or clarity as a dedicated Cairn change category, and MUST validate logic-affecting remediation with positive and negative tests before counting it as burn-down progress.

#### Scenario: Safety-polish slice preserves or improves invariants
- GIVEN a remediation for borrowed argument types, platform-dependent casts, unbounded collection growth, boolean naming, unchecked division, ignored results, or nested conditionals
- WHEN focused validation runs
- THEN positive and negative tests cover any changed core behavior
- AND the no-disabled Octet probe records before/after counts for the touched warning family

#### Scenario: Safety warnings are not hidden by mechanical refactors
- GIVEN a broad source-shape refactor touches a lower-count safety warning
- WHEN remediation evidence is reported
- THEN the warning is either validated under this category or remains visible as active safety-polish work

### Requirement: Octet source-scope burn-down is explicit and fail-closed
r[molten.octet_burndown.source_scope_tooling] Molten MUST classify `module_file_count`, `underscore_in_module_filename`, and other external or remapped no-disabled findings with deterministic evidence before narrowing source-gate scope, and MUST remain fail-closed for Molten-owned source and unknown findings.

#### Scenario: External or remapped findings are classified
- GIVEN a no-disabled Octet finding reported under a `<WORKSPACE>/src/...` path
- WHEN source-scope classification runs
- THEN the finding is classified as Molten-owned source, integration-test source, generated/remapped dependency source, registry/rustlib source, or unknown
- AND the classification evidence explains why the finding is actionable, external, or blocked

#### Scenario: Unknown source-scope findings remain blocked
- GIVEN a no-disabled Octet finding cannot be confidently classified as external or remapped
- WHEN source-scope evidence is reported
- THEN Molten treats the finding as actionable or blocked rather than hiding it from source-gate evidence

### Requirement: Octet import-hygiene burn-down is isolated
r[molten.octet_burndown.import_hygiene] Molten MUST track `non_trait_imports` burn-down as a dedicated Cairn change category, preserving command behavior, receipt schemas, canonical Preserves values, and source-gate caveats until refreshed no-disabled evidence proves the category is clean or explicitly scoped.

#### Scenario: Import-hygiene slice preserves behavior
- GIVEN a refactor whose primary purpose is reducing `non_trait_imports`
- WHEN focused validation and the no-disabled Octet probe run
- THEN the evidence records the before/after import warning count
- AND public command syntax, receipt labels, and canonical output values remain stable

#### Scenario: Import caveat remains visible until clean
- GIVEN `non_trait_imports` remains disabled or warning-only in no-disabled evidence
- WHEN Octet remediation evidence is reported
- THEN Molten labels import hygiene as an active burn-down category rather than source-remediated zero

### Requirement: Octet path-shape burn-down is isolated
r[molten.octet_burndown.path_shape] Molten MUST track `path_segment_repetition` burn-down as a dedicated Cairn change category, preserving public Rust paths, command behavior, receipt schemas, canonical Preserves values, and source-gate caveats until refreshed no-disabled evidence proves the category is clean or explicitly scoped.

#### Scenario: Path-shape slice preserves behavior
- GIVEN a refactor whose primary purpose is reducing `path_segment_repetition`
- WHEN focused validation and the no-disabled Octet probe run
- THEN the evidence records the before/after path-shape warning count
- AND public command syntax, receipt labels, and canonical output values remain stable

#### Scenario: Path-shape caveat remains visible until clean
- GIVEN `path_segment_repetition` remains disabled or warning-only in no-disabled evidence
- WHEN Octet remediation evidence is reported
- THEN Molten labels path shape as an active burn-down category rather than source-remediated zero

### Requirement: Octet size-shape burn-down is isolated
r[molten.octet_burndown.size_shape] Molten MUST track `excessive_file_length` and `function_length` burn-down as a dedicated Cairn change category, using functional-core / imperative-shell decomposition for non-trivial logic and preserving public behavior until refreshed no-disabled evidence proves the category is clean or explicitly scoped.

#### Scenario: Size-shape slice preserves behavior
- GIVEN a refactor whose primary purpose is reducing file-length or function-length warnings
- WHEN focused validation and the no-disabled Octet probe run
- THEN the evidence records before/after size-shape warning counts
- AND public command syntax, receipt labels, canonical output values, and fail-closed behavior remain stable

#### Scenario: Logic extraction is tested
- GIVEN a size-shape slice extracts or changes deterministic core logic
- WHEN the slice is counted as burn-down progress
- THEN positive and negative tests cover the changed behavior before the task is marked complete

### Requirement: Molten-owned source-scope rows are cleared before scope narrowing
r[molten.octet_burndown.source_scope_actionables] Molten MUST remediate or explicitly fail closed on Molten-owned source-scope findings before source-gate evidence narrows or removes source-scope caveats, and MUST keep external/remapped classifications deterministic and reviewable.

#### Scenario: Molten-owned row is actionable
- GIVEN source-scope classification reports a no-disabled finding as Molten-owned source
- WHEN remediation evidence is prepared
- THEN the finding is either fixed by a behavior-preserving change or remains an active blocked caveat
- AND source-gate evidence does not treat that row as external or clean.

#### Scenario: External row is classification-only
- GIVEN a no-disabled finding is classified as generated, remapped, registry, or rustlib source
- WHEN source-scope evidence is reported
- THEN the classification receipt explains the basis for that classification
- AND the classification does not grant authority, policy, provenance, release trust, or permission to hide unknown source findings.

### Requirement: Remaining Octet safety-polish warnings are tested to closure
r[molten.octet_burndown.safety_polish_finish] Molten MUST treat remaining no-disabled safety-polish warnings as active remediation work until each finding is removed or explicitly scoped by deterministic evidence, and MUST cover logic-affecting remediation with positive and negative tests.

#### Scenario: Logic-affecting safety remediation is tested
- GIVEN a remediation changes result handling, collection bounds, numeric conversion, arithmetic, boolean naming, or control-flow shape
- WHEN the remediation is counted as burn-down progress
- THEN focused positive and negative tests cover the changed behavior
- AND no-disabled Octet evidence records before/after movement for the touched warning family.

#### Scenario: Deferred safety warning remains visible
- GIVEN a safety-polish finding cannot be safely removed in the current slice
- WHEN remediation evidence is reported
- THEN Molten records the finding as an active caveat with rationale instead of hiding it behind configuration-clean source-gate evidence.

### Requirement: Remaining Octet import-hygiene warnings are reduced without semantic churn
r[molten.octet_burndown.import_hygiene_finish] Molten MUST burn down remaining no-disabled `non_trait_imports` warnings with behavior-preserving namespace cleanup, and MUST keep command syntax, receipt schemas, canonical output values, and fail-closed behavior stable.

#### Scenario: Import cleanup preserves receipt behavior
- GIVEN a module is refactored to reduce concrete non-trait imports
- WHEN focused validation and no-disabled Octet evidence run
- THEN public behavior and canonical receipt output remain stable
- AND before/after import-hygiene counts are recorded for the touched domain.

#### Scenario: Import caveat remains visible until clean
- GIVEN `non_trait_imports` remains warning-only in no-disabled evidence
- WHEN remediation evidence is reported
- THEN Molten labels import hygiene as active burn-down work rather than source-remediated zero.

### Requirement: Remaining Octet path-shape warnings are reduced without public rename churn
r[molten.octet_burndown.path_shape_finish] Molten MUST burn down remaining no-disabled `path_segment_repetition` warnings through private path-shape cleanup while preserving public Rust paths, CLI syntax, receipt schemas, canonical labels, and fail-closed behavior unless a separate compatibility change admits a public rename.

#### Scenario: Private path-shape cleanup preserves public behavior
- GIVEN a path-repetition hotspot is refactored with private aliases, helper renames, or module ownership changes
- WHEN focused validation and no-disabled Octet evidence run
- THEN public command syntax, receipt labels, and canonical Preserves values remain stable
- AND before/after path-shape counts are recorded.

#### Scenario: Public repetition is documented instead of hidden
- GIVEN a repeated path segment is part of a public command, schema, receipt label, or compatibility boundary
- WHEN remediation evidence is reported
- THEN Molten documents the preserved repetition as an active or explicitly scoped caveat instead of hiding it with a suppression.

### Requirement: Remaining Octet size-shape warnings are reduced by functional decomposition
r[molten.octet_burndown.size_shape_finish] Molten MUST burn down remaining no-disabled file-length and function-length warnings through behavior-preserving decomposition, using pure deterministic cores for non-trivial logic and keeping public command and receipt behavior stable.

#### Scenario: Size-shape split preserves behavior
- GIVEN a long file or function is split to reduce size-shape warnings
- WHEN focused validation and no-disabled Octet evidence are produced
- THEN public command syntax, receipt labels, canonical Preserves values, and denial behavior remain stable
- AND the evidence records before/after movement for the touched size-shape warnings.

#### Scenario: Extracted logic is tested
- GIVEN a size-shape split extracts deterministic core logic
- WHEN the split is counted as burn-down progress
- THEN positive and negative tests cover the extracted logic without requiring external services or filesystem side effects.

### Requirement: Octet module-file-count caveat closure is explicit
r[molten.octet_burndown.module_file_count_scope_closure] Molten MUST NOT remove the global `module_file_count` Octet disabled-lint caveat unless a current no-disabled probe and deterministic source inventory prove that every remaining `module_file_count` row is external/remapped, registry/rustlib, or integration-test residue, with zero Molten-owned and zero unknown rows hidden from strict source-gate evidence.

#### Scenario: Broad module-file-count disable is removed only after proof
- GIVEN a current no-disabled Octet probe reports `module_file_count` rows
- WHEN Molten removes or narrows the global disabled-lint caveat
- THEN the evidence classifies every reported row
- AND the evidence shows zero Molten-owned source rows and zero unknown rows are hidden by the final source-gate configuration

#### Scenario: Unknown rows keep the gate blocked
- GIVEN a `module_file_count` row cannot be classified as external/remapped, registry/rustlib, or integration-test residue
- WHEN source-gate evidence is refreshed
- THEN Molten keeps the finding actionable or blocked and MUST NOT claim strict source-gate closure

### Requirement: Octet source-gate validation binds consumer scope coverage
r[molten.octet_gates.source_gate_scope_coverage] Molten MUST accept an Octet source-gate validation only when the bound strict Octet gate receipt includes object-corpus/fingerprint evidence for every configured source path in the consumer source scope.

#### Scenario: Missing source-scope coverage denies validation
- GIVEN a pass-shaped Octet gate receipt that lacks source-scope object-corpus coverage evidence
- WHEN source-gate validation runs for a consumer with a configured source scope
- THEN validation emits a deny receipt
- AND diagnostics identify missing object-corpus/fingerprint coverage for the required source scope

#### Scenario: Unsupported custom source scope denies validation
- GIVEN a source-gate validation request with a source path outside the configured source-gate inventory
- WHEN validation normalizes the requested source scope
- THEN validation denies before downstream side effects
- AND diagnostics identify that the source scope is outside configured source-gate coverage

### Requirement: Octet gate refs use canonical content-ref grammar
r[molten.octet_gates.canonical_gate_refs] Molten MUST reject Octet gate receipts and object-corpus fingerprints whose content refs do not match the canonical BLAKE3 hex grammar for the declared ref scheme.

#### Scenario: Malformed gate artifact ref denies validation
- GIVEN a pass-shaped Octet gate receipt whose fingerprint, object-corpus, command, status, summary, findings, or policy ref has a non-hex or wrong-length hash suffix
- WHEN source-gate validation runs
- THEN validation emits a deny receipt
- AND diagnostics identify malformed canonical artifact refs before accepting pass evidence

#### Scenario: Malformed object-set hash denies strict gate
- GIVEN clean Octet status and summary artifacts
- AND an object-corpus receipt with a malformed `object_set_hash`
- WHEN strict gate evaluation runs
- THEN the gate emits a deny receipt
- AND no downstream source-gate consumer may treat the object corpus as fingerprint-bound evidence

### Requirement: Layered proof contract
r[molten.evidence.layered_proof.contract] Molten SHOULD define a layered proof evidence contract that distinguishes pure-core proof, gate proof, replay proof, release proof, and operator readback evidence.

#### Scenario: Layered proof lists roles
- GIVEN a proof evidence bundle
- WHEN its proof layers are summarized
- THEN each layer is identified by role, subject ref, decision, child refs, and evidence-only caveats.

### Requirement: Pure-core proof evidence remains deterministic
r[molten.evidence.layered_proof.pure_core_receipts] Pure-core proof evidence MUST be derived from deterministic explicit inputs and MUST NOT depend on filesystem, network, process, clock, random, database, rendered logs, or ambient environment state.

#### Scenario: Pure-core proof rerenders same ref
- GIVEN the same explicit proof inputs
- WHEN pure-core proof rendering runs twice
- THEN both runs produce the same canonical ref.

### Requirement: Gate proof binds core evidence
r[molten.evidence.layered_proof.gate_receipts] Gate proof evidence SHOULD bind relevant pure-core evidence refs and MUST fail closed when required core evidence is stale, missing, denied, or scoped to the wrong subject.

#### Scenario: Stale core proof denies gate layer
- GIVEN a gate proof receipt naming a core proof ref for another subject
- WHEN layered validation runs
- THEN the gate layer is denied for wrong subject scope.

### Requirement: Replay proof binds gate and core refs
r[molten.evidence.layered_proof.replay_receipts] Replay proof evidence SHOULD bind canonical gate and core refs and compare deterministic artifacts by refs and declared variance rather than rendered logs.

#### Scenario: Replay binds gate receipt
- GIVEN a replay verification receipt
- WHEN layered validation inspects it
- THEN it names the gate receipt or core proof refs that were replayed.

### Requirement: Release proof binds lower layers
r[molten.evidence.layered_proof.release_receipts] Release proof evidence MUST bind the lower-layer proof refs required by release policy and MUST deny release promotion when a required lower layer is missing, stale, denied, or diagnostic-only.

#### Scenario: Missing replay layer denies release proof
- GIVEN a release proof requiring replay evidence
- WHEN the replay receipt ref is absent
- THEN release proof validation emits deny evidence.

### Requirement: Operator readbacks are non-normative
r[molten.evidence.layered_proof.operator_readbacks] Operator readbacks MUST remain rendered views over canonical receipts and MUST NOT override canonical decisions or serve as pass evidence unless a separate gate explicitly admits the underlying canonical refs.

#### Scenario: Readback cannot promote deny to pass
- GIVEN a readback that includes a denied gate receipt
- WHEN pass evidence is evaluated
- THEN the denied canonical receipt controls the decision.

### Requirement: Cross-layer boundary validation
r[molten.evidence.layered_proof.cross_layer_boundary] Layered proof validation MUST deny stale child refs, cyclic layer graphs, wrong-subject links, unsupported layer roles, and diagnostic/readback layers used as pass evidence.

#### Scenario: Cyclic layer graph denies
- GIVEN proof layers that reference each other cyclically
- WHEN layered validation runs
- THEN validation denies the graph with a cycle diagnostic.

### Requirement: Layered proof Hegel properties
r[molten.evidence.layered_proof.hegel_properties] Layered proof validation SHOULD include Hegel RS property tests for stable layer ordering, stale child denial, cycle denial, wrong-scope denial, diagnostic non-pass, and aggregate ref stability.

#### Scenario: Generated wrong-scope layer denies
- GIVEN Hegel RS generates a layer graph with a child subject mismatch
- WHEN layered validation runs
- THEN the graph cannot produce pass evidence.

### Requirement: Layered proof documentation
r[molten.evidence.layered_proof.docs] Documentation SHOULD explain the layered proof model, how each layer binds lower refs, and why evidence layers do not grant subsystem authority.

#### Scenario: Reviewer follows layer docs
- GIVEN a layered proof bundle
- WHEN a reviewer follows the documentation
- THEN they can trace from release evidence to replay, gate, and core refs without treating summaries as authority.

### Requirement: Proof gates declare deny-path matrix
r[molten.evidence.proof_deny_matrix.catalog] Proof-bearing evidence gates SHOULD declare a deterministic deny-path matrix that lists required negative evidence classes, expected denial decisions, fixture or generated evidence refs, and mutation-boundary expectations.

#### Scenario: Gate summary lists required denials
- GIVEN a proof-bearing gate profile
- WHEN its evidence summary is rendered
- THEN the summary lists the negative classes required for release review.

### Requirement: Required negative fixtures fail closed
r[molten.evidence.proof_deny_matrix.fail_closed_fixtures] Proof-bearing gates SHOULD include negative fixtures for missing artifacts, stale refs, malformed schemas, tampered bytes, duplicate receipts, wrong signer, wrong purpose, denied mutation attempts, and diagnostic-only evidence.

#### Scenario: Missing artifact fixture denies
- GIVEN a gate fixture with a referenced artifact missing
- WHEN the gate validates the fixture
- THEN the gate emits deny evidence before accepting pass evidence.

### Requirement: Denials bind no-mutation evidence
r[molten.evidence.proof_deny_matrix.no_mutation_evidence] Gates that deny before side effects MUST bind no-mutation evidence or unchanged state refs when the gate's claim includes denial-before-mutation behavior.

#### Scenario: Denied mutation leaves state unchanged
- GIVEN a request that should be denied before mutation
- WHEN the gate evaluates the request
- THEN the denial receipt binds the before and after state refs or a no-mutation receipt proving no committed mutation occurred.

### Requirement: Schema and tamper cases deny
r[molten.evidence.proof_deny_matrix.schema_tamper_cases] Proof-bearing gates MUST reject malformed schemas, unsupported schema versions, tampered canonical bytes, and mismatched embedded refs before producing pass evidence.

#### Scenario: Tampered canonical bytes deny
- GIVEN a receipt whose embedded ref does not match its canonical bytes
- WHEN the gate validates the receipt
- THEN the gate emits deny evidence with a tamper diagnostic.

### Requirement: Signature tamper cases deny
r[molten.evidence.proof_deny_matrix.signature_tamper_cases] Gates that accept signed evidence MUST reject wrong signer, wrong purpose, wrong key, revoked key, malformed envelope, duplicated signed member, and mismatched subject refs.

#### Scenario: Wrong purpose cannot pass
- GIVEN a signed receipt envelope with a diagnostic-only purpose
- WHEN a pass-evidence gate requires a release purpose
- THEN the gate denies the evidence.

### Requirement: Diagnostic evidence stays non-pass
r[molten.evidence.proof_deny_matrix.diagnostic_only] Diagnostic-only receipts, logs, redacted diagnostic bundles, and failure repro bundles MUST NOT satisfy pass evidence gates unless a future policy explicitly marks the transform gate-preserving.

#### Scenario: Diagnostic bundle rejected as pass evidence
- GIVEN a redacted diagnostic bundle
- WHEN a pass evidence gate evaluates the bundle
- THEN it denies pass evidence and records the diagnostic-only reason.

### Requirement: Deny matrix Hegel properties
r[molten.evidence.proof_deny_matrix.hegel_properties] Deny-path validation SHOULD include Hegel RS property tests that generate malformed refs, schema drift, duplicated receipts, signer/purpose mismatches, tampered bytes, and denied mutation intents.

#### Scenario: Generated tamper case cannot pass
- GIVEN Hegel RS generates a valid gate input and a tampered variant
- WHEN both are validated
- THEN the tampered variant cannot produce pass evidence.

### Requirement: Deny matrix documentation
r[molten.evidence.proof_deny_matrix.docs] Release and contributor documentation SHOULD explain the deny-path matrix and how negative evidence supports proof review.

#### Scenario: Reviewer finds negative evidence
- GIVEN a reviewer inspects a proof gate summary
- WHEN they follow the documentation
- THEN they can locate canonical negative evidence refs for each required deny class.

### Requirement: Provenance trust-state admission is profile-specific
r[molten.provenance_state_proof.profile_thresholds] Molten MUST prove that each provenance-sensitive operation profile admits only records at or above the required trust state and denies missing, denied, stale, or weaker trust states before side effects.

#### Scenario: Reviewed record denied for sensitive operation
- GIVEN an artifact with only a reviewed provenance record
- WHEN a sensitive operation requires reproducible-verified or policy-trusted provenance
- THEN provenance admission decision is `deny`
- AND no install, execution, remote sync, or policy mutation side effect is admitted.

### Requirement: Reproducible provenance binds build verification
r[molten.provenance_state_proof.build_verification_binding] Molten MUST prove that a reproducible-verified provenance record is admitted only when a passing build verification receipt binds the same artifact ref and build record ref carried by the provenance record.

#### Scenario: Wrong artifact build verification denies
- GIVEN a reproducible provenance record for artifact `A`
- WHEN the supplied build verification receipt verifies artifact `B`
- THEN provenance admission decision is `deny`
- AND diagnostics identify the artifact or build-record mismatch.

### Requirement: Provenance receipts remain non-authorizing
r[molten.provenance_state_proof.evidence_only_boundary] Molten MUST prove that provenance and build verification receipts do not replace authority, policy, resource, source-gate, transport, retention, or execution gates.

#### Scenario: Provenance alone cannot install
- GIVEN a passing provenance receipt and missing authority or source-gate evidence
- WHEN node control evaluates install admission
- THEN install admission is `deny`
- AND diagnostics identify the missing non-provenance gates.

### Requirement: Nickel contract exports carry metadata envelopes
r[molten.evidence.contract_exports.metadata_envelope] Nickel-authored contract and fixture exports that are promoted to evidence MUST carry explicit schema id, schema version, source language, stable export identity, and payload fields before their content refs are bound into receipts.

#### Scenario: Envelope identifies export shape
- GIVEN a Nickel-authored contract export that will be checked in or bound into a receipt
- WHEN a reviewer inspects the exported value
- THEN the value names its schema id, schema version, source language, stable identity, and payload without relying on filename inference

#### Scenario: Missing metadata fails evidence promotion
- GIVEN a Nickel-authored contract export that omits schema id, schema version, source language, or stable identity metadata
- WHEN evidence promotion validation runs
- THEN promotion fails before receipts can treat the export as reviewed contract evidence

### Requirement: Contract export envelopes are evidence shape only
r[molten.evidence.contract_exports.evidence_only_metadata] Contract export metadata MUST identify evidence shape and reviewed source only, and MUST NOT grant authority, policy permission, source-gate freshness, adapter readiness, resource trust, transport admission, or plugin hostcall authority.

#### Scenario: Metadata does not grant authority
- GIVEN a contract export with a valid metadata envelope
- WHEN a subsystem needs runtime authority or freshness evidence
- THEN it still requires the subsystem-specific receipts and does not treat the envelope metadata as authority

### Requirement: Contract export drift gates compare source, export, schema, and Rust admission
r[molten.evidence.contract_export_drift.source_export_rust_alignment] Contract export drift gates MUST verify that reviewed Nickel source exports match checked-in generated JSON or Preserves artifacts, that Preserves boundary schema identity and arity remain compatible, and that Rust admission accepts valid exports while rejecting negative exports.

#### Scenario: Checked export matches source and parser
- GIVEN a reviewed Nickel contract source, its checked-in generated artifact, the relevant Preserves boundary schema, and Rust admission parser coverage
- WHEN the drift gate runs
- THEN it confirms the generated artifact matches the source export and the Rust parser admits it as valid evidence

#### Scenario: Stale generated artifact fails
- GIVEN a Nickel contract source changed without refreshing its checked-in generated JSON or Preserves artifact
- WHEN the drift gate runs
- THEN validation fails before the stale artifact can be promoted as current evidence

### Requirement: Contract export drift gates are deterministic and local
r[molten.evidence.contract_export_drift.local_deterministic_gate] Contract export drift gates MUST run deterministically from source-controlled fixtures without live network access, production credentials, mutable runtime state, or runtime Nickel authority.

#### Scenario: Local drift check runs in CI
- GIVEN a checkout with contract sources, fixtures, generated artifacts, and Rust tests
- WHEN the CI or release-review drift gate runs
- THEN it produces deterministic pass or fail evidence using only source-controlled inputs and local toolchains

### Requirement: Evidence, policy, runtime, and adapters have explicit ownership
r[molten.modularity.layer_boundaries.ownership] Evidence, policy, runtime, and adapter modules SHOULD have documented ownership boundaries before code is extracted across crate boundaries.

#### Scenario: Workflow ownership is reviewable
- GIVEN a workflow selected for modularity cleanup
- WHEN reviewers inspect its source organization or design notes
- THEN evidence construction, policy admission, runtime planning, and adapter effects are each assigned to an owning layer

#### Scenario: Ambiguous ownership blocks extraction
- GIVEN a workflow mixes evidence construction, policy decisions, runtime state transitions, and adapter IO in one implementation surface
- WHEN crate extraction is proposed
- THEN the extraction is blocked or staged until ownership is clarified

### Requirement: Evidence does not grant policy authority
r[molten.modularity.layer_boundaries.evidence_policy_split] Evidence construction and verification MUST remain separate from policy authority decisions; evidence-only receipts MUST NOT by themselves grant authority, resource rights, provenance trust, transport trust, retention authority, or execution permission.

#### Scenario: Policy consumes evidence summary
- GIVEN verified evidence inputs and explicit policy, authority, resource, or provenance refs
- WHEN policy admission evaluates a request
- THEN it may use evidence summaries as inputs while producing its own pass or deny decision

#### Scenario: Evidence-only input is denied as authority
- GIVEN a request presents only an evidence receipt without the required authority, policy, resource, provenance, retention, or execution admission input
- WHEN policy admission evaluates the request
- THEN the request is denied before side effects occur

### Requirement: Runtime planning stays separate from adapter effects
r[molten.modularity.layer_boundaries.runtime_adapter_split] Runtime modules SHOULD consume admitted policy/evidence results and return deterministic state transitions or planned effects; adapter modules perform IO only after the runtime plan is admitted.

#### Scenario: Runtime returns planned effect
- GIVEN admitted policy and evidence inputs for a runtime operation
- WHEN the runtime core evaluates the operation
- THEN it returns deterministic state transitions, traces, receipts, or planned effects without directly performing adapter IO

#### Scenario: Adapter availability is not trust
- GIVEN an adapter is reachable, a transport identity is observed, or a store contains an artifact
- WHEN runtime or policy admission evaluates a trust-boundary action
- THEN availability or presence alone does not grant authority, policy, resource, provenance, retention, execution, or replay trust

### Requirement: Layer boundary changes include denial tests
r[molten.modularity.layer_boundaries.tests] Layer-boundary refactors SHOULD include positive tests for admitted flow and negative tests for evidence-only authority, stale policy inputs, adapter availability-as-trust, and denied side effects.

#### Scenario: Boundary test matrix is reviewable
- GIVEN a workflow boundary is refactored
- WHEN reviewers inspect test evidence
- THEN the tests cover at least one admitted flow and at least one denial where evidence, policy, runtime, or adapter responsibilities could otherwise be confused

### Requirement: Retention responsibilities are semantically separated
r[molten.retention.modularity.boundaries] Retention implementation SHOULD separate destructive admission, GC planning, plan application, audit, store persistence, bundle export, live remote-clearance transport, and receipt construction into reviewable boundaries.

#### Scenario: Retention module ownership is clear
- GIVEN retention code is reorganized
- WHEN reviewers inspect the module layout
- THEN each module has an identifiable responsibility such as admission, plan, apply, audit, store, bundle, live, or receipts

### Requirement: Destructive retention side effects require explicit admitted plans
r[molten.retention.modularity.destructive_plan] Retention shells MUST NOT delete, tombstone, redact, compact, unpin, or import remote-clearance evidence as authoritative unless a pure retention decision returns an admitted plan for the exact object, action, class, and evidence scope.

#### Scenario: Admitted destructive plan permits shell mutation
- GIVEN authority, policy, supporting evidence, reference-index, and remote-clearance inputs satisfy retention admission
- WHEN the pure retention planner evaluates the request
- THEN it returns an admitted plan that the shell may execute while recording canonical evidence

#### Scenario: Missing retention evidence denies mutation
- GIVEN authority, policy, supporting evidence, reference-index, remote-clearance, or class/action scope is missing or stale
- WHEN the pure retention planner evaluates the request
- THEN it returns a deny result with no destructive operation in the planned effects

### Requirement: Retention store IO stays in shell boundary
r[molten.retention.modularity.store_shell] Retention filesystem traversal, evidence-store writes, bundle directory writes, and live transport IO MUST be owned by shell or adapter modules rather than pure retention admission cores.

#### Scenario: Store shell loads evidence before core
- GIVEN retention evidence lives in a local store
- WHEN a retention command runs
- THEN the shell loads typed evidence summaries and passes them to the pure retention core

### Requirement: Retention modularity has positive and negative tests
r[molten.retention.modularity.tests] Retention boundary refactors SHOULD include positive tests for admitted plans and negative tests for missing authority, stale plan, plan drift, incomplete reference index, missing remote clearance, or overbroad evidence.

#### Scenario: Denied retention case has no planned side effect
- GIVEN a negative retention fixture
- WHEN the pure planner evaluates it
- THEN it denies before destructive side effects and returns an empty destructive-effect plan

### Requirement: Stack evidence envelope
r[molten.evidence.stack_adapters.envelope] Molten MUST define a canonical stack evidence envelope for upstream Basalt, UCAN, Trellis, Octet, Valence, Cairn, and Mantle inputs used by runtime admission or release evidence decisions.

#### Scenario: Complete stack envelope passes
r[molten.evidence.stack_adapters.envelope.positive]
- GIVEN an envelope member names a supported role, schema, BLAKE3 identity, producer identity, verification role, and required non-claim boundary
- WHEN the envelope contract validates the member
- THEN validation MUST pass and preserve the member role for runtime admission.

#### Scenario: Missing or stale envelope member fails
r[molten.evidence.stack_adapters.envelope.negative]
- GIVEN an envelope member omits a required role, declares an unsupported schema, uses a stale digest, or weakens non-claims
- WHEN the envelope contract validates the member
- THEN validation MUST fail with deterministic diagnostics.

### Requirement: Stack adapter ports
r[molten.evidence.stack_adapters.ports] Molten MUST route upstream-specific parsing, filesystem reads, command execution, and receipt verification through shell adapter ports before pure runtime cores consume stack facts.

#### Scenario: Pure core receives parsed facts only
r[molten.evidence.stack_adapters.ports.core]
- GIVEN a runtime admission decision depends on Basalt, UCAN, Trellis, Octet, Valence, Cairn, or Mantle evidence
- WHEN the pure runtime core evaluates the decision
- THEN it MUST receive parsed facts, refs, and verification roles rather than performing upstream I/O or command execution.

#### Scenario: Adapter shell owns upstream I/O
r[molten.evidence.stack_adapters.ports.shell]
- GIVEN an upstream evidence file, command, or repository-specific DTO must be consumed
- WHEN Molten imports that evidence
- THEN an adapter shell MUST verify or parse the upstream artifact and emit a Molten stack evidence envelope member.

### Requirement: Dependency-boundary diagnostic
r[molten.evidence.stack_adapters.dependency_boundary] Molten SHOULD provide a diagnostic that identifies stack-owned crates used outside approved adapter modules.

#### Scenario: Approved adapter use is accepted
r[molten.evidence.stack_adapters.dependency_boundary.approved]
- GIVEN stack-owned crates are referenced only from approved adapter modules
- WHEN the dependency-boundary diagnostic runs
- THEN it SHOULD report the usage as accepted.

#### Scenario: Direct internal dependency leak is reported
r[molten.evidence.stack_adapters.dependency_boundary.leak]
- GIVEN a runtime core module directly imports an upstream stack crate that is not approved for that module
- WHEN the dependency-boundary diagnostic runs
- THEN it SHOULD report the module, crate, and required adapter boundary.

### Requirement: Stack evidence non-claims
r[molten.evidence.stack_adapters.non_claims] Molten stack evidence envelopes MUST state that upstream evidence refs do not grant authority, prove runtime correctness, or prove upstream verifier soundness by themselves.

#### Scenario: Overbroad claim is rejected
r[molten.evidence.stack_adapters.non_claims.reject_overclaim]
- GIVEN an envelope member claims universal runtime correctness, upstream verifier soundness, or release eligibility without the required supporting role
- WHEN the envelope contract validates the member
- THEN validation MUST fail closed with an overclaim diagnostic.

### Requirement: Validation evidence
r[molten.evidence.stack_adapters.validation] The change MUST include positive and negative envelope fixtures plus focused runtime or contract checks before archive.

#### Scenario: Fixture matrix covers stack envelope behavior
r[molten.evidence.stack_adapters.validation.fixtures]
- GIVEN complete, missing-role, stale-ref, unsupported-schema, and overclaim fixtures
- WHEN focused validation runs
- THEN complete fixtures MUST pass, negative fixtures MUST fail closed, and the receipt MUST bind fixture and policy identities.

### Requirement: Stack provenance is required for release tier

r[molten.evidence.stack_provenance.release_required] Release-tier evidence profiles MUST require a stack-provenance input that is current for the source candidate under review while preserving the rule that stack provenance is evidence-only and does not grant subsystem authority.

#### Scenario: Release profile has stack provenance

- GIVEN a release-tier profile with a current stack-provenance envelope and matching release candidate refs
- WHEN release evidence validation runs
- THEN validation records the stack-provenance ref and its evidence-only non-claims.

#### Scenario: Optional stack provenance denies release tier

- GIVEN release-tier policy config marks stack provenance as optional or omits the stack-provenance input
- WHEN release evidence validation runs
- THEN validation denies release-tier readiness before promotion evidence can pass.

#### Scenario: Stack provenance remains non-authority

- GIVEN release evidence validation accepts a stack-provenance input
- WHEN a subsystem later requires authority, policy, provenance, transport, source-gate, retention, resource, or execution trust
- THEN that subsystem still requires its own matching gates and MUST NOT treat stack provenance as authority.

### Requirement: Runtime-authority audit profiles
r[aspen.ast_grep_runtime_authority_audits.profile] Aspen MUST define ast-grep audit profiles for syntax-level checks across runtime authority, node control, effect handler, plugin host, sealed-repro, transport, policy, and evidence-gate surfaces.

#### Scenario: Authority audit profile is declared
- GIVEN Aspen declares an ast-grep runtime-authority profile
- WHEN evidence-gate tooling enumerates checks
- THEN the profile MUST be identified as structural candidate evidence with explicit non-claims.

### Requirement: Inventory-first authority scans
r[aspen.ast_grep_runtime_authority_audits.inventory] Aspen SHOULD start ast-grep authority rules as inventory-only for ambient filesystem, process, network, clock, random, credential, plugin-loading, unsafe, panic, and direct authority-bypass source shapes.

#### Scenario: Network call candidate is found
- GIVEN ast-grep finds a direct network call in a runtime boundary surface
- WHEN the scan receipt is emitted
- THEN Aspen SHOULD report a candidate authority finding and MUST NOT claim distributed unsafety solely from the match.

### Requirement: Receipt identity
r[aspen.ast_grep_runtime_authority_audits.identity] Aspen MUST bind ast-grep version, rule bundle BLAKE3 identity, scan scope, runtime or evidence-gate run identity, findings summary, and non-claim labels into receipts.

#### Scenario: Evidence gate references changed rule bundle
- GIVEN an evidence-gate receipt references an ast-grep rule bundle identity
- WHEN rule files change
- THEN Aspen MUST require a fresh scan receipt before using the finding summary.

### Requirement: Positive and negative fixtures
r[aspen.ast_grep_runtime_authority_audits.fixtures] Aspen MUST require positive and negative fixtures before an ast-grep runtime-authority rule can become warning or blocking.

#### Scenario: Allowed shell effect is false-positive
- GIVEN an ast-grep rule flags an allowed shell-owned effect
- WHEN fixture validation runs
- THEN negative coverage MUST prevent the rule from becoming blocking until scope or constraints are corrected.

### Requirement: Evidence-gate non-claims
r[aspen.ast_grep_runtime_authority_audits.evidence_gates] Aspen MUST report ast-grep findings through evidence-gate receipts without claiming runtime authority admission, replay correctness, sealed-repro correctness, UCAN authorization, distributed safety, or release readiness.

#### Scenario: Clean scan accompanies replay evidence
- GIVEN a replay evidence bundle includes a clean ast-grep scan summary
- WHEN the bundle is reviewed
- THEN Aspen MUST treat the scan as structural hygiene evidence only and MUST NOT use it as replay proof.

### Requirement: Audit validation evidence
r[aspen.ast_grep_runtime_authority_audits.validation] Aspen MUST validate ast-grep runtime-authority audits with rule tests, authority-boundary fixture scans, Cairn gates, and focused Aspen/Molten validation rails.

#### Scenario: Authority audit changes
- GIVEN an ast-grep runtime-authority audit profile changes
- WHEN validation evidence is assembled
- THEN the evidence MUST include positive fixtures, negative fixtures, scan receipts, lifecycle gates, and focused validation output.

### Requirement: Accepted stack policy hashes are reviewed non-placeholders

r[molten.evidence.stack_provenance.non_placeholder_hashes] Release-tier stack-provenance configuration MUST reject placeholder accepted Valence policy hashes and MUST record reviewed non-placeholder BLAKE3 policy digests.

#### Scenario: Reviewed Valence policy hash passes

- GIVEN stack-provenance release config lists a reviewed non-placeholder Valence policy hash
- WHEN release evidence validation checks the stack-provenance gate
- THEN the hash is accepted as a release-review input.

#### Scenario: Placeholder Valence policy hash denies

- GIVEN stack-provenance release config lists `aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa` or another configured placeholder digest
- WHEN release evidence validation checks the stack-provenance gate
- THEN validation denies and reports the placeholder policy hash.

### Requirement: Molten reproduces pinned Octet metadata hashing

r[molten.octet_fail_closed_ci.metadata_hash_parity] Molten MUST recompute Octet configuration and profile identities with the canonical field order and BLAKE3 algorithm defined by the pinned Octet metadata contract, independently from JSON map feature selection.

#### Scenario: Current Octet metadata is accepted as current

- GIVEN Octet metadata generated by pinned revision `fc38f59330b626961d166febfdf1a5aa6575460f`
- AND the checked `Cargo.toml` and `dylint.toml` bytes have not changed
- WHEN Molten recomputes configuration and profile identities
- THEN the identities match the Octet status metadata
- AND freshness checks do not report stale configuration.

#### Scenario: Changed metadata input remains stale

- GIVEN one checked metadata file has different bytes
- WHEN Molten recomputes the Octet configuration identity
- THEN the identity differs from the prior Octet status
- AND strict source-gate admission denies stale evidence.

#### Scenario: Octet parity does not weaken finding policy

- GIVEN configuration and profile identities match
- AND Octet status is warning-only or has unreviewed critical findings
- WHEN the strict gate evaluates the run
- THEN it still emits a deny receipt.

### Requirement: Direct build binding enforces the provenance reference envelope

r[molten.provenance_state_proof.direct_binding_ref_envelope] The public build-verification binding helper MUST apply the existing maximum provenance-reference count to both its supplied receipts and the record's build-record references before searching for a matching receipt or collecting candidate diagnostics. An over-limit input MUST fail closed with a bounded diagnostic even when a matching receipt appears first. Exact-maximum inputs MUST retain the established binding decision.

#### Scenario: Early passing receipt cannot hide over-limit intake

- GIVEN a canonical reproducible record and a passing build-verification receipt repeated once beyond the existing maximum
- WHEN a direct caller requests binding
- THEN the helper MUST deny the oversized intake before accepting the first passing receipt

#### Scenario: Forged record refs and failures stay bounded

- GIVEN either a public record with one build-record ref beyond the existing maximum or an over-limit list of failing receipts
- WHEN a direct caller requests binding
- THEN the helper MUST return one bounded-count denial rather than scanning the forged refs or accumulating per-receipt diagnostics

#### Scenario: Exact-maximum binding remains valid

- GIVEN a canonical record and valid receipts exactly at the existing maximum
- WHEN a direct caller requests binding
- THEN the helper MUST preserve the matching artifact and build-record binding

### Requirement: Fabricated Octet gate receipts are test-only
r[molten.octet_source_gate_receipt_validation.spec.test_fixture_isolation] Fabricated passing Octet gate receipts used as test fixtures MUST be compiled only into test targets. Library and binary builds MUST NOT contain a production path that supplies them as source-gate evidence.

#### Scenario: Production build excludes the fabricated receipt
- GIVEN the library and binaries are built without test targets
- WHEN any non-test code refers to the fabricated passing receipt
- THEN the build fails instead of admitting the reference

#### Scenario: Tests keep the fixture
- GIVEN library, binary or integration test targets
- WHEN they use the fabricated receipt to exercise gate consumers
- THEN they compile with the test-only fixture enabled

### Requirement: Unqualified fixture gates are never Octet evidence
r[molten.octet_source_gate_receipt_validation.spec.unqualified_fixture_denied] A fixture source gate used where no authenticated Octet output exists MUST be a distinct record that is not an Octet gate receipt. Every Octet source-gate validation consumer, produced-gate validation, upgrade-plan admission, strict job admission and scan-mode node startup MUST deny it. A composition that binds a fixture gate MUST record the strict Octet source-gate check as failed and MUST mark its receipts as bound to an unqualified fixture gate.

#### Scenario: Consumers deny the fixture gate
- GIVEN an unqualified fixture gate value
- WHEN node startup, remote job admission, upgrade planning or node control validates it as a source gate
- THEN validation denies it and binds no Octet gate receipt ref

#### Scenario: Fixture composition is labelled
- GIVEN a crate-internal fixture composition of node startup or loopback job admission
- WHEN it binds the fixture gate
- THEN its receipt records `strict-octet-source-gate-bound` as failed and adds `unqualified-fixture-source-gate`

### Requirement: Layered proof composition rejects denied children and accepts acyclic DAGs
r[molten.evidence_gates.layered_proof_sound_composition] `layered_proof_diagnostics` MUST reject any passing layer that binds a child layer whose decision is not `pass`, `layer_cycles` MUST distinguish true cycles from shared-descendant acyclic DAG diamonds using an active recursion stack, and `coverage_from_aggregate_proof` MUST fail closed when `manifest.decision` is not `pass`.

#### Scenario: Passing parent binding denied child is rejected
- GIVEN a release or gate layer with `decision = "pass"` referencing a pure-core child layer with `decision = "deny"`
- WHEN `layered_proof_diagnostics` evaluates the graph
- THEN it MUST emit a denial diagnostic and MUST NOT pass the layered manifest.

#### Scenario: Acyclic diamond DAG passes while cycle denies
- GIVEN a layered proof graph where two branches share one passing child layer with no cycle
- WHEN `layer_cycles` inspects the graph
- THEN it MUST accept the diamond DAG and MUST reject graphs containing a true back-edge cycle.

#### Scenario: Denied aggregate manifest yields no coverage
- GIVEN an aggregate proof manifest with `decision = "deny"`
- WHEN `coverage_from_aggregate_proof` is invoked
- THEN it MUST return a typed denial error rather than extracting coverage tuples.

### Requirement: Static authority audit hashes rule YAML bytes and scanned source digests
r[molten.evidence_gates.static_audit_content_bound_hashes] `ast_grep_runtime_authority_core` MUST derive `rule_bundle_hash` from actual YAML rule file bytes and `scan_scope_hash` from actual scanned file digests, MUST declare all active blocking rules and `node-state-adapters` in its default profile, and MUST derive `passed` from diagnostics rather than hardcoding `true`.

#### Scenario: Editing a YAML rule changes rule_bundle_hash
- GIVEN an ast-grep YAML rule pattern is modified without changing summary metadata
- WHEN `rule_bundle_hash` is computed
- THEN the resulting hash MUST change and invalidate stale scan receipts.

#### Scenario: Active node-state blocking rule is recognized by default profile
- GIVEN a finding emitted by `node-state-root-reacquisition.yml`
- WHEN the default Rust audit profile validates the scan input
- THEN the profile MUST recognize the rule as blocking and fail the receipt.

### Requirement: Workspace Octet and strict Cairn validation run hermetically in flake checks
r[molten.evidence_gates.ci_octet_and_cairn_hermetic] `nix flake check` MUST execute workspace-wide Octet checks covering every workspace member (`molten`, `molten-core`, `molten-node-host`, `molten-release-policy`) and MUST execute strict `cairn validate` against a pinned Cairn input and matching policy export rather than relying on unpinned sibling checkouts or local-only hooks.

#### Scenario: Violation in molten-core fails workspace Octet
- GIVEN an Octet rule violation introduced in `crates/molten-core`
- WHEN `cargo octet check` or `nix flake check` runs
- THEN the workspace Octet check MUST fail rather than excluding `molten-core`.

#### Scenario: Strict Cairn policy violation fails flake check
- GIVEN a malformed Cairn change or policy violation in `.cairn/changes/`
- WHEN `nix flake check` runs
- THEN `checks.cairn-validate-strict` MUST fail using the pinned Cairn input without reading `../cairn`.

### Requirement: Evidence chains, provenance, traceability derivation, and hardening receipts live in a no_std kernel
r[molten.evidence_gates.no_std_evidence_proof_kernel] Evidence chain validation, provenance lineage, aggregate/layered proof composition, verification-run traceability derivation, drift comparison, and testing-hardening receipt builders MUST live in a `#![no_std]` + `alloc` crate (`molten-evidence-proof-core`) built atop `molten-preserves-core` without `std::path::PathBuf` or filesystem I/O.

#### Scenario: Proof and traceability derivation execute under no_std
- GIVEN canonical packed verification-run receipts and an aggregate proof manifest
- WHEN `molten-evidence-proof-core` derives coverage and validates composition under `#![no_std]`
- THEN it MUST emit deterministic canonical receipts and diagnostics without reading files or environment variables.

### Requirement: Release promotion requires validated canonical Octet and Cairn receipts
r[molten.evidence_gates.release_promote_requires_canonical_receipts] `dogfood release-promote` MUST reject raw descriptive or placeholder evidence strings and MUST require strictly decoded, passing canonical Octet gate and strict Cairn validation receipts bound to the candidate subject before emitting a passing promotion receipt.

#### Scenario: Placeholder strings deny release promotion
- GIVEN `--octet-evidence "octet:external-clean-gate-required"` or `--cairn-evidence "cairn:external-strict-validate-required"`
- WHEN `release-promote` evaluates the inputs
- THEN it MUST fail closed with a typed receipt-validation denial and MUST NOT emit `decision=pass`.

#### Scenario: Valid canonical receipts bind exact candidate
- GIVEN canonical passing Octet and strict Cairn receipts matching the exact candidate ref
- WHEN `release-promote` evaluates the inputs
- THEN it MUST bind both canonical receipt refs into the promotion receipt.

### Requirement: VM shard receipts cannot mint passing decisions from caller-supplied flags
r[molten.evidence_gates.vm_shard_derived_decision_only] `molten test nixos-vm shard-run` MUST derive shard pass/fail decisions from verified VM execution observations and MUST NOT accept a caller-supplied `--claimed-decision` flag to mint a canonical `decision "pass"` receipt over synthetic fixture strings.

#### Scenario: Synthetic text cannot mint a passing VM shard receipt
- GIVEN a caller supplies raw fixture text without observed VM execution artifacts
- WHEN `shard-run` runs
- THEN it MUST reject the request or emit a non-passing/inconclusive diagnostic rather than `decision "pass"`.

#### Scenario: Real VM observations produce derived shard receipt
- GIVEN observed VM execution artifacts with verified canonical outcomes
- WHEN `shard-run` validates them
- THEN the emitted shard receipt MUST reflect the derived outcome without trusting caller-claimed status flags.

### Requirement: Flake checks validate canonical receipts and real repository artifacts
r[molten.evidence_gates.flake_checks_canonical_non_circular] Flake checks for traceability, drift, dogfood, and VM behavior MUST inspect canonical Preserves receipts rather than grepping rendered stdout/logs, MUST NOT pass by comparing a file to its own copy, and MUST accurately name unsigned-denial versus live-execution VM checks.

#### Scenario: Self-copy drift check is forbidden
- GIVEN a drift check verifying deterministic reproduction
- WHEN two outputs are compared
- THEN the outputs MUST come from independent executions rather than copying one output file to the other.

#### Scenario: Rendered log text cannot pass a flake check
- GIVEN a command emits `decision=pass` to stdout while its canonical receipt records denial
- WHEN the flake check validates the run
- THEN the check MUST fail closed based on the canonical receipt.

### Requirement: Source-gate consumers bind the executable's built workspace
r[molten.octet_source_gate_receipt_validation.spec.built_workspace_identity] Octet source-gate validation for node startup, node control, remote job admission, upgrade planning and rewrite upgrade plans MUST derive the expected Octet configuration and profile hashes from the workspace the executing binary was compiled from, MUST NOT read workspace files from the process working directory, and MUST keep denying receipts whose configuration does not match. Release promotion is not one of these consumers; it binds the candidate root it names.

#### Scenario: Packaged node validates outside a repository
- GIVEN a packaged executable running from a working directory that holds no repository
- WHEN a source-gate consumer validates a strict gate receipt for the executable's own Octet configuration
- THEN validation passes without reading `Cargo.toml` or `dylint.toml` from the working directory

#### Scenario: Foreign manifests in the working directory are ignored
- GIVEN a working directory holding another checkout's root `Cargo.toml` and `dylint.toml`
- WHEN a source-gate consumer validates a strict gate receipt for the executable's own Octet configuration, and then one for the working directory's configuration
- THEN the first passes and the second denies with a stale-configuration diagnostic

#### Scenario: Foreign configuration still denies
- GIVEN a strict gate receipt whose configuration hash differs from the executable's built configuration
- WHEN a source-gate consumer validates it from any working directory
- THEN validation denies with a stale-configuration diagnostic

#### Scenario: Unauthenticated packaged startup still denies
- GIVEN a packaged node root without an authenticated source binding, or with self-selected trust that names no immutable producer output
- WHEN normal startup runs outside a repository
- THEN startup denies before writing a startup receipt or lock, and reads no workspace file

### Requirement: Release promotion binds the candidate root it names
r[molten.octet_source_gate_receipt_validation.spec.candidate_workspace_identity] Release promotion MUST validate the Octet gate receipt's configuration and profile hashes against the root `Cargo.toml` and `dylint.toml` of the candidate root it names, the same tree whose source closure it checks, and MUST NOT use the configuration the promoting executable was compiled from. A receipt for any configuration other than the candidate's MUST deny.

#### Scenario: Candidate manifests differ from the promoter's
- GIVEN a candidate root whose root `Cargo.toml` or `dylint.toml` differs from those the promoting executable was built from, and a strict gate receipt for the candidate's configuration whose source closure matches the candidate
- WHEN release promotion validates the receipt
- THEN the Octet evidence passes

#### Scenario: Another configuration denies
- GIVEN a strict gate receipt whose source closure matches the candidate but whose configuration is the promoting executable's or a third configuration
- WHEN release promotion validates the receipt
- THEN the Octet evidence denies with a stale-configuration diagnostic
