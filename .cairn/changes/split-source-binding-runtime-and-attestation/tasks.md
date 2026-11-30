## Phase 1: Pure admission and attestation (P1)

- [x] [serial] Add `Binding.provenance_ref`, schema `molten-node-source-binding-v2`, producer `molten-nix-source-binding-v2`, profile-declared closure roles (`closure::Profile`, `BUILD`, `RUNTIME`, `declared`), and `validate_output_closure`; refuse the v1 and guest profiles. r[molten.startup_binding.runtime_profile] r[molten.startup_binding.runtime_closure] r[molten.startup_binding.guest_profile]
- [x] [serial] Add the pure `startup_binding::attestation::verify` with positive and negative tests. r[molten.startup_binding.attestation_verification]

## Phase 2: Node shell, operator command and consumers (P2)

- [x] [serial] Measure only the declared runtime closure at startup, require the signed Nix closure to equal the listing, record `node-source-binding-validation-v2`, and key the cache on the profile. r[molten.startup_binding.runtime_closure] r[molten.startup_binding.validation_record] r[molten.startup_binding.guest_admission]
- [x] [serial] Add `molten source-binding verify-attestation` over a `Store` port, with good-pair, mismatched `provenance_ref`, tampered entry, tampered store copy, unsigned and attestation-reference tests. r[molten.startup_binding.attestation_verification]
- [x] [parallel] Move consumers: `servicehostcohort` (`signed-nix-native-provenance-v2`), the cohort recipe test, the capability fixture, the modules (attestation refused as `package`), the VM tests, the live campaign and the docs. r[molten.startup_binding.runtime_profile]

## Phase 3: Producer, checks and validation (P3)

- [x] [serial] Make `nix/startup-source-binding.nix` a two-output structured-attrs derivation with `outputChecks.out`, rewrite the producer, write Octet artifacts under the build directory, delete the guest producers, and add `checks.startup-source-binding-runtime-closure`. r[molten.startup_binding.producer] r[molten.startup_binding.guest_producer]
- [x] [serial] Repair the Octet findings in the new files (`non_trait_imports`, `path_segment_repetition`, `module_file_count`, `unbounded_collection_growth`), then build the binding, measure both outputs, and run the full validation set. r[molten.startup_binding.producer]
- [x] [serial] Show that `nix store verify` checks the selected key in the client for an unprivileged gate, and refuse a signature named like the selected key but made by a different secret key in `checks.nixos-vm-molten-coordination`. r[molten.startup_binding.authentication]

## Verification (2026-11-30, SplitBinding)

All runs were on leviathan via `aremote`.

- `cargo test -p molten-core --lib candidacy`: 12 passed.
- `cargo test -p molten --lib source_binding`: 13 passed. `cargo test -p molten --bin molten source_binding`: 1 passed.
- `cargo octet check --artifact-dir target/octet` (all members): **not clean**. It reported findings in the new files, listed in the unchecked task above.
- Not yet run: Clippy, the cohort recipe tests, fmt check, ignored-test accounting, the Cairn gates, any Nix build (binding package, closure check, module eval, VM coordination), the output measurements, and the full `nix flake check`.

## Verification (2026-11-30, SplitBindingFinish)

All builds and tests ran on leviathan via `aremote` and `anix`. Cairn and `cargo fmt` ran locally.

- **Octet repair, no behavior change.**
  - `src/node/source-binding/` holds 7 files. `approval/attestation.rs` and `tests/{tests,split-fixture,split-tests}.rs` are `#[path]`-mounted, and `tests/` keeps the fixture-caller guard's test-path rule.
  - Production imports are qualified, and `read_binding` became `read_retained`.
  - The three test files and the exported attestation API carry reasoned `tigerstyle` allows.
  - The fixture's graph records are reserved before the loop.
  - Clippy's `needless_question_mark` in the two `open` implementations is fixed.
- **Signature check.**
  - In Nix 2.34.7, the verifier the trust selects, `nix store verify` builds its keys with `getDefaultPublicKeys()` from the client's settings. It checks signatures with `ValidPathInfo::checkSignature` → `verifyDetached` in the client, and exits with status 2 for an untrusted path. The daemon's "ignoring the client-specified setting" warning concerns only its own copy. No Rust fingerprint check was added (see design.md).
  - `checks.nixos-vm-molten-coordination` now runs the following as `molten`:
    - The guest daemon does not trust the fixture key.
    - `store verify` with the selected key passes and prints the warning.
    - A freshly generated key under the same name is refused ("is untrusted").
    - `molten node run` with that key selected fails with "source verifier denied", and passes with the real trust.
- `cargo fmt --check`: clean.
- `cargo clippy --workspace --all-targets -- -D warnings`: clean.
- `cargo octet check --artifact-dir target/octet` (all members): clean, 0 findings.
- `cargo test -p molten-core --lib candidacy`: 12 passed.
- `cargo test -p molten --lib -- source_binding service::recipe`: 34 passed (source binding, split outputs and cohort recipe).
- `cargo test -p molten --bin molten source_binding`: 1 passed.
- `scripts/test_ci_coverage.py` passed 41 tests. `ci-coverage.py ignored-tests`, `hegel-coverage` and `nextest-scope` passed.
- Strict `cairn validate`: valid. The proposal, design and tasks gates: PASS.
- One `anix build` produced the binding package (`out` and `attestation`) and `checks.startup-source-binding-runtime-closure`.
  - **Runtime output:** 8 paths, 373,336,912 NAR bytes (356 MiB) and 0 `.drv`. The output itself is 162,731,688 bytes; the rest is `rust_molten`, glibc, gcc-lib, libgcc, libidn2 and libunistring. The 2 GiB / 64-path bound holds, so it is unchanged.
  - **Attestation:** 7,200,544 NAR bytes. It stays on the build host, and its own closure is 21,250 paths, 9,160 `.drv` and 84,153,241,152 bytes.
- `checks.molten-coordination-module-eval` and `checks.nixos-vm-molten-coordination`: built.
- `anix flake check -L --keep-going`: the only failure was `checks.x86_64-linux.inherited-tracey-debt` ("guard referenced output differs from evidence/tracey/inherited-debt-baseline.json (1274)").
  - Cause: the `guest_producer` `impl` marker moved from the extensionless, unscanned `scripts/make-guest-runtime-binding` into `nix/startup-source-binding.nix`.
  - Fix: `referenced` is now 1,275 in the baseline `.ncl`, and the `.json` was regenerated with `nickel export`. The uncovered list is unchanged.
  - Rerun: `checks.inherited-tracey-debt` and `checks.cairn-validate-strict` pass.
