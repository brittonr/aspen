# Guest Runtime Source Profile Specification

## Purpose

Defines the `guest-runtime-source-profile` capability.

## Requirements

### Requirement: Guests admit the v2 runtime binding; the guest profile is retired
r[molten.startup_binding.guest_profile] Startup-binding admission MUST refuse the retired `molten-nix-guest-runtime-binding-v1` producer profile, and every other profile except `molten-nix-source-binding-v2`, as `UnsupportedProducer`. VM guests and hosts MUST admit the same v2 runtime binding.

#### Scenario: Retired guest profile is refused
- GIVEN a binding that uses `molten-nix-guest-runtime-binding-v1`
- WHEN admission runs
- THEN it MUST reject it as `UnsupportedProducer`.

#### Scenario: Unknown profile is rejected
- GIVEN a binding that uses any producer profile other than `molten-nix-source-binding-v2`
- WHEN admission runs
- THEN it MUST reject it as `UnsupportedProducer`.

### Requirement: The guest binding comes from the hermetic producer
r[molten.startup_binding.guest_producer] The binding a guest admits MUST be the runtime output of the hermetic `molten-nix-source-binding-v2` derivation, never a binding derived after the fact by an impure or `ldd`-based script. Its runtime closure MUST come from Nix's own reference graph of the candidate, record real NAR identities, and be input-addressed so that only the selected operator key's signature authenticates it.

#### Scenario: Guest output is the signed runtime output
- GIVEN the hermetic producer's runtime output and an operator key
- WHEN the operator signs it for a guest
- THEN the guest's trust selects that exact input-addressed output, and its closure is the candidate runtime closure.

### Requirement: Guest admission proves only the recorded runtime
r[molten.startup_binding.guest_admission] Guest admission MUST authenticate the selected producer and measure the exact declared runtime closure and the executing binary. It MUST NOT rely on a node-root cache for output authentication, executable identity, the output-closure check or gate validation. It MUST NOT claim build, compiler or gate closure paths, which the build attestation carries off-node.

#### Scenario: Runtime closure is measured
- GIVEN a guest runtime output and trust
- WHEN startup runs
- THEN it measures the runtime listing, refuses a loaded path missing from it, and records the attestation's `provenance_ref` rather than measuring the build closure.

### Requirement: Guest campaign evidence is bounded
r[molten.startup_binding.guest_campaign] A KVM guest campaign MUST retain the output, trust, runtime closure, kernel, initrd, schedule and observations. It MUST NOT promote runtime admission to verified build provenance or production authority unless the approval host has verified the attestation that the binding's `provenance_ref` names.

#### Scenario: Campaign is classified
- GIVEN a completed guest campaign
- WHEN evidence is retained
- THEN the receipt MUST include the runtime binding's non-claims and name its `provenance_ref`.
