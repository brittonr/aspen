# Hermetic no_std checks for `molten-core` and all 17 Tier-1 no_std kernel crates.
{
  pkgs,
  system,
  unit2nix,
  ws,
  mkUnit2nixWorkspace,
  sourceForConfigChecks,
}:
let
  # r[impl molten.testing.molten_core_no_std_ci_gate]
  # molten-core's no_std profile resolves its own unit graph, so dependency features come from
  # exactly `--no-default-features --features executable-extents` and are never unified with the
  # std consumers in build-plan.json. Regenerate with
  #   unit2nix -p molten-core --no-default-features --features executable-extents \
  #     -o molten-core-no-std-build-plan.json
  moltenCoreNoStdPlanPath = ../../molten-core-no-std-build-plan.json;
  moltenCoreNoStdPlan = builtins.fromJSON (builtins.readFile moltenCoreNoStdPlanPath);
  moltenCoreNoStdPlanAdmitted =
    let
      crates = moltenCoreNoStdPlan.crates;
      root = crates.${moltenCoreNoStdPlan.workspaceMembers."molten-core"};
      # Proc macros and their own dependencies run on the host; the rest is linked into molten-core.
      normalDependencyIds =
        packageId:
        builtins.map (dep: dep.packageId) (
          builtins.filter (dep: !(crates.${dep.packageId}.procMacro or false)) (
            crates.${packageId}.dependencies or [ ]
          )
        );
      closeOver =
        packageIds:
        let
          next = pkgs.lib.unique (packageIds ++ builtins.concatMap normalDependencyIds packageIds);
        in
        if builtins.length next == builtins.length packageIds then packageIds else closeOver next;
      linkedCrates = builtins.map (packageId: crates.${packageId}) (closeOver moltenCoreNoStdPlan.roots);
      stdEnabledCrates = builtins.filter (crate: builtins.elem "std" crate.features) linkedCrates;
      dependencyNames = builtins.map (dep: dep.externCrateName) root.dependencies;
    in
    pkgs.lib.assertMsg (
      moltenCoreNoStdPlan.roots == [ moltenCoreNoStdPlan.workspaceMembers."molten-core" ]
      && root.features == [ "executable-extents" ]
      && !(builtins.elem "basalt" dependencyNames)
      && builtins.elem "kamacite_core" dependencyNames
      && stdEnabledCrates == [ ]
    ) "molten-core no_std plan must resolve --no-default-features --features executable-extents with kamacite_core linked no_std and no std feature in its linked closure";
  moltenCoreNoStdWs = mkUnit2nixWorkspace {
    enableKache = false;
    resolvedJson = moltenCoreNoStdPlanPath;
  };
  moltenCoreNoStdExtents = moltenCoreNoStdWs.workspaceMembers."molten-core".build;
  # `--no-default-features` alone: the same no_std unit graph without the executable-extents cfg.
  moltenCoreNoStdBareWith =
    crateArgs:
    (moltenCoreNoStdExtents.override (_old: { features = [ ]; } // crateArgs)).overrideAttrs (_old: {
      CARGO_CFG_FEATURE = "";
    });
  moltenCoreNoStdBare = moltenCoreNoStdBareWith { };
  # Inject one ambient-std import into a no_std module; the gate must reject it at compile time.
  moltenCoreNoStdProbe =
    probe:
    pkgs.testers.testBuildFailure (moltenCoreNoStdBareWith {
      postPatch = ''
        test -f src/codec.rs
        printf '\n#[allow(unused_imports)]\n%s\n' ${pkgs.lib.escapeShellArg probe} >> src/codec.rs
      '';
    });

  # r[impl molten.project.tier1_no_std_kernel_crates]
  # Each extracted no_std kernel resolves its own unit graph (`unit2nix -p <crate>`), so its
  # dependency features (serde, blake3) are never unified with the std consumers in
  # build-plan.json. Regenerate with `scripts/no-std-kernel-plans.sh`, which also records the
  # BLAKE3 of every resolution input (workspace manifest and lock, `.cargo/config.toml`,
  # `rust-toolchain.toml`, and the manifests of the kernel's path-dependency closure).
  noStdKernels = {
    # r[impl molten.authority.no_std_capability_authority_kernel]
    "molten-capability-authority-core" = {
      # molten-core (no default features) supplies the nominal reference domains;
      # molten-preserves-core supplies canonical packed values and BLAKE3 identity;
      # kamacite-core (no default features) supplies canonical fleet domain types.
      linkedAllowlist = [
        "arrayref"
        "arrayvec"
        "artifact-auth-core"
        "artifact-binding-core"
        "blake3"
        "cfg-if"
        "choregraph-history"
        "constant_time_eq"
        "content-identity-core"
        "cpufeatures"
        "itoa"
        "kamacite-core"
        "memchr"
        "molten-core"
        "molten-preserves-core"
        "schema-identity-core"
        "schema-migration-core"
        "serde"
        "serde_core"
        "serde_json"
        "transactional-reconciliation-core"
        "zmij"
      ];
      compileProbeModule = "src/actions/usage.rs";
      sourceProbeModule = "src/denial.rs";
    };
    # r[impl molten.catalog.no_std_catalog_upgrades_and_policy_kernel]
    # molten-preserves-core supplies packed values and BLAKE3 identity; the retention,
    # evidence-proof, and protocol-session kernels supply the parsers the catalog, secret, and
    # upgrade kernels call directly.
    "molten-catalog-upgrades-core" = {
      linkedAllowlist = [
        "arrayref"
        "arrayvec"
        "blake3"
        "block-buffer"
        "cfg-if"
        "constant_time_eq"
        "cpufeatures"
        "crypto-common"
        "curve25519-dalek"
        "digest"
        "ed25519"
        "ed25519-dalek"
        "generic-array"
        "itoa"
        "kamacite-core"
        "memchr"
        "molten-evidence-proof-core"
        "molten-preserves-core"
        "molten-protocol-session-core"
        "molten-retention-core"
        "serde"
        "serde_core"
        "serde_json"
        "sha2"
        "signature"
        "subtle"
        "typenum"
        "zmij"
      ];
      compileProbeModule = "src/failure.rs";
      sourceProbeModule = "src/peering/mod.rs";
    };
    "molten-composition-core" = {
      linkedAllowlist = [ ];
      compileProbeModule = "src/judgment.rs";
      sourceProbeModule = "src/vocabulary.rs";
    };
    # r[impl molten.coordination.no_std_coordination_and_registry_kernel]
    "molten-coordination-core" = {
      # molten-preserves-core supplies canonical content-ref checks and BLAKE3 identity.
      linkedAllowlist = [
        "arrayref"
        "arrayvec"
        "blake3"
        "cfg-if"
        "constant_time_eq"
        "cpufeatures"
        "molten-preserves-core"
      ];
      compileProbeModule = "src/timing/time.rs";
      sourceProbeModule = "src/record/tokens.rs";
    };
    # r[impl molten.runtime_spine.no_std_dataspace_and_service_fsm_kernels]
    "molten-dataspace-core" = {
      linkedAllowlist = [
        "arrayref"
        "arrayvec"
        "blake3"
        "cfg-if"
        "constant_time_eq"
        "cpufeatures"
        "molten-preserves-core"
        "molten-runtime-admission-core"
        "serde"
        "serde_core"
      ];
      compileProbeModule = "src/value.rs";
      sourceProbeModule = "src/dataspace/turns.rs";
    };
    # r[impl molten.evidence_gates.no_std_evidence_proof_kernel]
    # molten-preserves-core supplies the canonical packed values and BLAKE3 identity;
    # ed25519-dalek supplies no_std receipt signature verification; kamacite-core (no default
    # features) supplies canonical fleet domain types.
    "molten-evidence-proof-core" = {
      linkedAllowlist = [
        "arrayref"
        "arrayvec"
        "blake3"
        "block-buffer"
        "cfg-if"
        "constant_time_eq"
        "cpufeatures"
        "crypto-common"
        "curve25519-dalek"
        "digest"
        "ed25519"
        "ed25519-dalek"
        "generic-array"
        "itoa"
        "kamacite-core"
        "memchr"
        "molten-preserves-core"
        "serde"
        "serde_core"
        "serde_json"
        "sha2"
        "signature"
        "subtle"
        "typenum"
        "zmij"
      ];
      compileProbeModule = "src/chain/admission/rules.rs";
      sourceProbeModule = "src/refs.rs";
    };
    "molten-fastpath-core" = {
      linkedAllowlist = [ ];
      compileProbeModule = "src/quorate.rs";
      sourceProbeModule = "src/succession.rs";
    };
    # r[impl molten.job_dag.no_std_job_dag_kernel]
    "molten-job-dag-core" = {
      # molten-preserves-core supplies the canonical packed value, builders, scans and content refs.
      linkedAllowlist = [
        "arrayref"
        "arrayvec"
        "blake3"
        "cfg-if"
        "constant_time_eq"
        "cpufeatures"
        "molten-preserves-core"
      ];
      compileProbeModule = "src/ordering/routing.rs";
      sourceProbeModule = "src/graph/decode.rs";
    };
    # r[impl molten.project.molten_preserves_core_no_std_gate]
    "molten-preserves-core" = {
      linkedAllowlist = [
        "arrayref"
        "arrayvec"
        "blake3"
        "cfg-if"
        "constant_time_eq"
        "cpufeatures"
      ];
      compileProbeModule = "src/writer.rs";
      sourceProbeModule = "src/identity.rs";
    };
    # r[impl molten.fabric_transport.no_std_protocol_session_kernel]
    # molten-preserves-core supplies canonical refs, packed values, and BLAKE3 identity.
    "molten-protocol-session-core" = {
      linkedAllowlist = [
        "arrayref"
        "arrayvec"
        "blake3"
        "cfg-if"
        "constant_time_eq"
        "cpufeatures"
        "molten-preserves-core"
      ];
      compileProbeModule = "src/choreography/projection.rs";
      sourceProbeModule = "src/rules.rs";
    };
    "molten-raft-core" = {
      # molten-core (no default features) supplies the pure recovery reconciliation core
      # (including no_std kamacite-core fleet domain types).
      linkedAllowlist = [
        "arrayref"
        "arrayvec"
        "artifact-auth-core"
        "artifact-binding-core"
        "blake3"
        "cfg-if"
        "choregraph-history"
        "constant_time_eq"
        "content-identity-core"
        "cpufeatures"
        "itoa"
        "kamacite-core"
        "memchr"
        "molten-core"
        "schema-identity-core"
        "schema-migration-core"
        "serde"
        "serde_core"
        "serde_json"
        "transactional-reconciliation-core"
        "zmij"
      ];
      compileProbeModule = "src/transition.rs";
      sourceProbeModule = "src/transition/wire.rs";
    };
    "molten-reliability-model-core" = {
      linkedAllowlist = [
        "serde"
        "serde_core"
      ];
      compileProbeModule = "src/generator.rs";
      sourceProbeModule = "src/fault.rs";
    };
    # r[impl molten.resources.no_std_retention_and_resources_kernels]
    "molten-resources-core" = {
      # molten-preserves-core supplies the canonical packed value, builders, bounds and content refs.
      linkedAllowlist = [
        "arrayref"
        "arrayvec"
        "blake3"
        "cfg-if"
        "constant_time_eq"
        "cpufeatures"
        "molten-preserves-core"
      ];
      compileProbeModule = "src/records/rules.rs";
      sourceProbeModule = "src/informers/stream.rs";
    };
    # r[impl molten.resources.no_std_retention_and_resources_kernels]
    # molten-preserves-core (BLAKE3 identity, packed values) is the only linked workspace crate.
    "molten-retention-core" = {
      linkedAllowlist = [
        "arrayref"
        "arrayvec"
        "blake3"
        "cfg-if"
        "constant_time_eq"
        "cpufeatures"
        "molten-preserves-core"
      ];
      compileProbeModule = "src/port.rs";
      sourceProbeModule = "src/vocab.rs";
    };
    "molten-runtime-admission-core" = {
      linkedAllowlist = [ ];
      compileProbeModule = "src/ingress.rs";
      sourceProbeModule = "src/lib.rs";
    };
    # r[impl molten.runtime_spine.no_std_dataspace_and_service_fsm_kernels]
    # molten-dataspace-core supplies the runtime state, turns and values the service runtime
    # and lifecycle drive; molten-preserves-core supplies canonical values and BLAKE3 identity.
    "molten-service-fsm-core" = {
      linkedAllowlist = [
        "arrayref"
        "arrayvec"
        "blake3"
        "cfg-if"
        "constant_time_eq"
        "cpufeatures"
        "molten-dataspace-core"
        "molten-preserves-core"
        "molten-runtime-admission-core"
        "serde"
        "serde_core"
      ];
      compileProbeModule = "src/error.rs";
      sourceProbeModule = "src/wire.rs";
    };
    "molten-wasm-policy-core" = {
      linkedAllowlist = [
        "arrayref"
        "arrayvec"
        "blake3"
        "cfg-if"
        "constant_time_eq"
        "cpufeatures"
        "molten-preserves-core"
        "serde"
        "serde_core"
      ];
      compileProbeModule = "src/refs.rs";
      sourceProbeModule = "src/component/model.rs";
    };
  };
  noStdKernelPlanPath = name: ../no-std-kernels + "/${name}.build-plan.json";
  noStdKernelPlan = name: builtins.fromJSON (builtins.readFile (noStdKernelPlanPath name));
  noStdKernelManifest = name: builtins.fromTOML (builtins.readFile (../../crates + "/${name}/Cargo.toml"));
  # Crates linked into the kernel library: the normal-dependency closure, without proc macros.
  noStdKernelLinkedCrates =
    name:
    let
      plan = noStdKernelPlan name;
      crates = plan.crates;
      rootId = plan.workspaceMembers.${name};
      normalDependencyIds =
        packageId:
        builtins.map (dep: dep.packageId) (
          builtins.filter (dep: !(crates.${dep.packageId}.procMacro or false)) (
            crates.${packageId}.dependencies or [ ]
          )
        );
      closeOver =
        packageIds:
        let
          next = pkgs.lib.unique (packageIds ++ builtins.concatMap normalDependencyIds packageIds);
        in
        if builtins.length next == builtins.length packageIds then packageIds else closeOver next;
    in
    builtins.map (packageId: crates.${packageId}) (builtins.filter (id: id != rootId) (closeOver [ rootId ]));
  # Every linked crate is on the kernel's reviewed allowlist and none enables a `std` feature.
  # A std-only dependency (tokio, redb, iroh, preserves) is rejected by name even when it has
  # no feature called `std`.
  noStdKernelLinkedAdmitted =
    name: linkedCrates:
    builtins.all (crate: builtins.elem crate.crateName noStdKernels.${name}.linkedAllowlist) linkedCrates
    && builtins.filter (crate: builtins.elem "std" crate.features) linkedCrates == [ ];
  # The plan agrees with the manifest it claims to resolve: the root carries the manifest's
  # default feature set, and every manifest dependency resolves with the manifest's
  # default-features choice and requested features.
  noStdKernelPlanMatches =
    name: manifest:
    let
      plan = noStdKernelPlan name;
      crates = plan.crates;
      rootId = plan.workspaceMembers.${name};
      root = crates.${rootId};
      resolvedDependencies = builtins.listToAttrs (
        builtins.map (dep: {
          name = crates.${dep.packageId}.crateName;
          value = crates.${dep.packageId};
        }) root.dependencies
      );
      manifestDependencies = manifest.dependencies or { };
      dependencyMatches =
        dependencyName: spec:
        let
          resolved = resolvedDependencies.${dependencyName} or null;
          attrs = if builtins.isAttrs spec then spec else { };
        in
        resolved != null
        && (attrs.default-features or true) == builtins.elem "default" resolved.features
        && builtins.all (feature: builtins.elem feature resolved.features) (attrs.features or [ ]);
    in
    plan.roots == [ rootId ]
    && pkgs.lib.sort builtins.lessThan root.features
      == pkgs.lib.sort builtins.lessThan (manifest.features.default or [ ])
    && builtins.attrNames resolvedDependencies == builtins.attrNames manifestDependencies
    && builtins.all (dependencyName: dependencyMatches dependencyName manifestDependencies.${dependencyName}) (
      builtins.attrNames manifestDependencies
    );
  # A manifest feature flip the checked-in plan no longer describes.
  noStdKernelFlippedManifest =
    manifest:
    if (manifest.dependencies or { }) != { } then
      manifest
      // {
        dependencies = builtins.mapAttrs (
          _: spec: (if builtins.isAttrs spec then spec else { version = spec; }) // { default-features = true; }
        ) manifest.dependencies;
      }
    else
      manifest
      // {
        features = {
          default = [ "std" ];
          std = [ ];
        };
      };
  # Inputs the plan was resolved from: the fixed resolution configuration plus the manifest of
  # every local package the plan contains (the kernel's path-dependency closure).
  noStdKernelExpectedInputs =
    name:
    pkgs.lib.sort builtins.lessThan (
      pkgs.lib.unique (
        [
          "Cargo.toml"
          "Cargo.lock"
          ".cargo/config.toml"
          "rust-toolchain.toml"
        ]
        ++ builtins.map (crate: "${crate.source.path}/Cargo.toml") (
          builtins.filter (crate: (crate.source.type or null) == "local") (
            builtins.attrValues (noStdKernelPlan name).crates
          )
        )
      )
    );
  noStdKernelRecordedInputs =
    name:
    pkgs.lib.sort builtins.lessThan (
      builtins.map (line: pkgs.lib.last (pkgs.lib.splitString "  " line)) (
        builtins.filter (line: line != "") (
          pkgs.lib.splitString "\n" (builtins.readFile (../no-std-kernels + "/${name}.inputs.b3"))
        )
      )
    );
  noStdKernelPlanAdmitted =
    name:
    let
      manifest = noStdKernelManifest name;
      linkedCrates = noStdKernelLinkedCrates name;
      recorded = noStdKernelRecordedInputs name;
      expected = noStdKernelExpectedInputs name;
      std-only = {
        crateName = "tokio";
        features = [ "rt" ];
      };
    in
    pkgs.lib.assertMsg (noStdKernelPlanMatches name manifest)
      "${name}: nix/no-std-kernels/${name}.build-plan.json does not match crates/${name}/Cargo.toml; run scripts/no-std-kernel-plans.sh"
    && pkgs.lib.assertMsg (!(noStdKernelPlanMatches name (noStdKernelFlippedManifest manifest)))
      "${name}: the plan/manifest agreement check accepted a flipped manifest feature"
    && pkgs.lib.assertMsg (noStdKernelLinkedAdmitted name linkedCrates)
      "${name}: the plan links a crate outside the reviewed no_std allowlist or enables `std`"
    && pkgs.lib.assertMsg (!(noStdKernelLinkedAdmitted name (linkedCrates ++ [ std-only ])))
      "${name}: the linked-crate allowlist admitted a std-only dependency without a `std` feature"
    && pkgs.lib.assertMsg (recorded == expected)
      "${name}: nix/no-std-kernels/${name}.inputs.b3 does not record exactly the plan's resolution inputs"
    && pkgs.lib.assertMsg (recorded != [ ] && pkgs.lib.init recorded != expected)
      "${name}: the recorded-input comparison accepted an input list missing one entry";
  noStdKernelLibrary =
    name:
    (mkUnit2nixWorkspace {
      enableKache = false;
      resolvedJson = noStdKernelPlanPath name;
    }).workspaceMembers.${name}.build;
  # Inject one ambient-std import into a production module; the no_std build must reject it.
  noStdKernelCompileProbe =
    name: probe:
    pkgs.testers.testBuildFailure (
      (noStdKernelLibrary name).override (_old: {
        postPatch = ''
          test -f ${noStdKernels.${name}.compileProbeModule}
          printf '\n#[allow(unused_imports)]\n%s\n' ${pkgs.lib.escapeShellArg probe} \
            >> ${noStdKernels.${name}.compileProbeModule}
        '';
      })
    );
  noStdKernelCheck =
    name:
    assert noStdKernelPlanAdmitted name;
    pkgs.runCommand "${name}-no-std"
      {
        nativeBuildInputs = [
          pkgs.b3sum
          pkgs.python3
        ];
        src = sourceForConfigChecks;
        library = (noStdKernelLibrary name).lib;
        # Builds and runs the crate's lib unit and Hegel property tests; a failing test fails here.
        tests = ws.test.check.${name};
        fsProbe = noStdKernelCompileProbe name "use std::fs::read;";
        timeProbe = noStdKernelCompileProbe name "use std::time::SystemTime;";
        envProbe = noStdKernelCompileProbe name "use std::env::var;";
      }
      ''
        set -euo pipefail
        crate=${name}
        lib_name=lib$(printf '%s' "$crate" | tr - _)
        # Positive: the no_std library compiled from its own plan, and the unit tests ran and passed.
        if ! ls "$library"/lib/"$lib_name"-*.rlib >/dev/null 2>&1; then
          echo "missing no_std $crate rlib in $library" >&2
          exit 1
        fi
        test -e "$tests"
        # Negative: every injected ambient-std import fails compilation in the probed module.
        for probe in "$fsProbe" "$timeProbe" "$envProbe"; do
          test "$(cat "$probe/testBuildFailure.exit")" != 0
          if ! grep -F 'unresolved module or unlinked crate `std`' "$probe/testBuildFailure.log" >/dev/null \
            || ! grep -F ${noStdKernels.${name}.compileProbeModule} "$probe/testBuildFailure.log" >/dev/null; then
            echo "no_std probe failed for a reason other than the injected std import: $probe" >&2
            cat "$probe/testBuildFailure.log" >&2
            exit 1
          fi
        done
        cd "$src"
        # The plan was resolved from the current bytes of every recorded resolution input; the
        # recorded list itself is checked against the plan's closure at evaluation time.
        b3sum --check --quiet "nix/no-std-kernels/$crate.inputs.b3"
        # Production sources never link std explicitly; probe a module other than the compile probe.
        python3 scripts/check-no-std-sources.py "crates/$crate"
        for injected in 'extern crate std;' 'pub fn leak() -> ::std::time::Instant { ::std::time::Instant::now() }'; do
          rm -rf "$TMPDIR/source-probe"
          mkdir -p "$TMPDIR/source-probe"
          cp -r "crates/$crate" "$TMPDIR/source-probe/"
          chmod -R u+w "$TMPDIR/source-probe"
          printf '\n%s\n' "$injected" >> "$TMPDIR/source-probe/$crate/${noStdKernels.${name}.sourceProbeModule}"
          if python3 scripts/check-no-std-sources.py "$TMPDIR/source-probe/$crate" 2> "$TMPDIR/source-probe.log"; then
            echo "explicit std in ${noStdKernels.${name}.sourceProbeModule} was not rejected" >&2
            exit 1
          fi
          grep -F ${noStdKernels.${name}.sourceProbeModule} "$TMPDIR/source-probe.log" >/dev/null
        done
        touch "$out"
      '';
in
{
  # r[verify molten.testing.molten_core_no_std_ci_gate]
  # r[verify molten.project.molten_core_no_std]
  molten-core-no-std =
    assert moltenCoreNoStdPlanAdmitted;
    pkgs.runCommand "molten-core-no-std"
      {
        nativeBuildInputs = [ unit2nix.packages.${system}.unit2nix ];
        workspace = sourceForConfigChecks;
        bareLibrary = moltenCoreNoStdBare.lib;
        extentsLibrary = moltenCoreNoStdExtents.lib;
        noStdProfileTests = moltenCoreNoStdWs.test.check."molten-core";
        fsProbe = moltenCoreNoStdProbe "use std::fs::read;";
        timeProbe = moltenCoreNoStdProbe "use std::time::SystemTime;";
        envProbe = moltenCoreNoStdProbe "use std::env::var;";
      }
      ''
        set -euo pipefail
        # The checked-in unit graph must still be the one the current manifests resolve. The
        # pinned unit2nix fingerprints its CLI flags, Cargo.lock, and every Cargo.toml in the
        # tree, and only reports "up to date" when that fingerprint equals the plan's inputsHash.
        # No cargo is on PATH, so a stale plan cannot be regenerated here and fails closed.
        plan_is_current() {
          (
            cd "$1"
            unit2nix -p molten-core --no-default-features --features executable-extents \
              -o molten-core-no-std-build-plan.json
          ) > "$2" 2>&1 && grep -F 'Build plan is up to date' "$2" >/dev/null
        }
        cp -R "$workspace" fresh
        chmod -R u+w fresh
        if ! plan_is_current fresh "$TMPDIR/fresh.log"; then
          cat "$TMPDIR/fresh.log" >&2
          echo "molten-core-no-std-build-plan.json does not match the current manifests; regenerate it" >&2
          exit 1
        fi
        cmp fresh/molten-core-no-std-build-plan.json "$workspace/molten-core-no-std-build-plan.json"
        # Negative: re-enabling serde's default (std) features without regenerating the plan
        # must make the freshness check fail.
        cp -R "$workspace" flipped
        chmod -R u+w flipped
        sed -i 's/^serde = { version = "1", default-features = false, features = \["alloc", "derive"\] }$/serde = { version = "1", features = ["alloc", "derive"] }/' \
          flipped/crates/molten-core/Cargo.toml
        if cmp -s flipped/crates/molten-core/Cargo.toml "$workspace/crates/molten-core/Cargo.toml"; then
          echo "negative manifest flip did not change crates/molten-core/Cargo.toml" >&2
          exit 1
        fi
        if plan_is_current flipped "$TMPDIR/flipped.log"; then
          echo "no_std plan freshness accepted a manifest feature flip" >&2
          exit 1
        fi

        # Source guard: no `extern crate std` and no std paths in pure molten-core modules.
        guard="$workspace/scripts/check-molten-core-no-std-sources.sh"
        core_src="$workspace/crates/molten-core/src"
        bash "$guard" "$core_src"
        # Negatives: explicit std linkage in another module still compiles, so only the guard
        # catches it; a feature-gated std import in a pure module must be rejected as well.
        for planted in 'planning.rs|extern crate std; use std::fs::read;' \
          'codec.rs|#[cfg(feature = "std")] use ::std::time::SystemTime;'; do
          file="''${planted%%|*}"
          rm -rf planted-src
          cp -R "$core_src" planted-src
          chmod -R u+w planted-src
          printf '\n%s\n' "''${planted#*|}" >> "planted-src/$file"
          if bash "$guard" planted-src > "$TMPDIR/guard.log" 2>&1; then
            echo "no_std source guard accepted a planted std use in $file" >&2
            exit 1
          fi
          grep -F "./$file:" "$TMPDIR/guard.log" >/dev/null
        done

        # Positive: both no_std profiles compiled and the unit tests passed for that feature set.
        for library in "$bareLibrary" "$extentsLibrary"; do
          if ! ls "$library"/lib/libmolten_core-*.rlib >/dev/null 2>&1; then
            echo "missing no_std molten-core rlib in $library" >&2
            exit 1
          fi
        done
        test -e "$noStdProfileTests"
        # Negative: each injected ambient-std import must fail compilation in src/codec.rs.
        for probe in "$fsProbe" "$timeProbe" "$envProbe"; do
          test "$(cat "$probe/testBuildFailure.exit")" != 0
          if ! grep -F 'unresolved module or unlinked crate `std`' "$probe/testBuildFailure.log" >/dev/null \
            || ! grep -F 'src/codec.rs' "$probe/testBuildFailure.log" >/dev/null; then
            echo "no_std probe failed for a reason other than the injected std import: $probe" >&2
            cat "$probe/testBuildFailure.log" >&2
            exit 1
          fi
        done
        touch "$out"
      '';
  molten-capability-authority-core-no-std = noStdKernelCheck "molten-capability-authority-core";
  molten-catalog-upgrades-core-no-std = noStdKernelCheck "molten-catalog-upgrades-core";
  molten-composition-core-no-std = noStdKernelCheck "molten-composition-core";
  molten-coordination-core-no-std = noStdKernelCheck "molten-coordination-core";
  molten-dataspace-core-no-std = noStdKernelCheck "molten-dataspace-core";
  molten-evidence-proof-core-no-std = noStdKernelCheck "molten-evidence-proof-core";
  molten-fastpath-core-no-std = noStdKernelCheck "molten-fastpath-core";
  molten-job-dag-core-no-std = noStdKernelCheck "molten-job-dag-core";
  molten-preserves-core-no-std = noStdKernelCheck "molten-preserves-core";
  molten-protocol-session-core-no-std = noStdKernelCheck "molten-protocol-session-core";
  molten-raft-core-no-std = noStdKernelCheck "molten-raft-core";
  molten-reliability-model-core-no-std = noStdKernelCheck "molten-reliability-model-core";
  molten-resources-core-no-std = noStdKernelCheck "molten-resources-core";
  molten-retention-core-no-std = noStdKernelCheck "molten-retention-core";
  molten-runtime-admission-core-no-std = noStdKernelCheck "molten-runtime-admission-core";
  molten-service-fsm-core-no-std = noStdKernelCheck "molten-service-fsm-core";
  molten-wasm-policy-core-no-std = noStdKernelCheck "molten-wasm-policy-core";
}
