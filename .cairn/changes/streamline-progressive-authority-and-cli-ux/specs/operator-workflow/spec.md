## ADDED Requirements

### Requirement: Primary aspen CLI consolidates into ten predictable nouns with read-only status while preserving molten compatibility
r[molten.operator_workflow.consolidated_cli_and_readonly_status] Aspen's primary public CLI binary (`aspen` in `crates/molten-cli`) MUST organize user and operator workflows into at most ten top-level nouns (`dev`, `node`, `cluster`, `actor`, `dataspace`, `world`, `blob`, `trace`, `verify`, `policy`), MUST expose `aspen dev build` invoking the pinned Mantle producer with verified bundle readback, MUST exclude all `*Fixture*` and internal conformance/soak runners (which reside in `crates/molten-harness`), and MUST make `status` strictly read-only through a read-only `NodeStateView` capability performing zero filesystem or ledger writes. Simultaneously, the `molten` compatibility entrypoint MUST preserve all accepted literal `molten reliability` (including `evidence-bundle`, `verify-evidence-bundle`, `verify-policy-evidence`, and `verify-production-policy`), `molten dogfood local-node`, and `molten test` (`catalog`, `remote`, `envelope`, `nixos-vm`, `artifact`) command contracts intact until a separate compatibility-removal change.

#### Scenario: Read-only status succeeds against a read-only state root and aspen exposes dev build with zero fixtures
- GIVEN a live or stopped node whose state root is opened read-only and the compiled `aspen` primary CLI binary
- WHEN an operator executes `aspen node status` and inspects the full `aspen` CLI help tree
- THEN `status` emits canonical readback with zero filesystem/ledger mutations, at most ten top-level nouns appear including `dev build`, and zero `*Fixture*` commands exist in `aspen`.

#### Scenario: Preserved molten compatibility binary retains accepted literal verification and test entrypoints
- GIVEN the compiled `molten` compatibility binary after C5
- WHEN a caller invokes `molten reliability verify-policy-evidence`, `molten dogfood local-node`, or `molten test catalog list`
- THEN CLI parsing succeeds and routes to the real underlying verifier/checker (rejecting invalid or dynamic evidence at the verifier boundary rather than failing CLI argument parsing).

#### Scenario: Attempting a write through NodeStateView fails at compile time
- GIVEN a status command handler typed against read-only `NodeStateView`
- WHEN a negative compile-fail test attempts to append a ledger receipt or acquire a write lock through `NodeStateView`
- THEN compilation fails closed.

### Requirement: Local dev loop builds via Mantle and runs a real multi-node mesh in under two seconds with bounded Nickel cluster init
r[molten.operator_workflow.dev_cluster_and_embedded_nickel] Aspen MUST provide `dev build`, `dev up --nodes N`, `dev deploy`, and `dev down` launching a real N-node local Iroh + Raft + federated dataspace + Wasmtime 49 cluster in under two seconds from an unsigned dev build via a separate dev-only startup entry point (`dev-ephemeral-startup-receipt-v1`) on an explicit dev-only listener with isolated roots and keyrings, while leaving production `node run`/`node serve` signed startup enforcement unchanged. Production `cluster init <topology.ncl>` MUST invoke the bounded `nickel-eval` worker (`https://seed.radicle.garden/z21miuQLqLwe1HkaMu2mEZy5fdG9F.git`, migrating in-process only if upstream proves equivalent hard evaluation limits) to compile topology and policy manifests in one command.

#### Scenario: Developer builds an aspen-sdk actor via dev build and runs it on a 3-node dev cluster
- GIVEN an unsigned local build and the `<50 LOC` `aspen-sdk` reference actor
- WHEN the developer runs `dev build` (verifying Mantle bundle readback), `dev up --nodes 3`, and `dev deploy`
- THEN `dev build` emits a verified Mantle bundle, all three nodes form a live local Iroh mesh in under two seconds emitting `dev-ephemeral-startup-receipt-v1`, and the deployed actor serves invocations.

#### Scenario: Unbounded or malformed Nickel topology fails closed in cluster init
- GIVEN a `.ncl` topology manifest containing contract violations or exceeding the bounded `nickel-eval` worker's step/memory limits
- WHEN `cluster init` evaluates it
- THEN evaluation fails closed with a structured diagnostic and writes no partial state.
