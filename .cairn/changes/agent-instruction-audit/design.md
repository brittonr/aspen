## Context

Instructions currently repeat Cargo and CI state and require manual registration. The baseline root guide is captured at a committed revision, independent of local user edits.

## Decisions

- Reuse the existing Python coverage audit and its Nix check. Derive workspace membership from the existing reader and require an explicit effective release overflow setting per package.
- Enumerate protected `allow` and `expect` directives using Rust syntax. Compare per-file/lint counts with a reviewed inventory; missing allowances are zero. Keep existing debt visible rather than making it an implicit exception.
- Test agent-default context using immutable text-only experimental Git snapshots. Disclose exact file exposures; separate patch grading from experiment assignment.
- Keep behavioral requirements and historical receipts independent of default agent guidance. Treat a result from one task as one bounded observation, not permission to alter the product contract.
