## Why

Agent instructions repeat workspace and CI facts but cannot prevent drift. Treat agent context as a measured input, and enforce stable release-build invariants in CI before pruning the duplicated guidance.

## What Changes

- Inventory documentation and guidance, with archived records distinguished from live instructions.
- Add a fail-closed CI check and fixture tests for release overflow checks on every workspace package.
- Run a preregistered blinded ablation of default agent context on a CI correctness task; retain only justified default instructions while preserving normative and historical documents.

## Impact

- `AGENTS.md`, existing CI coverage audit, focused test fixtures, and audit evidence. No production or deployment change.
