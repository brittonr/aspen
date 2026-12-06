## ADDED Requirements

### Requirement: Explicit workspace release overflow settings

r[molten.project.explicit_cargo_release_overflow] The workspace release gate MUST require an explicit `overflow-checks = true` Cargo release package entry for each workspace member, independently of the Nix release derivation check. A wildcard or disabled entry MUST NOT satisfy the explicit entry requirement.

#### Scenario: A new workspace member omits its release entry

- GIVEN a workspace with release profile checks enabled for its existing members
- WHEN the coverage audit sees a workspace member without an explicitly enabled release entry
- THEN it rejects that member with a package-specific diagnostic.

### Requirement: Safety lint suppression ratchet

r[molten.project.safety_suppression_ratchet] The workspace source gate MUST reject Rust `allow` and `expect` attributes for protected Tiger Style lints that exceed the reviewed per-path and per-lint inventory. Conditionally attached lint attributes MUST be checked regardless of feature selection. A lint absent from the inventory has zero allowance.

#### Scenario: A conditional attribute adds a suppressed lint

- GIVEN a Rust workspace with a reviewed safety-lint suppression inventory
- WHEN a change adds a protected `allow` or `expect` inside a conditional attribute beyond its path's allowance
- THEN the source gate rejects the path and lint without requiring the feature to be enabled.
