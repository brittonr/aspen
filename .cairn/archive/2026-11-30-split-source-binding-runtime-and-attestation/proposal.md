## Why

Node startup admits `molten-node-source-binding-v1`, built by `nix/startup-source-binding.nix` and `scripts/produce-startup-source-binding.py`. That output embeds six `exportReferencesGraph` listings, a `build-closure` with the BLAKE3 NAR ref of every build input, and `candidate.drv`. Those store-path strings make Nix record 21,249 runtime references (9,160 of them `.drv` files), a 78.5 GiB runtime closure, measured 2026-11-30. At startup the node gate NAR-hashes every listed path, and every store that holds the binding must hold all 78.5 GiB. The production cohort's Cloud Hypervisor guests (40 GiB images, hosts with about 110–126 GiB free) cannot.

The review by `claude-fable-5-1` (2026-11-30) found that re-measuring the build closure on a node adds no trust beyond the operator's signature: every `nar_ref` comes from the same signed output. It only shows that the node's copy of the build inputs is intact. The one check that does not rest on the signer is an off-node reproducible rebuild on the approval host. Meanwhile a second, narrower profile, `molten-nix-guest-runtime-binding-v1`, is admitted. It is produced from the full output by an impure, `ldd`-based script (`scripts/make-guest-runtime-binding`), or derived in a second derivation (`nix/guest-runtime-binding.nix`).

On 2026-11-30 the operator chose to implement the long-term design before deploying the production cohort, so the campaign evidence runs once, on the new code-freeze commit.

## What Changes

- One hermetic derivation, `molten-nix-source-binding-v2`, writes two outputs that the operator signs with the source-signer key:
  - **`out`, the runtime binding**, shipped to nodes: `bin/`, policy, profile, gate cohorts and receipts, `binding.json`, and `runtime-closure`, the measured listing of the candidate's runtime closure. `binding.json` (schema `molten-node-source-binding-v2`) carries `provenance_ref`, the BLAKE3 of the attestation's `build-closure` bytes. It names no attestation store path and no build-time path. `outputChecks.out` refuses a reference to the attestation and to the candidate and gate derivations, and the producer refuses any reference to an unlisted build path.
  - **`attestation`, the build attestation**, never deployed: the six graphs, `build-closure`, `candidate.drv` and `attestation.json` (candidate, source, toolchain, policy and profile identities).
- Closure roles become profile-declared. The v2 runtime profile measures `candidate-runtime` only. `molten-nix-source-binding-v1` and `molten-nix-guest-runtime-binding-v1` are refused. `scripts/make-guest-runtime-binding`, `nix/guest-runtime-binding.nix` and `scripts/produce-guest-runtime-binding.py` are deleted.
- Node startup verifies the output signature, the trust selection, the retained bytes, the executing ELF, the gate cohorts and the Octet receipt. It requires the output's signed Nix closure to be exactly its runtime listing plus itself, and it NAR-measures every listed path. It records `node-source-binding-validation-v2` with the producer profile and `provenance_ref`. It never reads the build closure.
- A new approval-host command, `molten source-binding verify-attestation`, authenticates both outputs and requires `provenance_ref` to name the attestation's `build-closure` bytes. It checks that the attested candidate is the binding's, and NAR-measures every build path, which is the old per-node check, moved off the node. With `--rebuild` it also rebuilds the candidate derivation and requires bit-identical outputs.
- The Octet startup cohort writes its artifacts under the build directory, so the retained cohort no longer names its own store path.
- `checks.<system>.startup-source-binding-runtime-closure` requires that the runtime output's closure contains no `.drv`, equals its listing plus itself, and stays under a declared size bound.
- Every in-repo consumer moves to the runtime output: the NixOS modules (which refuse an attestation as `package`), the VM tests, the live-reliability campaign, `servicehostcohort`, the cohort recipe's `source_binding_ref`, and the docs.

## Impact

- **Files**:
  - `crates/molten-core/src/startup_binding/{mod.rs,lineage.rs,attestation.rs,tests.rs,lineage/tests.rs,attestation/tests.rs}`;
  - `src/node/source-binding/{mod.rs,admission.rs,attestation.rs,closure.rs,closure-cache.rs,process.rs,store.rs,tests.rs,pair-fixture.rs,pair-tests.rs}`, `src/node/daemon.rs`;
  - `src/cli/ops/sourcebinding.rs`, `src/main.rs`, `src/main/root.rs`, `src/main/root/parts/command/{p000,p001}/body.rs`;
  - `src/capability_qualification/tests.rs`, `src/reliability/service/recipe/{cohort.rs,cohorttests.rs}`, `src/reliability/import/intake/fixture.rs`, `tests/collaborationnative/producer/mod.rs`;
  - `nix/startup-source-binding.nix`, `nix/startup-source-binding-closure-check.nix`, `nix/startup-octet-cohort.nix`, `scripts/produce-startup-source-binding.py`, `config/startup-source-profile.ncl`, `flake.nix`;
  - `nix/modules/{molten.nix,molten-coordination.nix}`, `nix/molten-coordination-module-eval.nix`, `nix/vm-{multinode-check,molten-module,molten-coordination}.nix`, `nix/live-reliability/{campaign,profile}.nix`;
  - deleted: `nix/guest-runtime-binding.nix`, `scripts/make-guest-runtime-binding`, `scripts/produce-guest-runtime-binding.py`;
  - `docs/{nixos-service-module,node-state-filesystem-authority,architecture,distributed-testing,fabric-port-ownership,capability-qualification-report}.md`;
  - `.cairn/specs/{node-runtime,guest-runtime-source-profile}/spec.md`, through the deltas.
- **Testing**:
  - pure admission: v2 admits; v1 and guest profiles, a missing or malformed `provenance_ref`, a runtime listing that omits a loaded path, and an output that references the attestation or a derivation are refused;
  - the approval-host verifier accepts a good pair and rejects a mismatched `provenance_ref`, a tampered `build-closure` entry, a tampered store copy, an unsigned attestation and a runtime output that names its attestation;
  - the operator command, the cohort recipe and the module evaluation;
  - Nix: the binding package, the new closure-bound check, `checks.molten-coordination-module-eval`, `checks.nixos-vm-molten-coordination` and the full `nix flake check`;
  - Clippy, Octet, fmt, ignored-test accounting and strict Cairn.
- **Behaviour**: a new code-freeze commit is required, because the gate is compiled into the binary. Bindings and trust selections from v1 or the guest profile are refused and must be rebuilt and re-signed.
- **Non-claims**:
  - node admission does not prove that the binary was built from the attested inputs; that rests on the signature, or on the approval host's `--rebuild`;
  - the attestation verifier grants no startup admission and no production authority;
  - no onix-core change is made here.
