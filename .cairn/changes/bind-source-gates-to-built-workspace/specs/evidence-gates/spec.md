# Evidence gates deltas

## ADDED Requirements

### Requirement: Source-gate consumers bind the executable's built workspace
r[molten.octet_source_gate_receipt_validation.spec.built_workspace_identity] Octet source-gate validation for node startup, node control, remote job admission, upgrade planning and release promotion MUST derive the expected Octet configuration and profile hashes from the workspace the executing binary was compiled from, MUST NOT read workspace files from the process working directory, and MUST keep denying receipts whose configuration does not match.

#### Scenario: Packaged node validates outside a repository
- GIVEN a packaged executable running from a working directory that holds no repository
- WHEN a source-gate consumer validates a strict gate receipt for the executable's own Octet configuration
- THEN validation passes without reading `Cargo.toml` or `dylint.toml` from the working directory

#### Scenario: Foreign configuration still denies
- GIVEN a strict gate receipt whose configuration hash differs from the executable's built configuration
- WHEN a source-gate consumer validates it from any working directory
- THEN validation denies with a stale-configuration diagnostic

#### Scenario: Unauthenticated packaged startup still denies
- GIVEN a packaged node root without an authenticated source binding, or with self-selected trust that names no immutable producer output
- WHEN normal startup runs outside a repository
- THEN startup denies before writing a startup receipt or lock, and reads no workspace file
