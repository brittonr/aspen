## Why

Agent instructions repeat workspace and CI facts but cannot prevent drift. Treat agent context as a measured input, and enforce stable release-build invariants in CI before pruning the duplicated guidance.

## What Changes

- Inventory documentation and guidance, with archived records distinguished from live instructions.
- Add fail-closed CI checks and fixtures for Cargo release overflow and new protected Rust lint suppressions.
- Run preregistered, blinded ablations on CI correctness and membership effect uncertainty. Retain only justified default instructions while preserving normative and historical documents.

## Impact

- `AGENTS.md`, existing CI coverage audit, focused test fixtures, and audit evidence. No production or deployment change.
