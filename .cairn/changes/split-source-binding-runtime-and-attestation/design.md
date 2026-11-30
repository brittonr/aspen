## Context

`nix/startup-source-binding.nix` is a `runCommand` with six `exportReferencesGraph` inputs: the candidate's derivation closure, the candidate compiler, the candidate output, the Octet cohort's derivation closure, the gate compiler and the gate output. `scripts/produce-startup-source-binding.py` copied the six graph files into `$out`, NAR-hashed (BLAKE3) every path in their union into `build-closure`, and copied `candidate.drv`. Nix scans an output's bytes for the hashes of its inputs, so those strings became runtime references. Measured on 2026-11-30, the output had 21,249 references, 9,160 of them `.drv` files, and a 78.5 GiB closure.

At startup, `src/node/source-binding/mod.rs` parsed the trust file and `binding.json`, checked the retained policy, profile and `build-closure` bytes, measured the gate cohorts and `/proc/self/exe`, authenticated the output (`nix path-info`, a signature by the selected key, `nix store verify --sigs-needed 1`), ran the pure `molten_core::startup_binding::admit`, and then ran `closure.rs::validate`: the six graphs had to byte-match and cover the listing, and `nix hash path --type blake3` ran over every path in batches of 512. A cohort-local cache skipped only that last step after the first run. Every store that held the binding still had to hold the whole build closure. The production cohort's Cloud Hypervisor guests have 40 GiB images on hosts with about 110–126 GiB free, so they could not hold it.

The archived change `2026-11-21-add-guest-runtime-source-profile` admitted a second profile, `molten-nix-guest-runtime-binding-v1`, whose six graphs all held the runtime cohort. Two producers made it: the impure, `ldd`-based `scripts/make-guest-runtime-binding`, and `nix/guest-runtime-binding.nix`, which derived it from the full output. A guest output measured on leviathan still referenced the Octet cohort output (`molten-retained-startup-octet-cohort`), because Octet writes its `--artifact-dir` into `command.txt` and the cohort ran with `--artifact-dir $out/primary`.

Fable's trust analysis (`claude-fable-5-1`, 2026-11-30) states what each party can verify:

- **A node, by itself:** the output signature by the independently selected key; `binding.json` against the trust selection; the retained policy and profile bytes; the executing ELF bytes; the gate cohorts and the Octet receipt; and the NAR identity of every runtime path it will execute.
- **On the operator's signature:** that the binary was built from `source_ref`, `toolchain_ref` and the attested closure. Every `nar_ref` a node re-measured came from the same signed output, so per-node re-measurement proves only that the node's copy of the build inputs is uncorrupted, never that the binary came from those inputs.
- **Signer-independent:** only an off-node reproducible rebuild from `candidate.drv`, compared byte for byte. That belongs on the approval host, under "evidence precedes approval", not in startup.
- **Threat model:** a compromised signer defeats every option equally. A tampered node store is caught by measuring the executable and the runtime closure. A tampered build host is caught only by an independent rebuild.

## Decisions

### Decision: One hermetic derivation with a runtime output and an attestation output

**Choice:** `nix/startup-source-binding.nix` becomes `molten-node-source-binding-v2` with `outputs = [ "out" "attestation" ]` and `__structuredAttrs = true`. Structured attributes deliver each graph as path-info JSON in `.attrs.json` (the producer reads `$NIX_ATTRS_JSON_FILE`), and allow `outputChecks.out = { disallowedReferences = [ "attestation" ]; disallowedRequisites = [ candidate.drvPath gates.drvPath ]; }`.

- `out` holds `bin/` (every candidate binary), `policy`, `profile`, `primary/`, `library/`, both receipts, `binding.json`, `candidate-runtime-closure` and `runtime-closure`.
- `attestation` holds the six `<role>-closure` graphs, `build-closure` (unchanged schema `molten-measured-build-closure-v1`), `candidate.drv` and `attestation.json` (schema `molten-source-build-attestation-v1`). That manifest records the executable, source, toolchain, policy and profile refs, `build_closure_ref`, `derivation_ref`, and the candidate and derivation store paths.
- `binding.json` becomes schema `molten-node-source-binding-v2` with producer `molten-nix-source-binding-v2`. `dependencies_ref` is the BLAKE3 of `runtime-closure`, and the new `provenance_ref` is the BLAKE3 of the attestation's `build-closure`.

Before it exits, the producer scans every file in `$out` the way Nix scans references: each 32-character window of a nix-base32 run is looked up among the hashes of every graph path and of the attestation output. It fails if any referenced path is not in the runtime listing. So a reference to the attestation, to any `.drv` or to any other build path fails the build with a named path, not only at `outputChecks`.

**Rationale:** One derivation keeps both outputs from one evaluation of one source, so the attestation describes exactly the binding it accompanies, and the build stays hermetic. This replaces both the impure `ldd` script and the second derivation. Content addressing ties the pair together without a store-path reference: the runtime closure cannot pull in the attestation, and the attestation is still uniquely named.

### Decision: The Octet cohort writes under the build directory

**Choice:** `nix/startup-octet-cohort.nix` runs `cargo octet check --artifact-dir "$NIX_BUILD_TOP/octet/{primary,library}"` and the object-corpus receipt there, then copies both directories into `$out`.

**Rationale:** `command.txt` recorded the cohort's own store path, so any output that shipped the cohort referenced the gate output. The gate admits any `--artifact-dir` (`src/octet/parts/gate/p006`, `p007`), so the receipts and remediation plan are unchanged in kind. Without this, the runtime closure would be the binaries' closure plus the gate output.

### Decision: Closure roles are profile-declared; nodes measure `candidate-runtime` only

**Choice:** `molten_core::startup_binding::closure::Profile { file, schema, roles, admits_derivations }`, with:

- `BUILD`: `build-closure`, `molten-measured-build-closure-v1`, the six roles, derivations admitted;
- `RUNTIME`: `runtime-closure`, `molten-measured-runtime-closure-v1`, `["candidate-runtime"]`, derivations refused.

`closure::declared(producer_profile)` returns `RUNTIME` for `molten-nix-source-binding-v2` and `None` for anything else. `validate(closure, observed, profile)` checks the declared roles. `admit` accepts only the v2 profile and requires `provenance_ref` to be a content ref, so `molten-nix-source-binding-v1` and `molten-nix-guest-runtime-binding-v1` are `UnsupportedProducer`, and a v1 `binding.json` without `provenance_ref` fails to parse.

**Rationale:** The profile string alone used to decide what a binding claimed. Declaring the roles makes the non-claim explicit: a node checks what the binaries load, and nothing it cannot use. A clean cutover with no fallback keeps a single admitted shape.

### Decision: The signed Nix closure must equal the runtime listing

**Choice:** `nix path-info --json --recursive` replaces the single-path query in authentication. It returns every path of the output's recorded closure, and those references are part of the signed narinfo fingerprint. `closure::validate_output_closure` requires that closure, minus the output itself, to equal the measured listing exactly, refuses any `.drv` as `DerivationPath` and any other difference as `UnlistedReference`. This check runs on every start, before the cache.

**Rationale:** Nix records every input path whose hash occurs in the output's bytes. If a shipped binary loads (and so names) a path the listing omits, the output's closure holds that path, and startup refuses. The same holds for an output that names its attestation or a derivation. This is stronger than an `ldd` walk: it covers every embedded store reference, it is signed, and it needs no ELF parsing. The listing's paths are then NAR-measured. The cache key (now `molten-source-closure-cache-v2`) binds the profile's schema, file and graphs, and skips only that NAR rehash.

### Decision: Validation record v2 names the producer and the provenance

**Choice:** Startup records `node-source-binding-validation-v2` as (binding schema, producer profile, binding ref, executing ref, gate ref, `provenance_ref`).

**Rationale:** Downstream evidence can tell which provenance a runtime admission rests on without dereferencing the binding. The record name changes because its shape changed.

### Decision: Build-closure verification moves to an approval-host command

**Choice:** `molten source-binding verify-attestation --nix <abs> --public-key <key> --runtime <out> --attestation <attestation> [--rebuild] --out <file>`, implemented by `node_daemon::verify_source_attestation` over a small `Store` port. The live `process::Verifier` runs the same environment-cleared, offline `nix` used at startup; tests supply recorded facts over real retained bytes. In order, it:

1. authenticates both outputs by the key, and requires the runtime output's closure to be its listing;
2. reads `binding.json` and the retained runtime inputs;
3. re-reads the six attestation graphs against `build-closure`;
4. runs the pure `attestation::verify`: `provenance_ref` and the manifest's `build_closure_ref` must equal the BLAKE3 of the attestation's `build-closure` bytes, the candidate identities must match the binding, `derivation_ref` must match `candidate.drv`, the shipped `candidate-runtime` graph and NAR refs must equal the attested ones, and the derivation and candidate paths must be listed;
5. checks that the runtime and candidate `bin/molten` both hash to `executable_ref`;
6. NAR-measures every runtime path and every build path;
7. with `--rebuild`, runs `nix build --rebuild <derivation>^*`, which rebuilds the candidate and fails unless the outputs are bit-identical.

It writes `node-source-attestation-verification-v1` with the rebuild outcome and the non-claim `approval-evidence-only-no-startup-or-production-authority`, to a file that must not already exist.

**Rationale:** This is today's `closure::validate` logic, moved off the node to the one host that holds the build closure, plus the only signer-independent check. The command produces evidence; it does not admit anything.

### Decision: Consumers move to the runtime output; the cohort schema is unchanged

**Choice:**

- `flake.nix` drops `guestRuntimeBinding`. The VM checks and the live campaign use `startupSourceBinding` (its `out`), and `packages.molten-startup-source-attestation` exposes the attestation.
- `services.molten` refuses a package whose `outputName` is `attestation`, and `checks.molten-coordination-module-eval` asserts the refusal next to a positive control.
- `servicehostcohort` records `signed-nix-native-provenance-v2` with the attestation's `provenance_ref`.
- `molten.live-cohort.v1` keeps `source_binding_ref`: it is the BLAKE3 of the runtime `binding.json`, whose bytes name `provenance_ref`. A cohort test pins every grant and the policy to that ref and refuses a store path in its place.

**Rationale:** A node compares its admitted binding ref with the grant's `source_binding_ref` (`reliability/service/host/session.rs`), and that ref already commits to the attestation. Adding a second field would change onix-core's cohort document for no additional binding.

### Decision: A flake check bounds the runtime closure

**Choice:** `checks.<system>.startup-source-binding-runtime-closure` exports the runtime output's graph through structured attributes. It requires no `.drv`, no attestation path (compared by name, with the string context discarded so that the check never realizes the attestation), a closure equal to the listing plus the output, at most 64 paths, and at most 2 GiB of NAR bytes. It writes a report with the measured counts.

**Rationale:** `outputChecks` covers direct references to the attestation and the two root derivations. The check covers the whole closure, and makes size growth a failing check rather than a deployment surprise.

### Decision: The selected key is verified in the Nix client

**Choice:** Authentication keeps `nix store verify --sigs-needed 1` with `--option trusted-public-keys <selected key>` (and empty `extra-trusted-public-keys`, `secret-key-files` and `substituters`) as the cryptographic signature check. The name match in `nix path-info` output is only a pre-filter.

**Rationale:** On an unprivileged node user the daemon logs "ignoring the client-specified setting 'trusted-public-keys', because it is a restricted setting and you are not a trusted user". That warning concerns only the daemon's copy of the settings. In Nix 2.34.7, the verifier the trust file selects, `src/nix/verify.cc` builds its key set with `getDefaultPublicKeys()` (`src/libstore/keys.cc`, the client process's `trusted-public-keys` and `secret-key-files`). It checks each signature with `ValidPathInfo::checkSignature`, which runs `verifyDetached` over the path-info fingerprint in the client. It also exits with status 2 for an untrusted path, and `--sigs-needed 1` stops an `ultimate` (locally built) path from counting. A Rust re-implementation of the fingerprint check would duplicate this. `checks.nixos-vm-molten-coordination` proves the behavior as the `molten` user: the guest daemon does not trust the fixture key, the selected key verifies, a different key under the same name is refused as untrusted, and node startup refuses the binding.

## Risks / Trade-offs

- **New code-freeze commit.** The gate is compiled into `molten`, so R must be re-cut, campaign evidence re-run and the production-admission declaration re-approved. This was accepted by the operator decision.
- **Existing outputs and trust files.** v1 and guest outputs and their trust files stop admitting. The parent re-signs the v2 runtime output (and attestation) and regenerates the cohort's `source_binding_ref`.
- **Node provenance is signature-backed.** Node admission alone does not prove build provenance. The approval host must run `verify-attestation` (with `--rebuild` where its store holds the build inputs) before it signs or approves; the docs state this.
- **`dlopen` paths.** A path the binary loads dynamically without embedding its store path is not seen by Nix's scan or by the listing check. As before, a missing path fails closed at load time, not open.
- **Size bound.** The 2 GiB and 64-path bound must be raised by a reviewed change if the candidate's runtime dependencies grow.
