# Aspen/Molten narrow claim-unit manifest (schema v1).
# Declares exclusive claim units, generated files (excluded from overlap),
# and shared-append files (multi-holder permitted).
{
  schema_version = 1,
  units = [
    "crates/*",
    "src/*",
    "tests/*",
    "workflows",
    "benchmarks",
    "checks/*",
    "verification/*",
    "docs",
    "scripts",
    "tools/*",
    ".cairn/changes/*",
  ],
  generated = [
    "Cargo.lock",
    "flake.lock",
    "build-plan.json",
    "molten-core-no-std-build-plan.json",
    "release-policy-build-plan.json",
    "crate-hashes.json",
    "cairn-policy/generated/*",
    "*.generated.toml",
    "*.generated.json",
  ],
  shared_append = [
    "Cargo.toml",
    "flake.nix",
    "src/lib.rs",
    "crates/*/src/lib.rs",
  ],
} | {
  schema_version | std.contract.from_predicate (fun value => value == 1),
  units | Array String,
  generated | Array String,
  shared_append | Array String,
}
