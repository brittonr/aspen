## ADDED Requirements

### Requirement: Explicit workspace release overflow settings

r[molten.project.explicit_cargo_release_overflow] The workspace release gate MUST require an explicit `overflow-checks = true` Cargo release package entry for each workspace member, independently of the Nix release derivation check. A wildcard or disabled entry MUST NOT satisfy the explicit entry requirement.

#### Scenario: A new workspace member omits its release entry

- GIVEN a workspace with release profile checks enabled for its existing members
- WHEN the coverage audit sees a workspace member without an explicitly enabled release entry
- THEN it rejects that member with a package-specific diagnostic.
