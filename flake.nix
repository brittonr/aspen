{
  description = "Aspen: a Rust runtime for distributed systems with explicit authority, bounded effects, and deterministic replay";

  inputs = {
    nixpkgs.url = "github:NixOS/nixpkgs/f9d8b65950353691ab56561e7c73d2e1063d810b";
    nickel-cli.url = "github:tweag/nickel/1320a983e6c3d1e2fb53dd2464b084b4903b1426";
    # r[impl dev_profiling.dependency]
    flux-src = {
      url = "github:gattaca-com/flux/2a1916465ae6649aebef3758233cfea98e5d33db";
      flake = false;
    };
    doltlite-src = {
      url = "github:dolthub/doltlite/10170ed82c1b12414db8d1b29d2fe9ea2a72fd88";
      flake = false;
    };
    unit2nix = {
      url = "github:brittonr/unit2nix/d4883180de0ce3033b7e4e2ab4216f33134863c5";
      inputs.nixpkgs.follows = "nixpkgs";
    };
    rust-overlay = {
      url = "github:oxalica/rust-overlay/6cddd512fa2bf7231f098d3a2f92f6e4cff71e0a";
      inputs.nixpkgs.follows = "nixpkgs";
    };
    # r[impl molten.onixpkgs_kache.source]
    onixpkgs = {
      url = "github:OnixResearch/onixpkgs/49595bfaae8407c5edb66d39e0010079ad7d8b6f";
      inputs.nixpkgs.follows = "nixpkgs";
    };
    basalt-src = {
      url = "github:OnixResearch/basalt/187c1626e04d537e93447d7c4f3ac4b394af7d7e";
      flake = false;
    };
    bounded-exec-src = {
      url = "git+https://github.com/OnixResearch/bounded-exec.git?rev=36f5a09ae5c2251decee8f86d5c8709eb015ff88";
      flake = false;
    };
    durable-file-publication-src = {
      url = "git+https://seed.radicle.garden/z3tAR4For7qw8ZirkJzoDw1VNDDLM.git?rev=8e05e74e24b45f752d77145c4455385daaf6d6ab";
      flake = false;
    };
    hardened-wasmtime-src = {
      url = "git+https://seed.radicle.garden/z3hRCegTsS8jpJVgxYfb9psEzxHpG.git?rev=57c834dfd0da2f092e2cbbd0e48bb60b61e2d06e";
      flake = false;
    };
    mantle-wasm-verifier-src = {
      url = "github:OnixResearch/mantle/f272cd976ff4816a4faaebdc0dcfc02ae6408644";
      flake = false;
    };
    artifact-src = {
      url = "git+https://github.com/OnixResearch/onix-artifact.git?rev=5f3962d7471d1547e044f57daeda72f56621fd52";
      flake = false;
    };
    choregraph-src = {
      url = "git+https://github.com/OnixResearch/choregraph.git?rev=bec559fadaffd29a7f4d67d54e300d305d883e22";
      flake = false;
    };
    # The single reviewed ChaosControl revision: both Cargo packages (`chaoscontrol-snapshot-descriptor`,
    # optional `chaoscontrol-smr`) and the world-snapshot cohort source come from this commit.
    chaoscontrol-src = {
      url = "git+https://github.com/brittonr/chaoscontrol.git?rev=ec8aa799bad4735bf1028a092ca39feb08fb4bb7";
      flake = false;
    };
    executable-extent-src = {
      url = "git+https://seed.radicle.garden/z37R1bP1kHcELs89RNbQRaqbCVKxB.git?rev=025d9636f0161777710dac37b3c210ca0ad9483f";
      flake = false;
    };
    kamacite-src = {
      url = "github:OnixResearch/kamacite/e6d6c4cc58702f78b5e178a40d355c22edb86344";
      flake = false;
    };
    hegel-src = {
      url = "github:hegeldev/hegel-rust/ed949b8084595cb467e983747f1089e214965ac6";
      flake = false;
    };
    # The single reviewed Octet revision: the dev-shell `cargo-octet`, the workspace and startup Octet gates,
    # every focused `*-octet-deny-all` consumer check, the nominal provider catalog and the archived
    # standalone-Valence cutover evidence. Its Cairn input follows the single reviewed `cairn-validator`.
    octet-toolchain = {
      url = "github:OnixResearch/octet?rev=3f7abb641ee604f54629da415bc7686f89662065";
      inputs.cairn.follows = "cairn-validator";
      inputs.valence.url = "github:OnixResearch/valence/7546a78b4eeef8686c6837e187aa12420f4f03bb";
    };
    valence-src = {
      url = "github:OnixResearch/valence/d21f41db12e772a111e276b2aec8ea06a4a1c82b";
      flake = false;
    };
    schema-migration-core-src = {
      url = "git+https://seed.radicle.garden/z1C4YVMgDGyVdQa72uPNj3UDS5cY.git?rev=4fe90e130f2871cf69a6febcdc70785adca98aea";
      flake = false;
    };
    schema-identity-src = {
      url = "git+https://seed.radicle.garden/z6gGpUJtzdVBCCtZTzh4cV1skv4H.git?rev=2562c8aa38a034061f9af9f3e17280494a5b8de2";
      flake = false;
    };
    transactional-reconciliation-src = {
      url = "git+https://seed.radicle.garden/z4Tky6zvC8w4Y6c4YBzNxVbq5n752.git?rev=eb2bd3441753af97bfcb247cef7cc22d72675b62";
      flake = false;
    };
    durable-authority-state-src = {
      url = "git+https://seed.radicle.garden/z3kGDT73ja8rewvGLwJFLF5MTx1ih.git?rev=a0de79303f3f45c18a34fff535b690a85cb3cf59";
      flake = false;
    };
    release-channel-src = {
      url = "git+https://github.com/OnixResearch/release-channel.git?rev=0fc7b4d182b8b0ac7847371f1197d2061422b56e";
      flake = false;
    };
    spacewasm-src = {
      url = "github:nasa/spacewasm/e24cf09355a90497148eb5029fdb8e3400bd63e3";
      flake = false;
    };
    wrpc-src = {
      url = "git+https://github.com/bytecodealliance/wrpc?rev=aa01409ed38bf7a978570ff567c4475376925df6&submodules=1";
      flake = false;
    };
    quint-connect-src = {
      url = "github:quint-co/quint-connect/4f018f54fc7dd4cef341d10111427bab59d3b307";
      flake = false;
    };
    # Optional job-dag-construction evaluator and the patched embedded Nickel cohort.
    nickel-eval-src = {
      url = "git+https://seed.radicle.garden/z21miuQLqLwe1HkaMu2mEZy5fdG9F.git?rev=2d1fb2b59f373967cc69e13ec289759d9cd4df46";
      flake = false;
    };
    # The single reviewed Cairn revision for `checks.cairn-validate-strict` and the `cairn-validate-strict` app; its
    # package carries the matching generated policy export at share/cairn/cairn-policy.json, and
    # `cairn-policy/` is vendored from the same commit. Its Octet and nested Cairn inputs follow the single pins.
    cairn-validator = {
      url = "github:OnixResearch/cairn/c1a741fcb3dcf8281479c54c96452ebe2ebee979";
      inputs.octet.follows = "octet-toolchain";
      inputs.nickel-export.inputs.cairn.follows = "cairn-validator";
    };
    flake-utils.url = "github:numtide/flake-utils/11707dc2f618dd54ca8739b309ec4fc024de578b";
  };

  outputs =
    {
      self,
      nixpkgs,
      nickel-cli,
      flux-src,
      doltlite-src,
      unit2nix,
      rust-overlay,
      flake-utils,
      onixpkgs,
      basalt-src,
      bounded-exec-src,
      durable-file-publication-src,
      hardened-wasmtime-src,
      mantle-wasm-verifier-src,
      artifact-src,
      choregraph-src,
      chaoscontrol-src,
      executable-extent-src,
      kamacite-src,
      hegel-src,
      octet-toolchain,
      valence-src,
      schema-identity-src,
      schema-migration-core-src,
      transactional-reconciliation-src,
      release-channel-src,
      quint-connect-src,
      cairn-validator,
      ...
    }:
    flake-utils.lib.eachDefaultSystem (
      system:
      let
        # r[impl molten.onixpkgs_kache.isolation]
        pkgsBase = import nixpkgs {
          localSystem = system;
          overlays = [
            (import rust-overlay)
            onixpkgs.overlays.default
          ];
        };

        # r[impl molten.nickel_toolchain.cohort]
        nickelPackage = nickel-cli.packages.${system}.default;
        pkgs = pkgsBase // {
          nickel = nickelPackage;
        };

        localSourceExcludedBaseNames = [
          ".direnv"
          ".git"
          ".hegel"
          ".pre-commit-cache"
          ".pytest_cache"
          "mutants.out"
          "result"
        ];
        cleanLocalGitSource =
          src:
          pkgs.lib.cleanSourceWith {
            inherit src;
            filter =
              path: _type:
              !(builtins.elem (baseNameOf path) localSourceExcludedBaseNames) && path != "${toString src}/target";
          };
        # Relative path inputs outside the flake root can arrive as
        # /nix/store/...-source/../repo. Do not hand those unusable paths to
        # cleanSourceWith; callers can pass real local paths with --override-input.
        maybeCleanLocalGitSource =
          src: if pkgs.lib.hasInfix "/../" (toString src) then null else cleanLocalGitSource src;
        artifactRevision = "5f3962d7471d1547e044f57daeda72f56621fd52";
        artifactRepository = "https://github.com/OnixResearch/onix-artifact.git";
        rootCargoManifest = builtins.fromTOML (builtins.readFile ./Cargo.toml);
        artifactRootDependencies = rootCargoManifest.dependencies;
        artifactRootDevelopmentDependencies = rootCargoManifest.dev-dependencies;
        moltenCoreDependencies =
          (builtins.fromTOML (builtins.readFile ./crates/molten-core/Cargo.toml)).dependencies;
        moltenExecutableExtentDependencies =
          (builtins.fromTOML (builtins.readFile ./crates/molten-executable-extent/Cargo.toml)).dependencies;
        artifactCargoDependencies = [
          artifactRootDependencies.artifact-auth-core
          artifactRootDependencies.artifact-auth-ed25519
          artifactRootDependencies.artifact-binding-core
          moltenCoreDependencies.artifact-auth-core
          moltenCoreDependencies.artifact-binding-core
          moltenExecutableExtentDependencies.artifact-auth-core
          moltenExecutableExtentDependencies.artifact-binding-core
        ];
        artifactRequiredPackages = [
          "artifact-auth-core"
          "artifact-auth-ed25519"
          "artifact-binding-core"
        ];
        artifactSourceExpectedMembers = [
          "crates/artifact-auth-core"
          "crates/artifact-auth-ed25519"
          "crates/artifact-binding-core"
          "crates/artifact-transfer-core"
        ];
        artifactExpectedLockSource = "git+${artifactRepository}?rev=${artifactRevision}#${artifactRevision}";
        artifactLockPackages = builtins.filter (
          package: (package.source or "") == artifactExpectedLockSource
        ) (builtins.fromTOML (builtins.readFile ./Cargo.lock)).package;
        artifactLockedPackageNames = builtins.map (package: package.name) artifactLockPackages;
        artifactWorkspace = builtins.fromTOML (builtins.readFile (artifact-src + "/Cargo.toml"));
        artifactSource =
          assert pkgs.lib.assertMsg (
            builtins.all (
              dependency: dependency.git == artifactRepository && dependency.rev == artifactRevision
            ) artifactCargoDependencies
            && artifact-src.rev == artifactRevision
            &&
              builtins.sort builtins.lessThan artifactLockedPackageNames
              == builtins.sort builtins.lessThan artifactRequiredPackages
            &&
              builtins.sort builtins.lessThan artifactWorkspace.workspace.members
              == builtins.sort builtins.lessThan artifactSourceExpectedMembers
            && artifactWorkspace.workspace.package.license == "AGPL-3.0-or-later"
          ) "Molten Artifact Cargo/Nix source identity, package set, workspace, or license drifted";
          artifact-src;
        boundedExecRevision = "36f5a09ae5c2251decee8f86d5c8709eb015ff88";
        boundedExecRepository = "https://github.com/OnixResearch/bounded-exec.git";
        boundedExecDependency = artifactRootDependencies."bounded-exec";
        boundedExecExpectedLockSource = "git+${boundedExecRepository}?rev=${boundedExecRevision}#${boundedExecRevision}";
        boundedExecLockPackages = builtins.filter (
          package: (package.source or "") == boundedExecExpectedLockSource
        ) (builtins.fromTOML (builtins.readFile ./Cargo.lock)).package;
        boundedExecWorkspace = builtins.fromTOML (builtins.readFile (bounded-exec-src + "/Cargo.toml"));
        boundedExecPackage = builtins.fromTOML (
          builtins.readFile (bounded-exec-src + "/crates/bounded-exec/Cargo.toml")
        );
        boundedExecSource =
          assert pkgs.lib.assertMsg (
            boundedExecDependency.git == boundedExecRepository
            && boundedExecDependency.rev == boundedExecRevision
            && boundedExecDependency.version == "0.1.0"
            && bounded-exec-src.rev == boundedExecRevision
            &&
              builtins.sort builtins.lessThan (map (package: package.name) boundedExecLockPackages) == [
                "bounded-exec"
                "bounded-exec-core"
              ]
            &&
              builtins.sort builtins.lessThan boundedExecWorkspace.workspace.members == [
                "crates/bounded-exec"
                "crates/bounded-exec-core"
              ]
            && boundedExecWorkspace.workspace.package.license == "AGPL-3.0-or-later"
            && boundedExecPackage.package.name == "bounded-exec"
          ) "Molten Bounded Exec Cargo/Nix source identity, package set, workspace, or license drifted";
          bounded-exec-src;
        durableFilePublicationRevision = "8e05e74e24b45f752d77145c4455385daaf6d6ab";
        durableFilePublicationRepository = "https://seed.radicle.garden/z3tAR4For7qw8ZirkJzoDw1VNDDLM.git";
        durableFilePublicationDependency = artifactRootDependencies."durable-file-publication";
        durableFilePublicationExpectedLockSource = "git+${durableFilePublicationRepository}?rev=${durableFilePublicationRevision}#${durableFilePublicationRevision}";
        durableFilePublicationLockPackages = builtins.filter (
          package: (package.source or "") == durableFilePublicationExpectedLockSource
        ) (builtins.fromTOML (builtins.readFile ./Cargo.lock)).package;
        durableFilePublicationPackage = builtins.fromTOML (
          builtins.readFile (durable-file-publication-src + "/Cargo.toml")
        );
        durableFilePublicationSource =
          assert pkgs.lib.assertMsg (
            durableFilePublicationDependency.git == durableFilePublicationRepository
            && durableFilePublicationDependency.rev == durableFilePublicationRevision
            && durableFilePublicationDependency.version == "0.1.0"
            && durable-file-publication-src.rev == durableFilePublicationRevision
            && map (package: package.name) durableFilePublicationLockPackages == [ "durable-file-publication" ]
            && durableFilePublicationPackage.package.name == "durable-file-publication"
            && durableFilePublicationPackage.package.license == "MIT OR Apache-2.0"
          ) "Molten Durable File Publication Cargo/Nix source identity, package, or license drifted";
          durable-file-publication-src;
        hardenedWasmtimeRevision = "57c834dfd0da2f092e2cbbd0e48bb60b61e2d06e";
        hardenedWasmtimeRepository = "https://seed.radicle.garden/z3hRCegTsS8jpJVgxYfb9psEzxHpG.git";
        hardenedWasmtimeDependencies = [
          artifactRootDependencies.hardened-wasmtime-runtime
          artifactRootDependencies.hardened-wasmtime-shell
        ];
        hardenedWasmtimeExpectedLockSource = "git+${hardenedWasmtimeRepository}?rev=${hardenedWasmtimeRevision}#${hardenedWasmtimeRevision}";
        hardenedWasmtimeLockPackages = builtins.filter (
          package: (package.source or "") == hardenedWasmtimeExpectedLockSource
        ) (builtins.fromTOML (builtins.readFile ./Cargo.lock)).package;
        hardenedWasmtimeWorkspace = builtins.fromTOML (
          builtins.readFile (hardened-wasmtime-src + "/Cargo.toml")
        );
        hardenedWasmtimeSource =
          assert pkgs.lib.assertMsg
            (
              builtins.all (
                dependency:
                dependency.git == hardenedWasmtimeRepository
                && dependency.rev == hardenedWasmtimeRevision
                && dependency.version == "0.1.0"
              ) hardenedWasmtimeDependencies
              && hardened-wasmtime-src.rev == hardenedWasmtimeRevision
              &&
                builtins.sort builtins.lessThan (map (package: package.name) hardenedWasmtimeLockPackages) == [
                  "hardened-wasmtime-runtime"
                  "hardened-wasmtime-shell"
                ]
              && hardenedWasmtimeWorkspace.workspace.package.license == "MIT"
              && builtins.pathExists (
                hardened-wasmtime-src
                + "/.cairn/archive/1970-01-01-preserve-component-execution-boundaries/tasks.md"
              )
            )
            "Molten hardened Wasmtime Cargo/Nix source identity, package set, license, or completed publication drifted";
          hardened-wasmtime-src;
        mantleWasmVerifierRevision = "f272cd976ff4816a4faaebdc0dcfc02ae6408644";
        mantleWasmVerifierRepository = "https://github.com/OnixResearch/mantle.git";
        mantleWasmVerifierDependency = artifactRootDependencies.mantle-wasm-consumer-verifier;
        mantleWasmVerifierExpectedLockSource = "git+${mantleWasmVerifierRepository}?rev=${mantleWasmVerifierRevision}#${mantleWasmVerifierRevision}";
        mantleWasmVerifierLockPackages = builtins.filter (
          package: (package.source or "") == mantleWasmVerifierExpectedLockSource
        ) (builtins.fromTOML (builtins.readFile ./Cargo.lock)).package;
        mantleWasmVerifierWorkspace = builtins.fromTOML (
          builtins.readFile (mantle-wasm-verifier-src + "/Cargo.toml")
        );
        mantleWasmVerifierSource =
          assert pkgs.lib.assertMsg
            (
              mantleWasmVerifierDependency.git == mantleWasmVerifierRepository
              && mantleWasmVerifierDependency.rev == mantleWasmVerifierRevision
              && mantleWasmVerifierDependency.version == "0.1.0"
              && mantle-wasm-verifier-src.rev == mantleWasmVerifierRevision
              &&
                builtins.sort builtins.lessThan (map (package: package.name) mantleWasmVerifierLockPackages) == [
                  "crunch-wasm-component-core"
                  "mantle-wasm-consumer-verifier"
                ]
              && mantleWasmVerifierWorkspace.workspace.package.license == "AGPL-3.0-or-later"
              && builtins.elem "crates/mantle-wasm-consumer-verifier" mantleWasmVerifierWorkspace.workspace.members
              && builtins.pathExists (
                mantle-wasm-verifier-src
                + "/.cairn/archive/2026-09-10-publish-wasm-component-consumer-verifier/tasks.md"
              )
              && builtins.pathExists (
                mantle-wasm-verifier-src + "/.cairn/archive/1970-01-01-verify-wasm-source-closure-trees/tasks.md"
              )
            )
            "Molten Mantle Wasm verifier Cargo/Nix source identity, package set, license, or completed publication drifted";
          mantle-wasm-verifier-src;
        choregraphRevision = "bec559fadaffd29a7f4d67d54e300d305d883e22";
        choregraphRepository = "https://github.com/OnixResearch/choregraph.git";
        # The focused Octet workspaces compile the same core sources against their own pins.
        choregraphCheckWorkspaces = [
          "world-distribution-octet"
          "world-head-octet"
          "world-merge-octet"
          "world-promotion-octet"
        ];
        choregraphDependencies = [
          artifactRootDependencies."choregraph-history"
          artifactRootDependencies."choregraph-nickel"
          moltenCoreDependencies."choregraph-history"
        ]
        ++ map (
          workspace:
          (builtins.fromTOML (builtins.readFile (./checks + "/${workspace}/Cargo.toml"))).dependencies."choregraph-history"
        ) choregraphCheckWorkspaces;
        choregraphExpectedLockSource = "git+${choregraphRepository}?rev=${choregraphRevision}#${choregraphRevision}";
        choregraphLockPackages = builtins.filter (
          package: (package.source or "") == choregraphExpectedLockSource
        ) (builtins.fromTOML (builtins.readFile ./Cargo.lock)).package;
        choregraphWorkspace = builtins.fromTOML (builtins.readFile (choregraph-src + "/Cargo.toml"));
        choregraphHistoryManifest = builtins.fromTOML (
          builtins.readFile (choregraph-src + "/crates/choregraph-history/Cargo.toml")
        );
        choregraphSource =
          assert pkgs.lib.assertMsg (
            builtins.all (
              dependency:
              dependency.git == choregraphRepository
              && dependency.rev == choregraphRevision
              && dependency.version == "0.1.0"
            ) choregraphDependencies
            && choregraph-src.rev == choregraphRevision
            && builtins.sort builtins.lessThan (map (package: package.name) choregraphLockPackages) == [
              "choregraph-core"
              "choregraph-history"
              "choregraph-kamacite"
              "choregraph-nickel"
            ]
            && builtins.elem "crates/choregraph-history" choregraphWorkspace.workspace.members
            && builtins.elem "crates/choregraph-nickel" choregraphWorkspace.workspace.members
            && choregraphWorkspace.workspace.package.license == "AGPL-3.0-or-later"
            && choregraphHistoryManifest.package.name == "choregraph-history"
          ) "Molten Choregraph history/construction Cargo/Nix source identity, package set, or license drifted";
          choregraph-src;
        chaosControlRevision = "ec8aa799bad4735bf1028a092ca39feb08fb4bb7";
        chaosControlRepository = "https://github.com/brittonr/chaoscontrol.git";
        chaosControlDependency = artifactRootDependencies."chaoscontrol-snapshot-descriptor";
        chaosControlExpectedLockSource = "git+${chaosControlRepository}?rev=${chaosControlRevision}#${chaosControlRevision}";
        chaosControlLockPackages = builtins.filter (
          package: (package.source or "") == chaosControlExpectedLockSource
        ) (builtins.fromTOML (builtins.readFile ./Cargo.lock)).package;
        chaosControlDescriptorManifest = builtins.fromTOML (
          builtins.readFile (chaoscontrol-src + "/crates/chaoscontrol-snapshot-descriptor/Cargo.toml")
        );
        vmCohortRevision = "31f1696ba9391bfda8577a58af84f72361d5573e";
        vmCohortRepository = "rad://z2QJLUqyAZnnHPiZQ1BFjLsX9ush3";
        # Owner-approved exact source snapshot; vendor/sources.lock.json binds every file to the revision.
        vendoredSources = builtins.fromJSON (builtins.readFile ./vendor/sources.lock.json);
        vmCohortVendored = builtins.head (
          builtins.filter (source: source.name == "vm-cohort") vendoredSources.sources
        );
        vmCohortSource = ./vendor/vm-cohort;
        vmCohortDependency = artifactRootDependencies."vm-cohort-core";
        vmCohortLockPackages = builtins.filter (
          package: package.name == "vm-cohort-core"
        ) (builtins.fromTOML (builtins.readFile ./Cargo.lock)).package;
        vmCohortCoreManifest = builtins.fromTOML (
          builtins.readFile (vmCohortSource + "/crates/vm-cohort-core/Cargo.toml")
        );
        vmCohortOriginalCoreManifest = builtins.fromTOML (
          builtins.readFile (vmCohortSource + "/crates/vm-cohort-core/Cargo.toml.orig")
        );
        vmCohortWorkspaceManifest = builtins.fromTOML (builtins.readFile (vmCohortSource + "/Cargo.toml"));
        worldSnapshotSources =
          assert pkgs.lib.assertMsg (
            chaosControlDependency.git == chaosControlRepository
            && chaosControlDependency.rev == chaosControlRevision
            && chaosControlDependency.version == "0.1.0"
            && chaoscontrol-src.rev == chaosControlRevision
            && builtins.sort builtins.lessThan (map (package: package.name) chaosControlLockPackages) == [
              "chaoscontrol-smr"
              "chaoscontrol-snapshot-descriptor"
            ]
            && artifactRootDependencies."chaoscontrol-smr".rev == chaosControlRevision
            && chaosControlDescriptorManifest.package.name == "chaoscontrol-snapshot-descriptor"
            && chaosControlDescriptorManifest.package.license == "AGPL-3.0-or-later"
            && vmCohortDependency.path == "vendor/vm-cohort/crates/vm-cohort-core"
            && vmCohortDependency.version == "0.1.0"
            && vmCohortDependency.optional
            && vmCohortVendored.repository == vmCohortRepository
            && vmCohortVendored.revision == vmCohortRevision
            && builtins.length vmCohortLockPackages == 1
            && !((builtins.head vmCohortLockPackages) ? source)
            && vmCohortCoreManifest.package.name == "vm-cohort-core"
            && vmCohortCoreManifest.package.license == "MIT OR Apache-2.0"
            && vmCohortOriginalCoreManifest.package.license.workspace
            && vmCohortWorkspaceManifest.workspace.package.license == "MIT OR Apache-2.0"
          ) "Molten world-snapshot ChaosControl and VM Cohort source identity drifted";
          {
            chaoscontrol = chaoscontrol-src;
            vmCohort = vmCohortSource;
          };
        executableExtentRevision = "025d9636f0161777710dac37b3c210ca0ad9483f";
        executableExtentRepository = "https://seed.radicle.garden/z37R1bP1kHcELs89RNbQRaqbCVKxB.git";
        octetRevision = "3f7abb641ee604f54629da415bc7686f89662065";
        octetToolchainAdmitted =
          assert pkgs.lib.assertMsg (octet-toolchain.rev == octetRevision) "Molten Octet input drifted";
          true;
        executableExtentDependencies = [
          artifactRootDependencies.executable-extent-core
          artifactRootDependencies.executable-extent-conformance
          moltenExecutableExtentDependencies.executable-extent-core
          moltenExecutableExtentDependencies.executable-extent-conformance
          moltenExecutableExtentDependencies.executable-extent-linux
          moltenCoreDependencies.executable-extent-core
        ];
        executableExtentExpectedPackages = [
          "executable-extent-conformance"
          "executable-extent-core"
          "executable-extent-linux"
        ];
        executableExtentExpectedLockSource = "git+${executableExtentRepository}?rev=${executableExtentRevision}#${executableExtentRevision}";
        executableExtentLockPackages = builtins.filter (
          package: (package.source or "") == executableExtentExpectedLockSource
        ) (builtins.fromTOML (builtins.readFile ./Cargo.lock)).package;
        executableExtentWorkspace = builtins.fromTOML (
          builtins.readFile (executable-extent-src + "/Cargo.toml")
        );
        executableExtentSource =
          assert pkgs.lib.assertMsg (
            builtins.all (
              dependency:
              dependency.git == executableExtentRepository && dependency.rev == executableExtentRevision
            ) executableExtentDependencies
            && executable-extent-src.rev == executableExtentRevision
            &&
              builtins.sort builtins.lessThan (map (package: package.name) executableExtentLockPackages)
              == executableExtentExpectedPackages
            &&
              builtins.sort builtins.lessThan executableExtentWorkspace.workspace.members == [
                "crates/executable-extent-conformance"
                "crates/executable-extent-core"
                "crates/executable-extent-linux"
              ]
            && executableExtentWorkspace.workspace.dependencies.blake3.version == ">=1.8.2, <2"
          ) "Molten executable-extent Cargo/Nix source identity, package set, or hash cohort drifted";
          executable-extent-src;
        mantleExecutableExtentRepository = "rad://z3DJe8tEdQuXpzTkfqCYQq6ZUqqkb";
        mantleExecutableExtentRevision = "2c636b1b25353a1b0befa5af48dc68615cd686dd";
        # Aspen's copies of the producer fixtures are bound to Mantle's exact upstream blobs.
        mantleExecutableExtentFixtureBindings =
          let
            bindings = builtins.filter (
              binding: binding.repository == mantleExecutableExtentRepository
            ) vendoredSources.fixture_bindings;
          in
          assert pkgs.lib.assertMsg (
            builtins.length bindings == 2
            && builtins.all (binding: binding.revision == mantleExecutableExtentRevision) bindings
          ) "Molten Mantle producer fixture identity drifted";
          bindings;
        kamaciteRevision = "e6d6c4cc58702f78b5e178a40d355c22edb86344";
        kamaciteRepository = "https://github.com/OnixResearch/kamacite.git";
        kamaciteCargoDependencies = [
          artifactRootDependencies.kamacite-core
          moltenCoreDependencies.kamacite-core
        ];
        kamaciteSource =
          assert pkgs.lib.assertMsg (
            builtins.all (
              dependency: dependency.git == kamaciteRepository && dependency.rev == kamaciteRevision
            ) kamaciteCargoDependencies
            && kamacite-src.rev == kamaciteRevision
          ) "Molten Kamacite Cargo/Nix source identity drifted";
          kamacite-src;
        schemaIdentityRevision = "2562c8aa38a034061f9af9f3e17280494a5b8de2";
        schemaIdentityRepository = "https://seed.radicle.garden/z6gGpUJtzdVBCCtZTzh4cV1skv4H.git";
        schemaIdentityCargoDependencies = [
          artifactRootDependencies.schema-identity-core
          artifactRootDevelopmentDependencies.schema-identity-conformance
        ];
        schemaIdentitySource =
          assert pkgs.lib.assertMsg (
            builtins.all (
              dependency: dependency.git == schemaIdentityRepository && dependency.rev == schemaIdentityRevision
            ) schemaIdentityCargoDependencies
            && schema-identity-src.rev == schemaIdentityRevision
          ) "Molten schema-identity Cargo/Nix source identity drifted";
          schema-identity-src;
        schemaMigrationRevision = "4fe90e130f2871cf69a6febcdc70785adca98aea";
        schemaMigrationRepository = "https://seed.radicle.garden/z1C4YVMgDGyVdQa72uPNj3UDS5cY.git";
        schemaMigrationCargoDependencies = [
          artifactRootDependencies.schema-migration-core
          moltenCoreDependencies.schema-migration-core
        ];
        schemaMigrationExpectedLockSource = "git+${schemaMigrationRepository}?rev=${schemaMigrationRevision}#${schemaMigrationRevision}";
        schemaMigrationLockPackages = builtins.filter (
          package: (package.source or "") == schemaMigrationExpectedLockSource
        ) (builtins.fromTOML (builtins.readFile ./Cargo.lock)).package;
        schemaMigrationWorkspace = builtins.fromTOML (
          builtins.readFile (schema-migration-core-src + "/Cargo.toml")
        );
        schemaMigrationSource =
          assert pkgs.lib.assertMsg (
            builtins.all (
              dependency:
              dependency.git == schemaMigrationRepository
              && dependency.rev == schemaMigrationRevision
              && dependency.version == "0.1.0"
            ) schemaMigrationCargoDependencies
            && schema-migration-core-src.rev == schemaMigrationRevision
            && builtins.length schemaMigrationLockPackages == 1
            && (builtins.head schemaMigrationLockPackages).name == "schema-migration-core"
            && builtins.elem "crates/schema-migration-core" schemaMigrationWorkspace.workspace.members
            && schemaMigrationWorkspace.workspace.package.license == "MIT"
          ) "Molten schema-migration Cargo/Nix source identity, package, or license drifted";
          schema-migration-core-src;
        transactionalReconciliationRevision = "eb2bd3441753af97bfcb247cef7cc22d72675b62";
        transactionalReconciliationRid = "rad:z4Tky6zvC8w4Y6c4YBzNxVbq5n752";
        transactionalReconciliationRepository = "https://seed.radicle.garden/z4Tky6zvC8w4Y6c4YBzNxVbq5n752.git";
        transactionalReconciliationCargoDependencies = [
          artifactRootDependencies.transactional-reconciliation-core
          moltenCoreDependencies.transactional-reconciliation-core
        ];
        transactionalReconciliationExpectedLockSource = "git+${transactionalReconciliationRepository}?rev=${transactionalReconciliationRevision}#${transactionalReconciliationRevision}";
        transactionalReconciliationLockPackages = builtins.filter (
          package: (package.source or "") == transactionalReconciliationExpectedLockSource
        ) (builtins.fromTOML (builtins.readFile ./Cargo.lock)).package;
        transactionalReconciliationWorkspace = builtins.fromTOML (
          builtins.readFile (transactional-reconciliation-src + "/Cargo.toml")
        );
        transactionalReconciliationSource =
          assert pkgs.lib.assertMsg (
            builtins.all (
              dependency:
              dependency.git == transactionalReconciliationRepository
              && dependency.rev == transactionalReconciliationRevision
              && dependency.version == "0.1.0"
            ) transactionalReconciliationCargoDependencies
            && transactional-reconciliation-src.rev == transactionalReconciliationRevision
            && builtins.length transactionalReconciliationLockPackages == 1
            &&
              (builtins.head transactionalReconciliationLockPackages).name == "transactional-reconciliation-core"
            && builtins.elem "crates/transactional-reconciliation-core" transactionalReconciliationWorkspace.workspace.members
            && transactionalReconciliationWorkspace.workspace.package.license == "MIT"
          ) "Molten transactional reconciliation Cargo/Nix source identity, package, RID, or license drifted";
          transactional-reconciliation-src;
        localGitSources = pkgs.lib.filterAttrs (_key: src: src != null) {
          "${artifactRepository}#${artifactRevision}" = maybeCleanLocalGitSource artifactSource;
          "${boundedExecRepository}#${boundedExecRevision}" = maybeCleanLocalGitSource boundedExecSource;
          "${durableFilePublicationRepository}#${durableFilePublicationRevision}" =
            maybeCleanLocalGitSource durableFilePublicationSource;
          "${hardenedWasmtimeRepository}#${hardenedWasmtimeRevision}" =
            maybeCleanLocalGitSource hardenedWasmtimeSource;
          "${mantleWasmVerifierRepository}#${mantleWasmVerifierRevision}" =
            maybeCleanLocalGitSource mantleWasmVerifierSource;
          "${executableExtentRepository}#${executableExtentRevision}" =
            maybeCleanLocalGitSource executableExtentSource;
          "${kamaciteRepository}#${kamaciteRevision}" = maybeCleanLocalGitSource kamaciteSource;
          "https://github.com/OnixResearch/basalt.git#187c1626e04d537e93447d7c4f3ac4b394af7d7e" =
            maybeCleanLocalGitSource basalt-src;
          "https://github.com/OnixResearch/valence.git#d21f41db12e772a111e276b2aec8ea06a4a1c82b" =
            maybeCleanLocalGitSource valence-src;
          "https://github.com/OnixResearch/release-channel.git#0fc7b4d182b8b0ac7847371f1197d2061422b56e" =
            maybeCleanLocalGitSource release-channel-src;
          "https://github.com/hegeldev/hegel-rust#ed949b8084595cb467e983747f1089e214965ac6" =
            maybeCleanLocalGitSource hegel-src;
          "https://github.com/quint-co/quint-connect.git#4f018f54fc7dd4cef341d10111427bab59d3b307" =
            maybeCleanLocalGitSource quint-connect-src;
          "${schemaIdentityRepository}#${schemaIdentityRevision}" =
            maybeCleanLocalGitSource schemaIdentitySource;
          "${schemaMigrationRepository}#${schemaMigrationRevision}" =
            maybeCleanLocalGitSource schemaMigrationSource;
          "${transactionalReconciliationRepository}#${transactionalReconciliationRevision}" =
            maybeCleanLocalGitSource transactionalReconciliationSource;
        };
        unit2nixPkgsBase = pkgsBase.extend (
          final: prev: {
            fetchgit =
              (prev.lib.makeOverridable (
                args:
                let
                  localGitKey = if args ? rev then "${args.url}#${args.rev}" else "";
                  localGitSource = localGitSources.${localGitKey} or null;
                in
                if localGitSource != null then
                  prev.runCommand (args.name or "local-git-source") { } ''
                    cp -R ${localGitSource} "$out"
                    chmod -R u+w "$out"
                    ${args.postFetch or ""}
                  ''
                else
                  prev.fetchgit args
              ))
              // {
                inherit (prev.fetchgit) getRevWithTag;
              };
          }
        );

        rustToolchain = pkgs.rust-bin.fromRustupToolchainFile ./rust-toolchain.toml;
        fluxProfilerRustPlatform = pkgs.makeRustPlatform {
          cargo = rustToolchain;
          rustc = rustToolchain;
        };
        # r[impl dev_profiling.dependency]
        # r[impl dev_profiling.capture]
        fluxProfilerCli =
          if system == "x86_64-linux" then
            fluxProfilerRustPlatform.buildRustPackage {
              pname = "flux-profiler";
              version = "0.1.3-${builtins.substring 0 8 flux-src.rev}";
              src = flux-src;
              cargoLock.lockFile = "${flux-src}/Cargo.lock";
              cargoBuildFlags = [
                "-p"
                "flux-profiler"
                "--bin"
                "flux-profiler"
              ];
              cargoInstallFlags = [
                "-p"
                "flux-profiler"
                "--bin"
                "flux-profiler"
              ];
              doCheck = false;
              postInstall = ''
                $out/bin/flux-profiler --help | grep --fixed-strings -- "--duration"
                $out/bin/flux-profiler --help | grep --fixed-strings -- "--max-mem"
              '';
            }
          else
            null;
        rustToolchainCompat = rustToolchain // {
          unwrapped = rustToolchain // {
            configureFlags = [ "--target=${pkgs.stdenv.hostPlatform.rust.rustcTarget}" ];
          };
        };
        unit2nixPkgs = unit2nixPkgsBase.extend (
          final: prev: {
            # unit2nix auto mode forwards the custom toolchain to Cargo's
            # unit-graph generation, but this pinned revision does not forward it
            # to the clippy wrapper. Make pkgs.clippy/pkgs.rustc match the
            # dependency compiler so Nix flake checks do not mix rustc metadata.
            clippy = rustToolchain;
            rustc = rustToolchainCompat;
          }
        );

        kacheCacheDir = "/var/cache/kache-nix";
        kacheKeySalt = "molten-unit2nix-kache-v1";
        kacheLib = onixpkgs.lib.kacheNixRust {
          lib = pkgs.lib;
          inherit pkgs;
          kachePackage = pkgs.kache;
        };
        mkUnit2nixRust =
          {
            enableKache ? false,
            cacheDir ? kacheCacheDir,
            keySalt ? kacheKeySalt,
          }:
          if enableKache then
            kacheLib.mkWrappedRustPackage {
              name = "molten-kache-rust";
              rust = rustToolchain;
              inherit cacheDir keySalt;
            }
          else
            rustToolchain;
        mkBuildRustCrateForPkgs =
          {
            enableKache ? false,
            cacheDir ? kacheCacheDir,
            keySalt ? kacheKeySalt,
          }:
          pkgs:
          let
            unit2nixRust = mkUnit2nixRust { inherit enableKache cacheDir keySalt; };
          in
          pkgs.buildRustCrate.override {
            cargo = unit2nixRust;
            rustc = unit2nixRust;
          };
        # Molten-owned crates trap integer overflow in release builds, matching the Cargo release-profile
        # package overrides; buildRustCrate does not read Cargo profiles.
        moltenOwnedCrates = [
          "aspen-sdk"
          "aspen-sdk-macros"
          "aspen-tui"
          "molten"
          "molten-actions"
          "molten-artifacts"
          "molten-authority-shell"
          "molten-capabilities-shell"
          "molten-capability-authority-core"
          "molten-catalog-upgrades-core"
          "molten-cells"
          "molten-cli"
          "molten-composition-core"
          "molten-compute-capacity"
          "molten-coordination-core"
          "molten-coordination-delivery"
          "molten-core"
          "molten-dag-sync"
          "molten-dataspace-core"
          "molten-dedupe"
          "molten-descriptor"
          "molten-distributed-multinode-core"
          "molten-engine-shell"
          "molten-evidence-cluster-shell"
          "molten-evidence-proof-core"
          "molten-executable-extent"
          "molten-fabric-crypto-identity"
          "molten-fabric-durability"
          "molten-fabric-execution"
          "molten-fabric-membership"
          "molten-fabric-time"
          "molten-fabric-transport"
          "molten-fastpath-core"
          "molten-job-dag-core"
          "molten-launch-peering"
          "molten-local-materialization"
          "molten-node-host"
          "molten-octet"
          "molten-phases-shell"
          "molten-playback"
          "molten-preserves-core"
          "molten-preserves-shell"
          "molten-profile-config-core"
          "molten-prolly-map"
          "molten-protocol-cluster-core"
          "molten-protocol-session-core"
          "molten-release-policy"
          "molten-raft-core"
          "molten-reliability-model-core"
          "molten-resources-core"
          "molten-retention-core"
          "molten-runtime-admission-core"
          "molten-runtime-policy-shell"
          "molten-runtime-support"
          "molten-service-fsm-core"
          "molten-service-hardening-shell"
          "molten-spacewasm"
          "molten-transport-fabric"
          "molten-vault-core"
          "molten-vault-shell"
          "molten-wasm-policy-core"
          "molten-world-commit-merge"
          "molten-world-head"
          "molten-world-ops"
          "molten-world-promotion"
          "molten-world-replay"
          "molten-world-snapshot"
          "molten-world-verification"
          "molten-world-witness"
        ];
        overflowCheckedCrate = attrs: {
          extraRustcOpts = (attrs.extraRustcOpts or [ ]) ++ [
            "-C"
            "overflow-checks=on"
          ];
        };
        workspaceCrateOverrides = pkgs.lib.genAttrs moltenOwnedCrates (_name: overflowCheckedCrate) // {
          # Cargo's self dev-dependency unifies this feature into the unit graph.
          # Strip it and its Cargo metadata for non-test derivations.
          molten =
            attrs:
            let
              features = pkgs.lib.filter (feature: feature != "test-fixtures" || (attrs.buildTests or false)) (
                attrs.features or [ ]
              );
            in
            (overflowCheckedCrate attrs)
            // {
              inherit features;
              CARGO_CFG_FEATURE = pkgs.lib.concatStringsSep "," features;
            };
          # The root crate's dev-dependency enables this crate's `test-seams` lock hook, and Cargo
          # resolves one shared molten-node-host unit for the plan. Strip it from every derivation here.
          # unit2nix's per-member test graph gives only its target member dev-dependencies and reuses
          # this normal derivation for all other crates, so the root test build would lose the hook too.
          # `moltenRootTestBinaries` therefore links a second molten-node-host derivation that re-adds
          # the feature through buildRustCrate's `features` argument, which this override never sees.
          # Release packages keep the hook-free derivation; node-host's own tests use `cfg(test)`.
          molten-node-host =
            attrs:
            let
              features = pkgs.lib.filter (feature: feature != "test-seams") (attrs.features or [ ]);
            in
            (overflowCheckedCrate attrs)
            // {
              inherit features;
              CARGO_CFG_FEATURE = pkgs.lib.concatStringsSep "," features;
            };
          # The root crate's dev-dependency also enables molten-fastpath-core's `test-fixtures`, the
          # experimental loopback harness selection of operator decision D1. Strip it the same way;
          # `moltenRootTestBinaries` re-adds it, and `checks.fastpath-loopback-release-guard` proves
          # `packages.molten` links the fixture-free derivation. The crate's own tests run without it.
          molten-fastpath-core =
            attrs:
            let
              features = pkgs.lib.filter (feature: feature != "test-fixtures") (attrs.features or [ ]);
            in
            (overflowCheckedCrate attrs)
            // {
              inherit features;
              CARGO_CFG_FEATURE = pkgs.lib.concatStringsSep "," features;
            };
          # The root crate's dev-dependency enables molten-fabric-durability's `test-fixtures` so
          # root tests can use `FaultDisk`, `profile`, and `descriptor` fixtures. Strip it for
          # non-test derivations; `moltenRootTestBinaries` re-adds it.
          molten-fabric-durability =
            attrs:
            let
              features = pkgs.lib.filter (feature: feature != "test-fixtures") (attrs.features or [ ]);
            in
            (overflowCheckedCrate attrs)
            // {
              inherit features;
              CARGO_CFG_FEATURE = pkgs.lib.concatStringsSep "," features;
            };
          # The root crate's dev-dependency enables molten-fabric-time's `test-fixtures` so root
          # tests can construct an ExtensionTimeContext snapshot. Strip it for non-test derivations;
          # `moltenRootTestBinaries` re-adds it.
          molten-fabric-time =
            attrs:
            let
              features = pkgs.lib.filter (feature: feature != "test-fixtures") (attrs.features or [ ]);
            in
            (overflowCheckedCrate attrs)
            // {
              inherit features;
              CARGO_CFG_FEATURE = pkgs.lib.concatStringsSep "," features;
            };
          # The root crate's dev-dependency enables molten-fabric-transport's `test-fixtures` so root
          # tests can use cross-process listener/client fixtures, unicast test bindings, and probes.
          # Strip it for non-test derivations; `moltenRootTestBinaries` re-adds it.
          molten-fabric-transport =
            attrs:
            let
              features = pkgs.lib.filter (feature: feature != "test-fixtures") (attrs.features or [ ]);
            in
            (overflowCheckedCrate attrs)
            // {
              inherit features;
              CARGO_CFG_FEATURE = pkgs.lib.concatStringsSep "," features;
            };
          # Embeds `../../Cargo.toml` and `../../dylint.toml` from the repository root, and strips
          # `test-fixtures` for non-test derivations (`moltenRootTestBinaries` re-adds it).
          molten-octet =
            attrs:
            let
              features = pkgs.lib.filter (feature: feature != "test-fixtures") (attrs.features or [ ]);
            in
            (overflowCheckedCrate attrs)
            // {
              inherit features;
              CARGO_CFG_FEATURE = pkgs.lib.concatStringsSep "," features;
              src = sourceForConfigChecks;
              sourceRoot = "source/crates/molten-octet";
            };
          # Embeds `../../tests/evidence-matrix.ncl` from the repository root.
          molten-service-hardening-shell =
            attrs:
            (overflowCheckedCrate attrs)
            // {
              src = sourceForConfigChecks;
              sourceRoot = "source/crates/molten-service-hardening-shell";
            };
          # Embeds `../../config/spacewasm/fixturepolicy.json` from the repository root.
          molten-spacewasm =
            attrs:
            (overflowCheckedCrate attrs)
            // {
              src = sourceForConfigChecks;
              sourceRoot = "source/crates/molten-spacewasm";
            };
          # nickel-lang-core's Nix FFI is disabled in this workspace.
          nickel-lang-core = attrs: { };
          # verus_prettyplease vendors its implementation; no native library is needed.
          verus_prettyplease = attrs: { };
          # Keep the full immutable producer tree for governed adapter/Wasm fixtures.
          kamacite-core = attrs: {
            src = kamaciteSource;
            sourceRoot = "source/crates/kamacite-core";
          };
          # Two git revisions of content-identity-core@0.1.0 coexist in Cargo.lock (basalt pins
          # 17a08318 while molten-core/schema-* pin 7f55597b). buildRustCrate derives `-C metadata`
          # from crateName + version + features + deps without hashing src, causing rlib filename
          # collisions in target/deps. Append SemVer build metadata from the immutable src path.
          content-identity-core = attrs: {
            version = "${attrs.version}+${
              builtins.substring 0 8 (
                builtins.hashString "sha256" (builtins.unsafeDiscardStringContext (toString attrs.src))
              )
            }";
          };
        };
        mkUnit2nixWorkspace =
          {
            enableKache ? false,
            cacheDir ? kacheCacheDir,
            keySalt ? kacheKeySalt,
            src ? ./.,
            resolvedJson ? "${src}/build-plan.json",
          }:
          unit2nix.lib.${system}.buildFromUnitGraph {
            pkgs = unit2nixPkgs;
            inherit rustToolchain src;
            # Keep unit graphs checked in so package evaluation does not
            # depend on unit2nix IFD.
            inherit resolvedJson;
            clippyArgs = [
              "-D"
              "warnings"
            ];
            buildRustCrateForPkgs = mkBuildRustCrateForPkgs { inherit enableKache cacheDir keySalt; };
            extraCrateOverrides = workspaceCrateOverrides;
          };

        ws = mkUnit2nixWorkspace { enableKache = false; };
        releasePolicyWs = mkUnit2nixWorkspace {
          enableKache = false;
          resolvedJson = ./release-policy-build-plan.json;
        };
        samplePgo =
          if system == "x86_64-linux" then
            import ./nix/sample-pgo-experiment.nix {
              pkgs = unit2nixPkgsBase;
              inherit unit2nix;
              source = ./.;
              extraCrateOverrides = workspaceCrateOverrides;
            }
          else
            null;
        dependencyAudit = import ./nix/dependency-audit.nix {
          inherit pkgs rustToolchain releasePolicyPkg;
        };
        fastpathQuint = import ./nix/consensus-fastpath-quint.nix { inherit pkgs; };
        kacheWs = mkUnit2nixWorkspace { enableKache = true; };
        kacheWrappedRust = mkUnit2nixRust { enableKache = true; };

        doltliteRevision = "10170ed82c1b12414db8d1b29d2fe9ea2a72fd88";
        doltliteShortRevision = "10170ed8";
        doltliteSourceAdmitted =
          assert pkgs.lib.assertMsg (
            doltlite-src.rev == doltliteRevision
          ) "Molten DoltLite source input drifted";
          true;
        doltliteOracle =
          assert doltliteSourceAdmitted;
          pkgs.stdenv.mkDerivation {
            pname = "molten-doltlite-oracle";
            version = doltliteShortRevision;
            src = doltlite-src;
            nativeBuildInputs = [ pkgs.gnumake ];
            buildInputs = [ pkgs.zlib ];
            configurePhase = ''
              runHook preConfigure
              mkdir build
              (cd build && ../configure --prefix="$out")
              runHook postConfigure
            '';
            buildPhase = ''
              runHook preBuild
              make -C build -j"$NIX_BUILD_CORES" \
                DOLTLITE_ENABLE_REMOTES=0 \
                DOLTLITE_VEC1=0 \
                DOLTLITE_VERSION=${doltliteShortRevision} \
                doltlite doltlite-lib \
                detached_head_test concurrent_commit_test vc_concurrency_test \
                multi_process_test multi_process_gc_test gc_tip_survival_test \
                corruption_test commit_deserialize_test \
                catalog_serialize_determinism_test serialize_pending_test
              runHook postBuild
            '';
            installPhase = ''
              runHook preInstall
              mkdir -p "$out/bin" "$out/lib" "$out/include" "$out/share/molten-doltlite-oracle/contracts"
              install -m755 build/doltlite "$out/bin/doltlite"
              install -m644 build/libdoltlite.a "$out/lib/libdoltlite.a"
              install -m644 build/doltlite.h "$out/include/doltlite.h"
              install -m644 LICENSE.md APACHE_LICENSE "$out/share/molten-doltlite-oracle/"
              install -m644 test/sqlite_compatibility_contract.tsv \
                test/concurrency_contract.tsv test/storage_format_contract.tsv \
                "$out/share/molten-doltlite-oracle/contracts/"
              mkdir -p "$out/libexec/molten-doltlite-oracle"
              install -m755 build/detached_head_test build/concurrent_commit_test \
                build/vc_concurrency_test build/multi_process_test \
                build/multi_process_gc_test build/gc_tip_survival_test \
                build/corruption_test build/commit_deserialize_test \
                build/catalog_serialize_determinism_test build/serialize_pending_test \
                "$out/libexec/molten-doltlite-oracle/"
              runHook postInstall
            '';
          };
        moltenPkg = ws.workspaceMembers."molten-cli".build;
        moltenNodeHostPkg = ws.workspaceMembers."molten-node-host".build;
        moltenExecutableExtentPkg = ws.workspaceMembers."molten-executable-extent".build;
        moltenPreservesShellPkg = ws.workspaceMembers."molten-preserves-shell".build;
        moltenProllyMapPkg = ws.workspaceMembers."molten-prolly-map".build;
        moltenWorldOpsPkg = ws.workspaceMembers."molten-world-ops".build;
        moltenWorldVerificationPkg = ws.workspaceMembers."molten-world-verification".build;
        moltenLaunchPeeringPkg = ws.workspaceMembers."molten-launch-peering".build;
        moltenWorldCommitMergePkg = ws.workspaceMembers."molten-world-commit-merge".build;
        moltenRuntimeSupportPkg = ws.workspaceMembers."molten-runtime-support".build;
        moltenSpacewasmPkg = ws.workspaceMembers."molten-spacewasm".build;
        moltenTransportFabricPkg = ws.workspaceMembers."molten-transport-fabric".build;
        moltenFabricExecutionPkg = ws.workspaceMembers."molten-fabric-execution".build;
        moltenLocalMaterializationPkg = ws.workspaceMembers."molten-local-materialization".build;
        moltenDedupePkg = ws.workspaceMembers."molten-dedupe".build;
        moltenProfileConfigCorePkg = ws.workspaceMembers."molten-profile-config-core".build;
        moltenProtocolClusterCorePkg = ws.workspaceMembers."molten-protocol-cluster-core".build;
        moltenEvidenceClusterShellPkg = ws.workspaceMembers."molten-evidence-cluster-shell".build;
        moltenDistributedMultinodeCorePkg = ws.workspaceMembers."molten-distributed-multinode-core".build;
        moltenServiceHardeningShellPkg = ws.workspaceMembers."molten-service-hardening-shell".build;
        moltenRuntimePolicyShellPkg = ws.workspaceMembers."molten-runtime-policy-shell".build;
        moltenComputeCapacityPkg = ws.workspaceMembers."molten-compute-capacity".build;
        moltenFabricCryptoIdentityPkg = ws.workspaceMembers."molten-fabric-crypto-identity".build;
        moltenWorldHeadPkg = ws.workspaceMembers."molten-world-head".build;
        moltenWorldPromotionPkg = ws.workspaceMembers."molten-world-promotion".build;
        moltenWorldWitnessPkg = ws.workspaceMembers."molten-world-witness".build;
        moltenWorldSnapshotPkg = ws.workspaceMembers."molten-world-snapshot".build;
        moltenWorldReplayPkg = ws.workspaceMembers."molten-world-replay".build;
        moltenDagSyncPkg = ws.workspaceMembers."molten-dag-sync".build;
        moltenDescriptorPkg = ws.workspaceMembers."molten-descriptor".build;
        moltenCellsPkg = ws.workspaceMembers."molten-cells".build;
        moltenOctetPkg = ws.workspaceMembers."molten-octet".build;
        moltenPlaybackPkg = ws.workspaceMembers."molten-playback".build;
        moltenArtifactsPkg = ws.workspaceMembers."molten-artifacts".build;
        moltenCoordinationDeliveryPkg = ws.workspaceMembers."molten-coordination-delivery".build;
        moltenActionsPkg = ws.workspaceMembers."molten-actions".build;
        moltenAuthorityShellPkg = ws.workspaceMembers."molten-authority-shell".build;
        moltenCapabilitiesShellPkg = ws.workspaceMembers."molten-capabilities-shell".build;
        moltenEngineShellPkg = ws.workspaceMembers."molten-engine-shell".build;
        moltenPhasesShellPkg = ws.workspaceMembers."molten-phases-shell".build;
        moltenFabricDurabilityPkg = ws.workspaceMembers."molten-fabric-durability".build;
        moltenFabricMembershipPkg = ws.workspaceMembers."molten-fabric-membership".build;
        moltenFabricTimePkg = ws.workspaceMembers."molten-fabric-time".build;
        moltenFabricTransportPkg = ws.workspaceMembers."molten-fabric-transport".build;
        moltenVaultShellPkg = ws.workspaceMembers."molten-vault-shell".build;
        releasePolicyPkg = releasePolicyWs.rootCrate.build;
        checksCommon = import ./nix/checks/common.nix {
          inherit pkgs ws;
        };
        moltenRootTestBinaries = checksCommon.moltenRootTestBinaries;
        moltenTestBinaries = checksCommon.moltenTestBinaries;
        targetTriple = pkgs.stdenv.hostPlatform.rust.rustcTarget;
        rustLibDir = "${rustToolchain}/lib/rustlib/${targetTriple}/lib";
        nextestCi = pkgs.writeShellApplication {
          name = "molten-nextest-ci";
          runtimeInputs = [
            rustToolchain
            pkgs.cargo-nextest
            pkgs.nickel
            fastpathQuint.quint
          ];
          text = ''
            exec cargo nextest run --profile ci "$@"
          '';
        };
        sourceForConfigChecks = pkgs.lib.cleanSourceWith {
          src = ./.;
          filter =
            path: type:
            let
              base = baseNameOf path;
            in
            !(base == ".direnv" || base == ".git") && path != "${toString ./.}/target";
        };
        # r[impl molten.fabric_consistency.production_admission_source_binding]
        # The startup source binding covers the whole source tree except the one file that names a
        # binding: the production-admission registration, whose environment policies name the
        # `binding.json` ref they admit. A commit that authors a policy therefore leaves the binding
        # it names byte-identical, so the policy can name the binding of the tree it lives in.
        startupBindingSource = pkgs.lib.cleanSourceWith {
          src = sourceForConfigChecks;
          filter = path: _type: path != "${toString ./.}/config/consensus-production-admission/registration.ncl";
        };
        startupGatePkgs = import octet-toolchain.inputs.nixpkgs {
          inherit system;
          overlays = [ (import octet-toolchain.inputs.rust-overlay) ];
        };
        startupGateCompiler = startupGatePkgs.rust-bin.fromRustupToolchainFile "${octet-toolchain}/rust-toolchain.toml";
        startupSourceBinding = import ./nix/startup-source-binding.nix {
          inherit pkgs rustToolchain;
          source = startupBindingSource;
          gateCompiler = startupGateCompiler;
          buildCandidate = src: (mkUnit2nixWorkspace { inherit src; }).workspaceMembers."molten-cli".build;
          buildGate =
            source:
            import ./nix/startup-octet-cohort.nix {
              inherit pkgs system source localGitSources;
              octet = octet-toolchain;
              gateCompiler = startupGateCompiler;
            };
        };
        # Package names of every workspace member, read from the manifests so a new member joins the
        # workspace Octet run and its scope check without a second list to maintain. A `<dir>/<prefix>*`
        # member expands to every directory under `<dir>` whose name starts with `<prefix>`, as Cargo
        # does; any other glob form fails evaluation rather than being misread.
        workspaceMemberPaths = builtins.concatMap (
          member:
          let
            hasGlobMark =
              text:
              builtins.any (mark: pkgs.lib.hasInfix mark text) [
                "*"
                "?"
                "["
              ];
            parent = builtins.dirOf member;
            name = builtins.baseNameOf member;
            prefix = pkgs.lib.removeSuffix "*" name;
          in
          if !(hasGlobMark member) then
            [ member ]
          else if pkgs.lib.hasSuffix "*" name && !(hasGlobMark parent) && !(hasGlobMark prefix) then
            map (entry: "${parent}/${entry}") (
              builtins.attrNames (
                pkgs.lib.filterAttrs (entry: type: type == "directory" && pkgs.lib.hasPrefix prefix entry) (
                  builtins.readDir (./. + "/${parent}")
                )
              )
            )
          else
            throw "unsupported workspace member glob ${member}: expected <dir>/<prefix>*"
        ) rootCargoManifest.workspace.members;
        workspacePackageNames = map (
          member: (builtins.fromTOML (builtins.readFile (./. + "/${member}/Cargo.toml"))).package.name
        ) workspaceMemberPaths;
        # r[impl molten.evidence_gates.ci_octet_and_cairn_hermetic]
        # The startup gate's pinned Octet cohort, run over every workspace member, which
        # `[workspace.metadata.octet] default_scope` also lists; `checks.octet-workspace` denies any finding.
        # The planted run adds one molten-core violation that must surface.
        workspaceOctetFindings = import ./nix/startup-octet-cohort.nix {
          inherit pkgs system localGitSources;
          source = sourceForConfigChecks;
          octet = octet-toolchain;
          gateCompiler = startupGateCompiler;
          name = "molten-workspace-octet-findings";
          runs = ''
            export CARGO_TARGET_DIR="$NIX_BUILD_TOP/workspace-target"
            cargo octet check ${pkgs.lib.concatMapStringsSep " " (package: "-p ${package}") workspacePackageNames} \
              --artifact-dir "$out/workspace"
            cmp Cargo.lock ${sourceForConfigChecks}/Cargo.lock
            printf '\n%s\n' 'pub fn planted_octet_violation(value: Option<u8>) -> u8 { value.unwrap() }' \
              >> crates/molten-core/src/codec.rs
            cargo octet check -p molten-core --artifact-dir "$out/planted"
          '';
        };
        cairnValidator = cairn-validator.packages.${system}.cairn;
        # r[impl molten.testing.feature_and_ignore_ci_accounting]
        featureMatrix = import ./nix/feature-matrix.nix {
          inherit pkgs rustToolchain doltliteOracle;
          source = sourceForConfigChecks;
          vendor = workspaceOctetFindings.vendor;
          defaultTestBinaries = moltenTestBinaries;
          extraInputs = [
            pkgs.nickel
            fastpathQuint.quint
          ];
        };
        # Runtime-only single-vCPU ChaosControl guest closure: guest node executable, measured
        # closure, closure image and disposable-key manifest signature (docs/chaoscontrol-guest-node.md).
        chaosControlGuest = import ./nix/chaoscontrol-guest.nix {
          inherit pkgs rustToolchain;
          source = sourceForConfigChecks;
          vendor = workspaceOctetFindings.vendor;
          sourceRevision = self.rev or "unavailable";
        };
        moltenReadinessVerifier = pkgs.writeShellScriptBin "onixos-molten-readiness-verifier" ''
          exec ${startupSourceBinding}/bin/molten reliability verify-readiness "$@"
        '';
        tpm2SealedIdentity = import ./nix/tpm2-identity.nix {
          inherit pkgs rustLibDir;
          testBinaries = checksCommon.moltenFabricCryptoIdentityTestBinaries;
          source = sourceForConfigChecks;
        };
        vmSignedSourceCheck = import ./nix/vm-signed-source-check.nix {
          inherit pkgs startupSourceBinding sourceForConfigChecks;
          moltenVmNodeModule = moltenVmNodeModule;
        };

        vmMoltenModule = import ./nix/vm-molten-module.nix {
          inherit pkgs startupSourceBinding;
          moltenModule = self.nixosModules.molten;
        };

        # `sourceBinding` is the signed output a node admits, or null for an unsigned node.
        moltenVmNodeModule =
          sourceBinding: nodeId:
          { pkgs, ... }:
          let
            inherit (pkgs) lib;
            provisionSourceGate = sourceBinding != null;
            nodeBinary = if provisionSourceGate then sourceBinding else moltenPkg;
            sourceTrustProvision = pkgs.writeShellScript "molten-vm-source-trust-${nodeId}" ''
              set -euo pipefail
              state=/var/lib/molten
              install -d -m 0700 -o molten -g molten "$state"
              if [ ! -f "$state/source-gate-trust.json" ]; then
                # Only this privileged VM fixture setup can read the local signing key.
                key_root=/var/lib/molten-source-gate
                install -d -m 0700 "$key_root"
                key="$key_root/signing-key"
                nix --extra-experimental-features 'nix-command blake3-hashes' \
                  key generate-secret --key-name molten-vm-source-gate > "$key"
                chmod 600 "$key"
                public=$(nix --extra-experimental-features 'nix-command blake3-hashes' \
                  key convert-secret-to-public < "$key")
                nix --extra-experimental-features 'nix-command blake3-hashes' \
                  store sign --key-file "$key" ${sourceBinding}
                binding=$(b3sum ${sourceBinding}/binding.json | cut -d' ' -f1)
                policy=$(b3sum ${sourceBinding}/policy | cut -d' ' -f1)
                profile=$(b3sum ${sourceBinding}/profile | cut -d' ' -f1)
                printf '{"schema":"molten-node-source-trust-v1","nix":"%s","output":"%s","public_key":"%s","selection":{"binding_ref":"blake3:%s","policy_ref":"blake3:%s","profile_ref":"blake3:%s"}}\n' \
                  "${pkgs.nix}/bin/nix" "${sourceBinding}" "$public" "$binding" "$policy" "$profile" \
                  > "$state/source-gate-trust.json"
                chown molten:molten "$state/source-gate-trust.json"
                chmod 600 "$state/source-gate-trust.json"
              fi
            '';
          in
          {
            virtualisation.graphics = false;
            networking.hostName = nodeId;
            users.groups = lib.optionalAttrs provisionSourceGate { molten = { }; };
            users.users = lib.optionalAttrs provisionSourceGate {
              molten = {
                isSystemUser = true;
                group = "molten";
              };
            };
            networking.firewall.enable = false;
            networking.extraHosts = ''
              192.168.1.1 node-a node_a
              192.168.1.2 node-b node_b
            '';
            environment.systemPackages = [
              nodeBinary
              pkgs.coreutils
              pkgs.gnugrep
              pkgs.iputils
            ]
            ++ lib.optionals provisionSourceGate [ pkgs.util-linux ];
            systemd.services.molten-node = {
              description = "Aspen node VM integration service";
              wantedBy = [ "multi-user.target" ];
              after = [ "network-online.target" ];
              wants = [ "network-online.target" ];
              path = [
                nodeBinary
                pkgs.coreutils
                pkgs.gnugrep
              ]
              ++ lib.optionals provisionSourceGate [
                pkgs.nix
                pkgs.b3sum
              ];
              serviceConfig = {
                Type = "oneshot";
                RemainAfterExit = true;
                StateDirectory = "molten";
                WorkingDirectory = "${sourceForConfigChecks}";
                ExecStop = "${nodeBinary}/bin/molten node stop --state-root /var/lib/molten --shutdown-out /var/lib/molten/vm-evidence/shutdown.preserves --receipt-out /var/lib/molten/vm-evidence/shutdown-control.preserves";
              }
              // lib.optionalAttrs provisionSourceGate {
                TimeoutStartSec = "3600";
                User = "molten";
                Group = "molten";
                StateDirectoryMode = "0700";
                NoNewPrivileges = true;
                CapabilityBoundingSet = "";
                AmbientCapabilities = "";
                ExecStartPre = [ "+${sourceTrustProvision}" ];
              };
              script = ''
                set -euo pipefail
                state=/var/lib/molten
                evidence="$state/vm-evidence"
                mkdir -p "$evidence"
                if [ ! -f "$state/config.preserves" ]; then
                  ${nodeBinary}/bin/molten node init \
                    --state-root "$state" \
                    --node-id "node:${nodeId}" \
                    --config-out "$evidence/node-config.preserves" \
                    --identity-receipt-out "$evidence/identity.preserves" \
                    > "$evidence/init.txt"
                fi
                ${nodeBinary}/bin/molten node run \
                  --state-root "$state" \
                  --startup-out "$evidence/startup.preserves" \
                  > "$evidence/run.txt"
                ${nodeBinary}/bin/molten node status \
                  --state-root "$state" \
                  --health-out "$evidence/health.preserves" \
                  --receipt-out "$evidence/status.preserves" \
                  > "$evidence/status.txt"
                ${nodeBinary}/bin/molten node run-loop \
                  --state-root "$state" \
                  --max-requests 1 \
                  --receipt-out "$evidence/control-loop.preserves" \
                  --heartbeat-out "$evidence/heartbeat.preserves" \
                  > "$evidence/run-loop.txt"
              '';
            };
            system.stateVersion = "24.11";
          };
      in
      {

        legacyPackages = pkgs.lib.optionalAttrs (system == "x86_64-linux") {
          sample-pgo = samplePgo;
          # KVM, explicitly invoked only: the OnixOS disposable live campaign (three signed Molten VMs plus a
          # controller on one host, keys generated in the run) over the guest runtime binding. OnixOS is
          # private, so it is a caller-supplied source, never a flake input or a `checks` output; run it with
          # scripts/live-reliability-campaign.sh (docs/reproducible-dependencies.md#onixos-live-reliability-rail).
          moltenLiveReliability =
            {
              onixosSource,
              onixosRevision,
              onixosNarHash,
              moltenRevision ? self.rev or self.dirtyRev or "unrecorded",
              # NAR hash of the Aspen tree the caller evaluated (scripts/live-reliability-campaign.sh).
              moltenNarHash ? self.narHash or "unrecorded",
            }:
            import ./nix/live-reliability/campaign.nix {
              inherit pkgs;
              onixos = {
                source = onixosSource;
                revision = onixosRevision;
                narHash = onixosNarHash;
              };
              binding = startupSourceBinding;
              revision = moltenRevision;
              narHash = moltenNarHash;
              nickel = nickelPackage;
              source = sourceForConfigChecks;
            };
        };

        packages = {
          default = moltenPkg;
          molten = moltenPkg;
          molten-cli = moltenPkg;
          # Runtime binding (`out`): what nodes and VM guests admit and carry.
          molten-startup-source-binding = startupSourceBinding;
          # Build attestation: kept on the build or approval host, verified by
          # `molten source-binding verify-attestation`, never deployed.
          molten-startup-source-attestation = startupSourceBinding.attestation;
          onixos-molten-readiness-verifier = moltenReadinessVerifier;
          molten-node-host = moltenNodeHostPkg;
          molten-executable-extent = moltenExecutableExtentPkg;
          molten-preserves-shell = moltenPreservesShellPkg;
          molten-prolly-map = moltenProllyMapPkg;
          molten-world-ops = moltenWorldOpsPkg;
          molten-world-verification = moltenWorldVerificationPkg;
          molten-launch-peering = moltenLaunchPeeringPkg;
          molten-world-commit-merge = moltenWorldCommitMergePkg;
          molten-runtime-support = moltenRuntimeSupportPkg;
          molten-spacewasm = moltenSpacewasmPkg;
          molten-transport-fabric = moltenTransportFabricPkg;
          molten-fabric-execution = moltenFabricExecutionPkg;
          molten-local-materialization = moltenLocalMaterializationPkg;
          molten-dedupe = moltenDedupePkg;
          molten-profile-config-core = moltenProfileConfigCorePkg;
          molten-protocol-cluster-core = moltenProtocolClusterCorePkg;
          molten-evidence-cluster-shell = moltenEvidenceClusterShellPkg;
          molten-distributed-multinode-core = moltenDistributedMultinodeCorePkg;
          molten-service-hardening-shell = moltenServiceHardeningShellPkg;
          molten-runtime-policy-shell = moltenRuntimePolicyShellPkg;
          molten-compute-capacity = moltenComputeCapacityPkg;
          molten-fabric-crypto-identity = moltenFabricCryptoIdentityPkg;
          molten-world-head = moltenWorldHeadPkg;
          molten-world-promotion = moltenWorldPromotionPkg;
          molten-world-witness = moltenWorldWitnessPkg;
          molten-world-snapshot = moltenWorldSnapshotPkg;
          molten-world-replay = moltenWorldReplayPkg;
          molten-dag-sync = moltenDagSyncPkg;
          molten-descriptor = moltenDescriptorPkg;
          molten-cells = moltenCellsPkg;
          molten-octet = moltenOctetPkg;
          molten-playback = moltenPlaybackPkg;
          molten-artifacts = moltenArtifactsPkg;
          molten-coordination-delivery = moltenCoordinationDeliveryPkg;
          molten-actions = moltenActionsPkg;
          molten-authority-shell = moltenAuthorityShellPkg;
          molten-capabilities-shell = moltenCapabilitiesShellPkg;
          molten-engine-shell = moltenEngineShellPkg;
          molten-phases-shell = moltenPhasesShellPkg;
          molten-fabric-durability = moltenFabricDurabilityPkg;
          molten-fabric-membership = moltenFabricMembershipPkg;
          molten-fabric-time = moltenFabricTimePkg;
          molten-fabric-transport = moltenFabricTransportPkg;
          molten-vault-shell = moltenVaultShellPkg;
          aspen-vault = moltenVaultShellPkg;
          molten-release-policy = releasePolicyPkg;
          doltlite-oracle = doltliteOracle;
          molten-kache = kacheWs.workspaceMembers."molten-cli".build;
          molten-kache-rust = kacheWrappedRust;
          all = ws.allWorkspaceMembers;
        }
        // pkgs.lib.optionalAttrs (system == "x86_64-linux") {
          flux-profiler-cli = fluxProfilerCli;
          molten-chaoscontrol-guest = chaosControlGuest.package;
        };

        # Historical tracey verification marker referenced by
        # `evidence/tracey/runtime-spine-content-refs-direct-repairs.json` (superseded by
        # `crates/molten-protocol-session-core/src/tests/rules.rs`, still checked by
        # `checks.inherited-tracey-debt`).
        # r[verify molten.runtime_spine.canonical_content_refs.migration]
        checks =
          let
            # `scripts/ci-coverage.py ignored-tests` resolves `nix:<check>` rails by inspecting
            # each rail's single binding in `flake.nix` and any `./...nix` file it references.
            feature-matrix = featureMatrix;
            tpm2-sealed-identity = tpm2SealedIdentity;
            job-captured-nickel =
              (import ./nix/checks/feature-matrix.nix {
                inherit
                  pkgs
                  system
                  rustLibDir
                  sourceForConfigChecks
                  moltenTestBinaries
                  featureMatrix
                  fluxProfilerCli
                  chaosControlGuest
                  tpm2SealedIdentity
                  ;
              }).job-captured-nickel;
            modularChecks = import ./nix/checks {
              inherit
                pkgs
                nixpkgs
                system
                self
                unit2nix
                onixpkgs
                rustToolchain
                targetTriple
                rustLibDir
                nickelPackage
                ws
                releasePolicyWs
                mkUnit2nixWorkspace
                mkUnit2nixRust
                kacheCacheDir
                kacheKeySalt
                moltenPkg
                releasePolicyPkg
                moltenOwnedCrates
                moltenRootTestBinaries
                moltenTestBinaries
                sourceForConfigChecks
                startupBindingSource
                startupSourceBinding
                moltenVmNodeModule
                workspacePackageNames
                workspaceOctetFindings
                octet-toolchain
                octetToolchainAdmitted
                cairn-validator
                cairnValidator
                valence-src
                basalt-src
                doltlite-src
                doltliteSourceAdmitted
                doltliteOracle
                artifactSource
                boundedExecRepository
                boundedExecRevision
                hardenedWasmtimeSource
                mantleWasmVerifierSource
                choregraphSource
                worldSnapshotSources
                executableExtentSource
                mantleExecutableExtentFixtureBindings
                kamaciteSource
                schemaMigrationSource
                transactionalReconciliationSource
                transactionalReconciliationRid
                dependencyAudit
                fastpathQuint
                featureMatrix
                fluxProfilerCli
                chaosControlGuest
                tpm2SealedIdentity
                ;
            };
          in
          modularChecks
          // {
            inherit feature-matrix;
          }
          // pkgs.lib.optionalAttrs (system == "x86_64-linux") {
            inherit tpm2-sealed-identity job-captured-nickel;
          };

        apps =
          pkgs.lib.optionalAttrs (system == "x86_64-linux") {
            sample-pgo-experiment = {
              type = "app";
              program = "${samplePgo.app}/bin/molten-sample-pgo-experiment";
            };
          }
          // {
            dependency-audit = {
              type = "app";
              program = "${dependencyAudit.app}/bin/molten-dependency-audit";
            };
            dependency-audit-controls = {
              type = "app";
              program = "${dependencyAudit.controlsApp}/bin/molten-dependency-audit-controls";
            };
            # Opt-in: the signed startup rail against real NixOS VMs. It is deliberately not a
            # check; a two-core VM needs far longer than a flake check's budget to measure the
            # source closure, and it proves the gate's mechanism with a VM-local signer, not
            # producer/operator independence.
            nixos-vm-multinode-signed = {
              type = "app";
              program = "${pkgs.writeShellScript "molten-vm-source-gate-signed" ''
                set -euo pipefail
                exec nix build -L --no-link '${vmSignedSourceCheck.drvPath}'
              ''}";
            };
            default = {
              type = "app";
              program = "${moltenPkg}/bin/molten";
              meta = {
                description = "Run the Aspen development CLI (molten)";
              };
            };
            molten = {
              type = "app";
              program = "${moltenPkg}/bin/molten";
              meta = {
                description = "Run the Aspen development CLI (molten)";
              };
            };
            nixos-vm-molten-module = {
              type = "app";
              program = "${pkgs.writeShellScript "molten-module-vm" ''
                set -euo pipefail
                exec nix build -L --no-link '${vmMoltenModule.drvPath}'
              ''}";
              meta = {
                description = "Boot the exported Aspen NixOS module in a VM (opt-in; not a flake check)";
              };
            };
            nextest-ci = {
              type = "app";
              program = "${nextestCi}/bin/molten-nextest-ci";
              meta = {
                description = "Run Aspen's cargo-nextest CI profile";
              };
            };
            # The pre-push hook and local strict validation use the same pinned validator and policy as
            # `checks.cairn-validate-strict`, never an unpinned sibling checkout.
            cairn-validate-strict = {
              type = "app";
              program = "${pkgs.writeShellScript "molten-cairn-validate-strict" ''
                set -euo pipefail
                exec ${cairnValidator}/bin/cairn validate --root . \
                  --policy ${cairnValidator}/share/cairn/cairn-policy.json --strict "$@"
              ''}";
              meta = {
                description = "Strict Cairn validation with the pinned validator and policy export";
              };
            };
          };

        # Storage conformance does not execute the separately pinned proof producers.
        devShells.object-storage-ci = pkgs.mkShell {
          nativeBuildInputs = [
            rustToolchain
            pkgs.pkg-config
            pkgs.clang
            pkgs.mold
            pkgs.git
            pkgs.python3
          ];
        };

        devShells.default = pkgs.mkShell {
          nativeBuildInputs = [
            rustToolchain
            pkgs.pkg-config
            pkgs.clang
            pkgs.mold
          ];

          # CLI tools for the embedded languages/protocols used by molten.
          packages = [
            pkgs.steel
            pkgs.nickel
            pkgs.wasmtime
            pkgs.cargo-nextest
            pkgs.cargo-watch
            pkgs.rust-analyzer
            unit2nix.packages.${system}.unit2nix
            # scripts/git-source-hashes.sh binds metadata-free git source hashes for unit2nix.
            pkgs.nix-prefetch-git
            pkgs.jq
            # The evidence-publication pre-commit hook checks grandfathered files by BLAKE3.
            pkgs.b3sum
            fastpathQuint.quint
            # Octet lint evidence comes from the catalogued octet-toolchain pin, never an ambient install.
            octet-toolchain.packages.${system}.cargo-octet
          ]
          ++ pkgs.lib.optionals pkgs.stdenv.isLinux [ pkgs.util-linux ]
          ++ pkgs.lib.optional (system == "x86_64-linux") fluxProfilerCli;

        };

        formatter = pkgs.nixpkgs-fmt;
      }
    )
    // {
      nixosModules.molten = import ./nix/modules/molten.nix;
      nixosModules.molten-coordination = import ./nix/modules/molten-coordination.nix;
    };
}
