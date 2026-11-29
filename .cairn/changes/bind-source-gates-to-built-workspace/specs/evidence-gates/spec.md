# Evidence gates deltas

## ADDED Requirements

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
