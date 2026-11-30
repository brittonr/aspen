# Node Runtime deltas

## MODIFIED Requirements

### Requirement: Producer measures exact executed build into a runtime binding and a build attestation
r[molten.startup_binding.producer] The producer MUST execute a reviewed same-source Nix candidate and Octet build profile in one hermetic derivation with two outputs. The build attestation MUST bind measured compiled executable bytes, source, the complete build input closure with a BLAKE3 NAR identity for every path, actual toolchain, policy, profile and the candidate derivation. The runtime binding MUST bind the same executable, policy, profile and complete retained gate cohorts, the measured candidate runtime closure, and the attestation's `build-closure` bytes by content as `provenance_ref`. The runtime binding MUST NOT reference the attestation or any derivation or build-time path. The producer MUST NOT substitute package version or matching caller references for those measurements.

#### Scenario: Executed candidate produces a runtime binding and its attestation
- GIVEN one immutable source selected for both actual candidate compilation and real Octet runs
- WHEN the producer executes its strict gate and measures the realized outputs
- THEN the runtime output holds a versioned detached binding that identifies exact bytes without embedding an executable selfhash
- AND the attestation output holds the measured build closure that the binding's `provenance_ref` names.

#### Scenario: Runtime output stays free of build paths
- GIVEN the produced runtime output
- WHEN Nix registers its references and the closure-bound check reads its closure
- THEN the closure is the measured runtime listing plus the output, contains no derivation and no attestation, and stays under the declared bound.

#### Scenario: Strict gate does not pass
- GIVEN real Octet artifacts whose strict gate denies or whose files cannot be read
- WHEN the producer runs
- THEN no admissible passing producer output is emitted.

### Requirement: Independent producer authentication of the runtime binding
r[molten.startup_binding.authentication] Fresh startup MUST authenticate the selected runtime output against an independently selected full public key authorized for the reviewed producer profile, verify actual content and the actual executing candidate, and MUST reject unsigned, synthetic, stale, tampered, wrong-candidate and evidence-self-trusted output. Nix local-build or content-addressed trust alone MUST NOT suffice. Startup MUST NOT need, read or measure the build closure.

#### Scenario: Experimental real positive control
- GIVEN an actual successfully executed producer runtime output and a separately provisioned explicitly experimental signer selected independently of evidence
- WHEN normal startup authenticates and measures that exact executable and its declared runtime closure
- THEN source admission can pass without claiming production operator approval or compiler correctness.

#### Scenario: Self-trust is not authority
- GIVEN a binding carrying its own key or only local-build/content-addressed trust
- WHEN fresh startup evaluates authentication
- THEN startup rejects before destructive restart preparation, lifecycle writes or activation and preserves lock and prior evidence.

#### Scenario: A signature named like the selected key is not enough
- GIVEN a runtime output whose only signature carries the selected key's name but was made by a different secret key, and a gate running as an unprivileged, non-trusted Nix user
- WHEN fresh startup authenticates the output
- THEN the signature is verified against the selected public key in the verifier client, not by the daemon's configuration, and startup rejects.

## ADDED Requirements

### Requirement: The v2 runtime profile binds its attestation by content
r[molten.startup_binding.runtime_profile] Startup-binding admission MUST accept only binding schema `molten-node-source-binding-v2` with producer profile `molten-nix-source-binding-v2`, and MUST require `provenance_ref` to be a BLAKE3 content ref. A binding without `provenance_ref`, with a malformed one, or with producer `molten-nix-source-binding-v1` or `molten-nix-guest-runtime-binding-v1` MUST be refused. The profile MUST declare which measured closure a node checks, and the v2 profile MUST declare the `candidate-runtime` role only. Cohort and grant source-binding refs MUST name the runtime binding's content, never a store path.

#### Scenario: v2 admits
- GIVEN a v2 runtime binding with a content-ref `provenance_ref` and otherwise valid identities
- WHEN admission runs
- THEN it accepts and selects the runtime closure profile.

#### Scenario: Retired or incomplete bindings are refused
- GIVEN a binding with a v1 or guest producer profile, or with a missing or malformed `provenance_ref`
- WHEN admission runs
- THEN it refuses as an unsupported producer, an invalid identity or an unparseable binding.

### Requirement: Nodes measure exactly the declared runtime closure
r[molten.startup_binding.runtime_closure] Startup MUST read the runtime binding's measured runtime closure, require its graph to match the retained graph bytes, require the output's signed Nix closure to equal that listing plus the output itself, and NAR-measure every listed path. A closure path the listing omits, a reference to the build attestation, and any derivation MUST be refused. A cohort-local cache MAY skip only the repeated NAR rehash of an exact, previously measured runtime closure.

#### Scenario: Exact runtime closure admits
- GIVEN a signed runtime output whose Nix closure is its listing plus itself and whose listed NAR identities match
- WHEN startup measures it
- THEN the runtime closure check passes.

#### Scenario: Omitted, attestation or derivation references are refused
- GIVEN a signed runtime output whose closure contains a loaded path missing from the listing, the attestation output, or a `.drv`
- WHEN startup measures it
- THEN startup refuses with `UnlistedReference` or `DerivationPath`.

### Requirement: The validation record names its provenance
r[molten.startup_binding.validation_record] Accepted source admission MUST record `node-source-binding-validation-v2` with the binding schema, the producer profile, the binding, executing and gate refs, and `provenance_ref`.

#### Scenario: Record names producer and provenance
- GIVEN an admitted v2 runtime binding
- WHEN startup records its validation
- THEN the record names `molten-nix-source-binding-v2` and the binding's `provenance_ref`.

### Requirement: The approval host verifies the build attestation
r[molten.startup_binding.attestation_verification] An operator command on the approval host MUST authenticate both the runtime output and the attestation by the selected key. It MUST require `provenance_ref` and the attestation manifest to name the BLAKE3 of the attestation's `build-closure` bytes, and require the attested candidate, source, toolchain, policy, profile, derivation and runtime listing to match the binding. It MUST check both executables against the binding, and NAR-measure every runtime and build path. When asked, it MUST rebuild the candidate derivation and require bit-identical outputs. Its record MUST be approval evidence only, granting no startup admission or production authority, and a denied verification MUST write no record.

#### Scenario: A good pair verifies
- GIVEN a signed runtime output and its signed attestation whose identities agree
- WHEN the approval host runs the verifier, with and without a rebuild
- THEN it writes a verification record that names the binding, `provenance_ref` and the rebuild outcome.

#### Scenario: A mismatched or tampered attestation is rejected
- GIVEN a binding whose `provenance_ref` names other bytes, a tampered `build-closure` entry, a store copy whose NAR differs, an unsigned attestation, a runtime output that names its attestation, or a rebuild that differs
- WHEN the approval host runs the verifier
- THEN it rejects and writes no record.
