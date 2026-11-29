# Cairn policy provenance

The local lifecycle policy is vendored from the reviewed Cairn source revision `965591480848b144bd7e4e7288d3c17675f2ea31`, the same revision as the root flake's `cairn-validator` input (see [single governance pins](../docs/reproducible-dependencies.md#single-governance-pins)).

`contracts.ncl`, `lifecycle-store-contracts.ncl`, `nominal-evidence-identities.ncl`, `structured-lifecycle-contracts.ncl` and every fixture except `fixtures/valid-with-exemption.ncl` are byte-identical to `cairn-policy/` at that revision. `default.ncl` starts from the same revision's copy, with these local ports of Molten's policy content:

- the `cairn-default` traceability profile uses `.cairn/specs` requirement roots and `src`, `tests`, `crates`, `docs`, and `scripts` evidence roots (`crates` holds the workspace crates, including the `no_std` kernels, whose `r[impl]`/`r[verify]` markers moved out of `src/`);
- the `fabric-transport` and `adopt-artifact-binding-and-semantic-effects` traceability profiles are local;
- the stack-provenance and function-address gates use Molten boundary text; their accepted Valence policy hashes are upstream's reviewed digests, which equal the BLAKE3 of that revision's `cairn-policy/generated/stack-provenance-authentication-profile.json` and `cairn-policy/generated/function-address-authentication-profile.json` exports;
- `runtime_evidence_policy.aggregation_profiles` lists `smoke`, `release`, and `dogfood`;
- five `evidence .* validate` receipt schemas are local.
- `fixtures/valid-with-exemption.ncl` overrides `exemptions` with `| force`, because the upstream fixture merges a one-element array into `default.ncl`'s `exemptions = []`, which Nickel 1.17.0 rejects as an array merge conflict.

`checks.governance-pins` rejects a placeholder or unbound accepted policy hash and hashes every policy-export digest and the Valence integrity receipt hash against the pinned `cairn-validator` source.

Note: `cairn policy export` writes evaluator scratch under `target/`. If `target` is a symlink, replace it with a real directory for the export, then restore the symlink.

The generated file `generated/cairn-policy.json` is the runtime input; `checks.contract-export-drift-gate` requires it to equal `nickel export cairn-policy/default.ncl`. When the Cairn pin moves, re-vendor from the new reviewed revision, reapply the ports above, re-export, then run lifecycle validation, lifecycle gates, and traceability checks.
