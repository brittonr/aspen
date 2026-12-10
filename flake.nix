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
      url = "github:OnixResearch/onixpkgs/56a93169f4ace2394dc4c474c6d28911c24c35e7";
      inputs.nixpkgs.follows = "nixpkgs";
    };
    basalt-src = {
      url = "github:OnixResearch/basalt/89675cd4f585f837323c049e4a25f7b94c903038";
      flake = false;
    };
    bounded-exec-src = {
      url = "git+https://github.com/OnixResearch/bounded-exec.git?rev=29dac88ecded94457572db3fdfaaaab95fa91525";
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
      url = "github:OnixResearch/mantle/dd2bebab894688d07e7a29c75c1437f4ecc120df";
      flake = false;
    };
    artifact-src = {
      url = "git+https://github.com/OnixResearch/onix-artifact.git?rev=5f3962d7471d1547e044f57daeda72f56621fd52";
      flake = false;
    };
    choregraph-src = {
      url = "git+https://github.com/OnixResearch/choregraph.git?rev=318d4932d743fe4a583691efb54c070e351b0c1b";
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
      url = "github:OnixResearch/kamacite/d76fe4abe543724d8fc0ac4b362187caf2e27622";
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
      url = "github:OnixResearch/valence/9201074343cd9da0ffaf6ec9db690af5b445d663";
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
      url = "git+https://github.com/OnixResearch/release-channel.git?rev=fa389e19d5c9bd84cd75df914cc5418c70d92bfb";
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
      url = "github:OnixResearch/cairn/965591480848b144bd7e4e7288d3c17675f2ea31";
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
        artifactCargoDependencies = [
          artifactRootDependencies.artifact-auth-core
          artifactRootDependencies.artifact-auth-ed25519
          artifactRootDependencies.artifact-binding-core
          moltenCoreDependencies.artifact-auth-core
          moltenCoreDependencies.artifact-binding-core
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
        boundedExecRevision = "29dac88ecded94457572db3fdfaaaab95fa91525";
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
        mantleWasmVerifierRevision = "dd2bebab894688d07e7a29c75c1437f4ecc120df";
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
        choregraphRevision = "318d4932d743fe4a583691efb54c070e351b0c1b";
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
          artifactRootDependencies.executable-extent-linux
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
        vendoredSourcesCheck =
          pkgs.runCommand "molten-vendored-sources"
            {
              src = ./.;
              nativeBuildInputs = [
                pkgs.b3sum
                pkgs.git
                pkgs.python3
                nickelPackage
              ];
            }
            ''
              set -eu
              cd "$src"
              python3 scripts/test_vendored_sources.py
              python3 scripts/vendored-sources.py check --root .
              touch "$out"
            '';
        kamaciteRevision = "d76fe4abe543724d8fc0ac4b362187caf2e27622";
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
          "https://github.com/OnixResearch/basalt.git#89675cd4f585f837323c049e4a25f7b94c903038" =
            maybeCleanLocalGitSource basalt-src;
          "https://github.com/OnixResearch/valence.git#9201074343cd9da0ffaf6ec9db690af5b445d663" =
            maybeCleanLocalGitSource valence-src;
          "https://github.com/OnixResearch/release-channel.git#fa389e19d5c9bd84cd75df914cc5418c70d92bfb" =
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
          "molten"
          "molten-capability-authority-core"
          "molten-catalog-upgrades-core"
          "molten-composition-core"
          "molten-coordination-core"
          "molten-core"
          "molten-dataspace-core"
          "molten-evidence-proof-core"
          "molten-fastpath-core"
          "molten-job-dag-core"
          "molten-node-host"
          "molten-preserves-core"
          "molten-protocol-session-core"
          "molten-release-policy"
          "molten-raft-core"
          "molten-reliability-model-core"
          "molten-resources-core"
          "molten-retention-core"
          "molten-runtime-admission-core"
          "molten-service-fsm-core"
          "molten-wasm-policy-core"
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
          # nickel-lang-core's Nix FFI is disabled in this workspace.
          nickel-lang-core = attrs: { };
          # verus_prettyplease vendors its implementation; no native library is needed.
          verus_prettyplease = attrs: { };
          # Keep the full immutable producer tree for governed adapter/Wasm fixtures.
          kamacite-core = attrs: {
            src = kamaciteSource;
            sourceRoot = "source/crates/kamacite-core";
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
        # r[impl molten.testing.molten_core_no_std_ci_gate]
        # molten-core's no_std profile resolves its own unit graph, so dependency features come from
        # exactly `--no-default-features --features executable-extents` and are never unified with the
        # std consumers in build-plan.json. Regenerate with
        #   unit2nix -p molten-core --no-default-features --features executable-extents \
        #     -o molten-core-no-std-build-plan.json
        moltenCoreNoStdPlanPath = ./molten-core-no-std-build-plan.json;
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
            && !(builtins.elem "kamacite_core" dependencyNames)
            && stdEnabledCrates == [ ]
          ) "molten-core no_std plan must resolve --no-default-features --features executable-extents with no std feature in its linked closure";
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
        # The guard mutant patches `crates/molten-fastpath-core/src/quorate.rs`; the mutated workspace
        # rebuilds that path dependency, so the `fastpathquint` tests link the mutated admission guard.
        fastpathMutantWs = mkUnit2nixWorkspace {
          src = fastpathQuint.mutateSource sourceForConfigChecks;
        };
        # Explicit root test derivations: retain Cargo's test-support features without enabling them in
        # packages. workspaceCrateOverrides strips `test-fixtures` from molten and molten-fastpath-core and
        # `test-seams` from molten-node-host; buildRustCrate's own `features` argument re-adds them here.
        moltenRootTestBinaries =
          workspace:
          let
            withCargoFeatureEnv =
              drv:
              drv.overrideAttrs (old: {
                CARGO_CFG_FEATURE = pkgs.lib.concatStringsSep "," old.crateFeatures;
              });
            isNodeHost = dependency: dependency.crateName == "molten-node-host";
            nodeHostWithSeams = withCargoFeatureEnv (
              workspace.workspaceMembers."molten-node-host".build.override (old: {
                features = (old.features or [ ]) ++ [ "test-seams" ];
              })
            );
            isFastpathCore = dependency: dependency.crateName == "molten-fastpath-core";
            fastpathCoreWithFixtures = withCargoFeatureEnv (
              workspace.workspaceMembers."molten-fastpath-core".build.override (old: {
                features = (old.features or [ ]) ++ [ "test-fixtures" ];
              })
            );
          in
          withCargoFeatureEnv (
            (workspace.test.workspaceMembers."molten".build).override (old: {
              buildTests = true;
              features = (old.features or [ ]) ++ [ "test-fixtures" ];
              # molten is the only reverse dependency of molten-node-host and of molten-fastpath-core, so
              # no second copy of either is linked.
              dependencies =
                assert pkgs.lib.assertMsg (builtins.any isNodeHost old.dependencies)
                  "molten root tests must depend on molten-node-host";
                assert pkgs.lib.assertMsg (builtins.any isFastpathCore old.dependencies)
                  "molten root tests must depend on molten-fastpath-core";
                map (
                  dependency:
                  if isNodeHost dependency then
                    nodeHostWithSeams
                  else if isFastpathCore dependency then
                    fastpathCoreWithFixtures
                  else
                    dependency
                ) old.dependencies;
            })
          );
        fastpathMutantTests = moltenRootTestBinaries fastpathMutantWs;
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
        moltenPkg = ws.workspaceMembers."molten".build;
        moltenNodeHostPkg = ws.workspaceMembers."molten-node-host".build;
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
            # molten-preserves-core supplies canonical packed values and BLAKE3 identity.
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
              "molten-core"
              "molten-preserves-core"
              "schema-identity-core"
              "schema-migration-core"
              "serde"
              "serde_core"
              "transactional-reconciliation-core"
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
              "cfg-if"
              "constant_time_eq"
              "cpufeatures"
              "molten-evidence-proof-core"
              "molten-preserves-core"
              "molten-protocol-session-core"
              "molten-retention-core"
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
          # molten-preserves-core supplies the canonical packed values and BLAKE3 identity.
          "molten-evidence-proof-core" = {
            linkedAllowlist = [
              "arrayref"
              "arrayvec"
              "blake3"
              "cfg-if"
              "constant_time_eq"
              "cpufeatures"
              "molten-preserves-core"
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
            # molten-core (no default features) supplies the pure recovery reconciliation core.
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
              "molten-core"
              "schema-identity-core"
              "schema-migration-core"
              "serde"
              "serde_core"
              "transactional-reconciliation-core"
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
        noStdKernelPlanPath = name: ./nix/no-std-kernels + "/${name}.build-plan.json";
        noStdKernelPlan = name: builtins.fromJSON (builtins.readFile (noStdKernelPlanPath name));
        noStdKernelManifest = name: builtins.fromTOML (builtins.readFile (./crates + "/${name}/Cargo.toml"));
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
                pkgs.lib.splitString "\n" (builtins.readFile (./nix/no-std-kernels + "/${name}.inputs.b3"))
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
        releasePolicyPkg = releasePolicyWs.rootCrate.build;
        moltenTestBinaries = moltenRootTestBinaries ws;
        # r[impl molten.testing.ci_workspace_member_coverage]
        # Every workspace member's test binaries; each per-member graph adds only that member's dev-deps.
        # The no_std kernel crates run here under their default (std) feature set, like molten-core;
        # their no_std builds are gated separately by `checks.<kernel>-no-std`.
        memberTestBinaries =
          workspace: name: (workspace.test.workspaceMembers.${name}.build).override { buildTests = true; };
        workspaceTestBinarySets = pkgs.lib.genAttrs (builtins.attrNames noStdKernels) (memberTestBinaries ws) // {
          molten = moltenTestBinaries;
          molten-core = memberTestBinaries ws "molten-core";
          molten-node-host = memberTestBinaries ws "molten-node-host";
          # The workspace plan omits this member's binary target, which holds all of its unit tests; the
          # release-policy plan (generated with `--bin molten-release-policy`) carries it. Its tests embed
          # repository fixtures (`../../../config/...`), so the test build unpacks the whole source.
          molten-release-policy = (memberTestBinaries releasePolicyWs "molten-release-policy").overrideAttrs (_old: {
            src = sourceForConfigChecks;
            sourceRoot = "source/crates/molten-release-policy";
          });
        };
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
          buildCandidate = src: (mkUnit2nixWorkspace { inherit src; }).workspaceMembers."molten".build;
          buildGate =
            source:
            import ./nix/startup-octet-cohort.nix {
              inherit pkgs system source;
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
          inherit pkgs system;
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
        executableExtentOctetWorkspace = pkgs.runCommand "molten-executable-extent-octet-workspace" { } ''
          mkdir -p \
            "$out/src" \
            "$out/product/molten-core/src"
          cp ${./checks/executable-extent-octet/Cargo.toml} "$out/Cargo.toml"
          cp ${./checks/executable-extent-octet/Cargo.lock} "$out/Cargo.lock"
          cp ${./checks/executable-extent-octet/dylint.toml} "$out/dylint.toml"
          cp ${./checks/executable-extent-octet/src/lib.rs} "$out/src/lib.rs"
          substituteInPlace "$out/Cargo.toml" \
            --replace-fail 'vendor/executable-extent' '${executableExtentSource}' \
            --replace-fail 'vendor/artifact' '${artifactSource}'
          cp ${./checks/executable-extent-octet/molten-core.Cargo.toml} \
            "$out/product/molten-core/Cargo.toml"
          cp ${./checks/executable-extent-octet/molten-core.lib.rs} \
            "$out/product/molten-core/src/lib.rs"
          cp -R ${./src/executable_extent} "$out/product/executable_extent"
          cp -R ${./crates/molten-core/src/executable_extent} \
            "$out/product/molten-core/src/executable_extent"
        '';
        fabricExecutionOctetWorkspace = pkgs.runCommand "molten-fabric-execution-octet-workspace" { } ''
          mkdir -p "$out/src"
          cp ${./checks/fabric-execution-octet/Cargo.toml} "$out/Cargo.toml"
          cp ${./checks/fabric-execution-octet/Cargo.lock} "$out/Cargo.lock"
          cp ${./checks/fabric-execution-octet/dylint.toml} "$out/dylint.toml"
          cp ${./checks/fabric-execution-octet/src/lib.rs} "$out/src/lib.rs"
          cp ${./checks/fabric-execution-octet/src/fabric.rs} "$out/src/fabric.rs"
          cp -R ${./crates/molten-core/src/fabric_execution} "$out/src/fabric_execution"
        '';
        nativeSystemExtensionOctetWorkspace =
          pkgs.runCommand "molten-native-system-extension-octet-workspace" { }
            ''
              mkdir -p "$out/src/system_extension"
              cp ${./checks/native-system-extension-octet/Cargo.toml} "$out/Cargo.toml"
              cp ${./checks/native-system-extension-octet/Cargo.lock} "$out/Cargo.lock"
              cp ${./checks/native-system-extension-octet/dylint.toml} "$out/dylint.toml"
              cp ${./checks/native-system-extension-octet/src/lib.rs} "$out/src/lib.rs"
              cp ${./checks/native-system-extension-octet/src/system_extension/mod.rs} \
                "$out/src/system_extension/mod.rs"
              mkdir -p "$out/src/system_extension/generation"
              cp ${./crates/molten-core/src/system_extension/generation/mod.rs} \
                "$out/src/system_extension/generation/mod.rs"
              cp -R ${./crates/molten-core/src/system_extension/native_host} \
                "$out/src/system_extension/native_host"
              chmod -R u+w "$out/src/system_extension/native_host"
              cp ${./src/system_extension/native_host/materialization.rs} \
                "$out/src/system_extension/native_host/materialization.rs"
              printf '\nmod materialization;\npub use materialization::*;\n' \
                >> "$out/src/system_extension/native_host/mod.rs"
            '';
        worldCommitOctetWorkspace = pkgs.runCommand "molten-world-commit-octet-workspace" { } ''
          mkdir -p "$out/src"
          cp ${./checks/world-commit-octet/Cargo.toml} "$out/Cargo.toml"
          cp ${./checks/world-commit-octet/Cargo.lock} "$out/Cargo.lock"
          cp ${./checks/world-commit-octet/dylint.toml} "$out/dylint.toml"
          cp ${./checks/world-commit-octet/src/lib.rs} "$out/src/lib.rs"
          cp -R ${./crates/molten-core/src/worldcommit} "$out/src/world_commit"
        '';
        worldHeadOctetWorkspace = pkgs.runCommand "molten-world-head-octet-workspace" { } ''
          mkdir -p \
            "$out/src" \
            "$out/vendor/choregraph-history"
          cp ${./checks/world-head-octet/Cargo.toml} "$out/Cargo.toml"
          cp ${./checks/world-head-octet/Cargo.lock} "$out/Cargo.lock"
          cp ${./checks/world-head-octet/dylint.toml} "$out/dylint.toml"
          cp ${./checks/world-head-octet/src/lib.rs} "$out/src/lib.rs"
          cp ${./checks/world-head-octet/choregraph-history.Cargo.toml} \
            "$out/vendor/choregraph-history/Cargo.toml"
          cp -R ${choregraphSource}/crates/choregraph-history/src \
            "$out/vendor/choregraph-history/src"
          cp -R ${./crates/molten-core/src/worldcommit} "$out/src/world_commit"
          cp -R ${./crates/molten-core/src/world_head} "$out/src/world_head"
        '';
        worldMergeOctetWorkspace = pkgs.runCommand "molten-world-merge-octet-workspace" { } ''
          mkdir -p "$out/src" "$out/vendor/kamacite"
          cp ${./checks/world-merge-octet/Cargo.toml} "$out/Cargo.toml"
          cp ${./checks/world-merge-octet/Cargo.lock} "$out/Cargo.lock"
          cp ${./checks/world-merge-octet/dylint.toml} "$out/dylint.toml"
          cp ${./checks/world-merge-octet/src/lib.rs} "$out/src/lib.rs"
          cp -R ${kamaciteSource}/. "$out/vendor/kamacite/"
          chmod -R u+w "$out/vendor/kamacite"
          cp ${./checks/world-merge-octet/kamacite-core.Cargo.toml} \
            "$out/vendor/kamacite/crates/kamacite-core/Cargo.toml"
          cp -R ${./crates/molten-core/src/worldcommit} "$out/src/world_commit"
          cp -R ${./crates/molten-core/src/world_head} "$out/src/world_head"
          cp -R ${./crates/molten-core/src/world_merge} "$out/src/world_merge"
        '';
        worldDistributionOctetWorkspace = pkgs.runCommand "molten-world-distribution-octet-workspace" { } ''
          mkdir -p "$out/src"
          cp ${./checks/world-distribution-octet/Cargo.toml} "$out/Cargo.toml"
          cp ${./checks/world-distribution-octet/Cargo.lock} "$out/Cargo.lock"
          cp ${./checks/world-distribution-octet/dylint.toml} "$out/dylint.toml"
          cp ${./checks/world-distribution-octet/src/lib.rs} "$out/src/lib.rs"
          cp -R ${./crates/molten-core/src/content_replication} "$out/src/content_replication"
          cp -R ${./crates/molten-core/src/dag_sync} "$out/src/dag_sync"
          cp -R ${./crates/molten-core/src/worldcommit} "$out/src/world_commit"
          cp -R ${./crates/molten-core/src/world_distribution} "$out/src/world_distribution"
          cp -R ${./crates/molten-core/src/world_head} "$out/src/world_head"
        '';
        worldPromotionOctetWorkspace = pkgs.runCommand "molten-world-promotion-octet-workspace" { } ''
          mkdir -p "$out/src"
          cp ${./checks/world-promotion-octet/Cargo.toml} "$out/Cargo.toml"
          cp ${./checks/world-promotion-octet/Cargo.lock} "$out/Cargo.lock"
          cp ${./checks/world-promotion-octet/dylint.toml} "$out/dylint.toml"
          cp ${./checks/world-promotion-octet/src/lib.rs} "$out/src/lib.rs"
          cp -R ${./crates/molten-core/src/worldcommit} "$out/src/world_commit"
          cp -R ${./crates/molten-core/src/world_head} "$out/src/world_head"
          cp -R ${./crates/molten-core/src/world_promotion} "$out/src/world_promotion"
          cp -R ${./crates/molten-core/src/world_replay} "$out/src/world_replay"
        '';
        worldSnapshotOctetWorkspace = pkgs.runCommand "molten-world-snapshot-octet-workspace" { } ''
          mkdir -p \
            "$out/src" \
            "$out/vendor/molten-core/src" \
            "$out/vendor/chaoscontrol-snapshot-descriptor/src" \
            "$out/vendor/vm-cohort-core/src"
          cp ${./checks/world-snapshot-octet/Cargo.toml} "$out/Cargo.toml"
          cp ${./checks/world-snapshot-octet/Cargo.lock} "$out/Cargo.lock"
          cp ${./checks/world-snapshot-octet/dylint.toml} "$out/dylint.toml"
          cp ${./checks/world-snapshot-octet/src/lib.rs} "$out/src/lib.rs"
          substituteInPlace "$out/Cargo.toml" \
            --replace-fail '@CHAOSCONTROL_SRC@/crates/chaoscontrol-snapshot-descriptor' \
              'vendor/chaoscontrol-snapshot-descriptor' \
            --replace-fail '@VM_COHORT_SRC@/crates/vm-cohort-core' \
              'vendor/vm-cohort-core'
          cp ${./checks/world-snapshot-octet/molten-core.Cargo.toml} \
            "$out/vendor/molten-core/Cargo.toml"
          cp ${./checks/world-snapshot-octet/molten-core.lib.rs} \
            "$out/vendor/molten-core/src/lib.rs"
          cp -R ${./crates/molten-core/src/worldcommit} \
            "$out/vendor/molten-core/src/worldcommit"
          cp -R ${./crates/molten-core/src/world_snapshot} \
            "$out/vendor/molten-core/src/world_snapshot"
          cp ${./checks/world-snapshot-octet/chaoscontrol-snapshot-descriptor.Cargo.toml} \
            "$out/vendor/chaoscontrol-snapshot-descriptor/Cargo.toml"
          cp -R ${worldSnapshotSources.chaoscontrol}/crates/chaoscontrol-snapshot-descriptor/src/. \
            "$out/vendor/chaoscontrol-snapshot-descriptor/src/"
          cp ${worldSnapshotSources.vmCohort}/crates/vm-cohort-core/Cargo.toml \
            "$out/vendor/vm-cohort-core/Cargo.toml"
          cp -R ${worldSnapshotSources.vmCohort}/crates/vm-cohort-core/src/. \
            "$out/vendor/vm-cohort-core/src/"
          cp ${./src/world_snapshot/chaoscontrol.rs} "$out/src/chaoscontrol.rs"
          cp -R ${./src/world_snapshot/chaoscontrol} "$out/src/chaoscontrol"
          cp -R ${./src/world_snapshot/vm} "$out/src/vm"
        '';
        worldBenchmarkOctetWorkspace = pkgs.runCommand "molten-world-benchmark-octet-workspace" { } ''
          mkdir -p "$out/src"
          cp ${./checks/world-benchmark-octet/Cargo.toml} "$out/Cargo.toml"
          cp ${./checks/world-benchmark-octet/Cargo.lock} "$out/Cargo.lock"
          cp ${./checks/world-benchmark-octet/dylint.toml} "$out/dylint.toml"
          cp ${./checks/world-benchmark-octet/src/lib.rs} "$out/src/lib.rs"
          cp -R ${./crates/molten-core/src/world_benchmark} "$out/src/world_benchmark"
        '';
        worldAuthorityOctetWorkspace = pkgs.runCommand "molten-world-authority-octet-workspace" { } ''
          mkdir -p "$out/src" "$out/vendor/basalt"
          cp ${./checks/world-authority-octet/Cargo.toml} "$out/Cargo.toml"
          cp ${./checks/world-authority-octet/Cargo.lock} "$out/Cargo.lock"
          cp ${./checks/world-authority-octet/dylint.toml} "$out/dylint.toml"
          cp ${./checks/world-authority-octet/src/lib.rs} "$out/src/lib.rs"
          cp -R ${./crates/molten-core/src/world_branch_authority} \
            "$out/src/world_branch_authority"
          cp -R ${basalt-src}/. "$out/vendor/basalt/"
        '';
        worldReplayOctetWorkspace = pkgs.runCommand "molten-world-replay-octet-workspace" { } ''
          mkdir -p "$out/src"
          cp ${./checks/world-replay-octet/Cargo.toml} "$out/Cargo.toml"
          cp ${./checks/world-replay-octet/Cargo.lock} "$out/Cargo.lock"
          cp ${./checks/world-replay-octet/dylint.toml} "$out/dylint.toml"
          cp ${./checks/world-replay-octet/src/lib.rs} "$out/src/lib.rs"
          cp -R ${./crates/molten-core/src/worldcommit} "$out/src/world_commit"
          cp -R ${./crates/molten-core/src/world_replay} "$out/src/world_replay"
        '';
        worldOperatorOctetWorkspace = pkgs.runCommand "molten-world-operator-octet-workspace" { } ''
          mkdir -p "$out/src"
          cp ${./checks/world-operator-octet/Cargo.toml} "$out/Cargo.toml"
          cp ${./checks/world-operator-octet/Cargo.lock} "$out/Cargo.lock"
          cp ${./checks/world-operator-octet/dylint.toml} "$out/dylint.toml"
          cp ${./checks/world-operator-octet/src/lib.rs} "$out/src/lib.rs"
          cp -R ${./crates/molten-core/src/world_operator} "$out/src/world_operator"
        '';
        worldFaultsOctetWorkspace = pkgs.runCommand "molten-world-faults-octet-workspace" { } ''
          mkdir -p "$out/src"
          cp ${./checks/world-faults-octet/Cargo.toml} "$out/Cargo.toml"
          cp ${./checks/world-faults-octet/Cargo.lock} "$out/Cargo.lock"
          cp ${./checks/world-faults-octet/dylint.toml} "$out/dylint.toml"
          cp ${./checks/world-faults-octet/src/lib.rs} "$out/src/lib.rs"
          cp -R ${./crates/molten-core/src/world_faults} "$out/src/world_faults"
          cp -R ${./crates/molten-core/src/committed_stream} "$out/src/committed_stream"
          chmod u+w "$out/src/committed_stream/tests/mod.rs"
          cp ${./checks/world-faults-octet/empty-tests.rs} "$out/src/committed_stream/tests/mod.rs"
          chmod u+w "$out/src/world_faults/tests/mod.rs"
          cp ${./checks/world-faults-octet/empty-tests.rs} "$out/src/world_faults/tests/mod.rs"
        '';
        worldStateOracleOctetWorkspace = pkgs.runCommand "molten-world-state-oracle-octet-workspace" { } ''
          mkdir -p "$out/src"
          cp ${./checks/world-state-oracle-octet/Cargo.toml} "$out/Cargo.toml"
          cp ${./checks/world-state-oracle-octet/Cargo.lock} "$out/Cargo.lock"
          cp ${./checks/world-state-oracle-octet/dylint.toml} "$out/dylint.toml"
          cp ${./checks/world-state-oracle-octet/src/lib.rs} "$out/src/lib.rs"
          cp -R ${./crates/molten-core/src/world_state_oracle} "$out/src/world_state_oracle"
        '';
        prollyMapOctetWorkspace = pkgs.runCommand "molten-prolly-map-octet-workspace" { } ''
          mkdir -p "$out/src"
          cp ${./checks/prolly-map-octet/Cargo.toml} "$out/Cargo.toml"
          cp ${./checks/prolly-map-octet/Cargo.lock} "$out/Cargo.lock"
          cp ${./checks/prolly-map-octet/dylint.toml} "$out/dylint.toml"
          cp ${./checks/prolly-map-octet/src/lib.rs} "$out/src/lib.rs"
          cp -R ${./crates/molten-core/src/prolly_map} "$out/src/prolly_map"
          chmod -R u+w "$out/src/prolly_map"
          rm -rf "$out/src/prolly_map/tests"
          mkdir -p "$out/src/prolly_map/tests"
          cp ${./checks/prolly-map-octet/empty-tests.rs} "$out/src/prolly_map/tests/mod.rs"
        '';
        coordinationDeliveryOctetWorkspace =
          pkgs.runCommand "molten-coordination-delivery-octet-workspace" { }
            ''
              mkdir -p "$out/src"
              cp ${./checks/coordination-delivery-octet/Cargo.toml} "$out/Cargo.toml"
              cp ${./checks/coordination-delivery-octet/Cargo.lock} "$out/Cargo.lock"
              cp ${./checks/coordination-delivery-octet/dylint.toml} "$out/dylint.toml"
              cp ${./checks/coordination-delivery-octet/src/lib.rs} "$out/src/lib.rs"
              mkdir -p "$out/src/fabric"
              cp ${./checks/coordination-delivery-octet/src/fabric/mod.rs} \
                "$out/src/fabric/mod.rs"
              cp ${./checks/coordination-delivery-octet/src/fabric/time.rs} \
                "$out/src/fabric/time.rs"
              cp -R ${./crates/molten-core/src/coordination_delivery} "$out/src/coordination_delivery"
              chmod -R u+w "$out/src/coordination_delivery"
              rm -rf "$out/src/coordination_delivery/tests.rs"
              cp ${./checks/coordination-delivery-octet/empty-tests.rs} \
                "$out/src/coordination_delivery/tests.rs"
            '';
        nodeIngressOctetWorkspace = pkgs.runCommand "molten-node-ingress-octet-workspace" { } ''
          mkdir -p "$out/src"
          cp ${./checks/node-ingress-octet/Cargo.toml} "$out/Cargo.toml"
          cp ${./checks/node-ingress-octet/Cargo.lock} "$out/Cargo.lock"
          cp ${./checks/node-ingress-octet/dylint.toml} "$out/dylint.toml"
          cp ${./checks/node-ingress-octet/src/lib.rs} "$out/src/lib.rs"
          cp -R ${./crates/molten-core/src/node_ingress} "$out/src/node_ingress"
        '';
        addressableActorOctetWorkspace = pkgs.runCommand "molten-addressable-actor-octet-workspace" { } ''
          mkdir -p "$out/src"
          cp ${./checks/addressable-actor-octet/Cargo.toml} "$out/Cargo.toml"
          cp ${./checks/addressable-actor-octet/Cargo.lock} "$out/Cargo.lock"
          cp ${./checks/addressable-actor-octet/dylint.toml} "$out/dylint.toml"
          cp ${./checks/addressable-actor-octet/src/lib.rs} "$out/src/lib.rs"
          cp ${./checks/addressable-actor-octet/src/fabric.rs} "$out/src/fabric.rs"
          mkdir -p "$out/src/system_extension"
          cp ${./checks/addressable-actor-octet/src/system_extension/mod.rs} \
            "$out/src/system_extension/mod.rs"
          mkdir -p "$out/src/system_extension/generation"
          cp ${./crates/molten-core/src/system_extension/generation/mod.rs} \
            "$out/src/system_extension/generation/mod.rs"
          cp -R ${./crates/molten-core/src/addressable_actor} "$out/src/addressable_actor"
          chmod -R u+w "$out/src/addressable_actor"
          rm -rf "$out/src/addressable_actor/tests"
          cp ${./checks/addressable-actor-octet/empty-tests.rs} \
            "$out/src/addressable_actor/tests.rs"
        '';
        vmSignedSourceCheck = import ./nix/vm-signed-source-check.nix {
          inherit pkgs startupSourceBinding sourceForConfigChecks;
          moltenVmNodeModule = moltenVmNodeModule;
        };

        # VM guests admit the runtime output of the v2 binding: its Nix closure is the candidate
        # runtime closure only. The build attestation (`startupSourceBinding.attestation`) never
        # enters a guest store.
        vmMultinodeCheck = import ./nix/vm-multinode-check.nix {
          inherit pkgs sourceForConfigChecks;
          sourceBinding = startupSourceBinding;
          moltenVmNodeModule = moltenVmNodeModule;
        };

        # The runtime output's whole closure contains no derivation and stays under its bound.
        startupSourceBindingRuntimeClosureCheck = import ./nix/startup-source-binding-closure-check.nix {
          inherit pkgs startupSourceBinding;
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
          # Runtime binding (`out`): what nodes and VM guests admit and carry.
          molten-startup-source-binding = startupSourceBinding;
          # Build attestation: kept on the build or approval host, verified by
          # `molten source-binding verify-attestation`, never deployed.
          molten-startup-source-attestation = startupSourceBinding.attestation;
          onixos-molten-readiness-verifier = moltenReadinessVerifier;
          molten-node-host = moltenNodeHostPkg;
          molten-release-policy = releasePolicyPkg;
          doltlite-oracle = doltliteOracle;
          molten-kache = kacheWs.workspaceMembers."molten".build;
          molten-kache-rust = kacheWrappedRust;
          all = ws.allWorkspaceMembers;
        }
        // pkgs.lib.optionalAttrs (system == "x86_64-linux") {
          flux-profiler-cli = fluxProfilerCli;
          molten-chaoscontrol-guest = chaosControlGuest.package;
        };

        checks =
          let
            capStdStoreAuthorityCheck =
              pkgs.runCommand "molten-cap-std-store-authority"
                {
                  nativeBuildInputs = [ pkgs.ast-grep ];
                  src = sourceForConfigChecks;
                }
                ''
                  set -euo pipefail
                  cd "$src"
                  rule=tools/ast-grep/runtime-authority/rules/store-ambient-filesystem-call.yml
                  positive=tools/ast-grep/runtime-authority/fixtures/positive/store_ambient_filesystem_calls.rs
                  if ast-grep scan --rule "$rule" --json=compact "$positive" > "$TMPDIR/positive.json"; then
                    echo "blocking store fixture unexpectedly produced no findings" >&2
                    exit 1
                  fi
                  ast-grep scan --rule "$rule" --json=compact \
                    tools/ast-grep/runtime-authority/fixtures/negative/store_capability_shells.rs \
                    tools/ast-grep/runtime-authority/fixtures/negative/tests/adversarial_store_setup.rs \
                    > "$TMPDIR/negative.json"
                  ast-grep scan --rule "$rule" --json=compact \
                    src/artifacts/parts/mod \
                    src/chunk/store.rs \
                    src/chunk/store \
                    src/retention \
                    crates/molten-retention-core/src \
                    src/remote/parts/dataspace \
                    src/iroh/parts/exchange \
                    > "$TMPDIR/converted.json"
                  touch "$out"
                '';
            capStdTestWorkspaceCheck =
              pkgs.runCommand "molten-cap-std-test-workspaces"
                {
                  nativeBuildInputs = [ pkgs.ast-grep ];
                  src = sourceForConfigChecks;
                }
                ''
                  set -euo pipefail
                  cd "$src"
                  rule=tools/ast-grep/runtime-authority/rules/test-ambient-temp-workspace.yml
                  positive=tools/ast-grep/runtime-authority/fixtures/positive/test_ambient_temp_workspace.rs
                  if ast-grep scan --rule "$rule" --json=compact "$positive" > "$TMPDIR/positive.json"; then
                    echo "blocking test-workspace fixture unexpectedly produced no findings" >&2
                    exit 1
                  fi
                  ast-grep scan --rule "$rule" --json=compact \
                    tools/ast-grep/runtime-authority/fixtures/negative/test_capability_workspace.rs \
                    > "$TMPDIR/negative.json"
                  ast-grep scan --rule "$rule" --json=compact \
                    src/test/support.rs \
                    src/test/parts/support/p000/body.rs \
                    src/test/parts/support/p001/body.rs \
                    src/test/parts/support/p002/body.rs \
                    src/main/tests/ops/helpers.rs \
                    src/local_store/tests.rs \
                    src/chunk/store/tests/mod.rs \
                    src/retention/tests/verdicts.rs \
                    src/retention/tests/screening/forgery.rs \
                    src/remote/parts/dataspace/tests/m000/p001/body.rs \
                    src/iroh/parts/exchange/tests/m000/p001/body.rs \
                    src/evidence/parts/chain/tests/m000/p003/body.rs \
                    src/node/daemon/tests/lifecycle/startup.rs \
                    src/node/daemon/tests/lifecycle/mailbox.rs \
                    src/node/daemon/tests/lifecycle/looping.rs \
                    src/node/daemon/tests/services/loopbacks.rs \
                    src/node/daemon/tests/services/supervisors.rs \
                    tests/parts/cliharness/p000/body.rs \
                    tests/parts/cliharness/p013/body.rs \
                    > "$TMPDIR/converted.json"
                  touch "$out"
                '';
            # r[verify linux_ebpf_observability.boundary]
            linuxEbpfObservationBoundaryCheck =
              pkgs.runCommand "molten-linux-ebpf-observation-boundary"
                {
                  nativeBuildInputs = [
                    pkgs.ast-grep
                    pkgs.jq
                  ];
                  src = sourceForConfigChecks;
                }
                ''
                  set -euo pipefail
                  bash "$src/tools/ast-grep/runtime-authority/check-linux-ebpf-observation.sh" "$src"
                  touch "$out"
                '';
            # Feature-independent guard: the fabricated Octet gate receipt may only be referenced by
            # its definition and test files. The planted tree proves the guard fires on a non-test caller.
            testFixtureCallersCheck =
              pkgs.runCommand "molten-test-fixture-callers"
                {
                  src = sourceForConfigChecks;
                }
                ''
                  set -euo pipefail
                  guard="$src/scripts/check-test-fixture-callers.sh"
                  bash "$guard" "$src"
                  planted="$TMPDIR/planted"
                  mkdir -p "$planted/src/octet/parts/gate/p002" "$planted/src/rewrites" "$planted/tests"
                  cp "$src/src/octet/parts/gate/p002/body.rs" "$planted/src/octet/parts/gate/p002/body.rs"
                  printf '%s\n' 'fn t() { molten::octet_gate::synthetic_clean_octet_gate_receipt_for_tests(); }' \
                    > "$planted/tests/allowed.rs"
                  bash "$guard" "$planted"
                  printf '%s\n' 'fn planted() { crate::octet_gate::synthetic_clean_octet_gate_receipt_for_tests(); }' \
                    > "$planted/src/rewrites/planted.rs"
                  if bash "$guard" "$planted"; then
                    echo "test-fixture caller guard missed a planted non-test caller" >&2
                    exit 1
                  fi
                  touch "$out"
                '';
            # r[verify molten.consensus.fast_path_acceleration.production_admission]
            # The experimental loopback harness selection (operator decision D1) compiles only under
            # molten-fastpath-core's `test-fixtures`. The molten-fastpath-core that packages.molten links
            # must lack the feature and the selection's variant name and ledger label in its built rlib.
            # The copy linked by the root test binaries is the negative control: it must carry both, and
            # an always-compiled sibling selection must appear in both rlibs, so the probe is not vacuous.
            fastpathLoopbackReleaseGuardCheck =
              let
                fastpathCoreLinkedBy =
                  drv:
                  let
                    linked = builtins.filter (
                      dependency: dependency.crateName == "molten-fastpath-core"
                    ) drv.dependencies;
                  in
                  assert pkgs.lib.assertMsg (
                    builtins.length linked == 1
                  ) "${drv.name} must link exactly one molten-fastpath-core";
                  builtins.head linked;
                releaseCore = fastpathCoreLinkedBy moltenPkg;
                fixturesCore = fastpathCoreLinkedBy moltenTestBinaries;
              in
              pkgs.runCommand "molten-fastpath-loopback-release-guard"
                {
                  releaseFeatures = pkgs.lib.concatStringsSep "," releaseCore.crateFeatures;
                  fixturesFeatures = pkgs.lib.concatStringsSep "," fixturesCore.crateFeatures;
                  releaseLibrary = releaseCore.lib;
                  fixturesLibrary = fixturesCore.lib;
                }
                ''
                  set -euo pipefail
                  case ",$releaseFeatures," in
                    *,test-fixtures,*)
                      echo "packages.molten links molten-fastpath-core with test-fixtures" >&2
                      exit 1
                      ;;
                  esac
                  case ",$fixturesFeatures," in
                    *,test-fixtures,*) ;;
                    *)
                      echo "root tests link molten-fastpath-core without test-fixtures; the negative control is gone" >&2
                      exit 1
                      ;;
                  esac
                  rlib_in() {
                    local rlibs=("$1"/lib/libmolten_fastpath_core-*.rlib)
                    if [ "''${#rlibs[@]}" -ne 1 ] || [ ! -f "''${rlibs[0]}" ]; then
                      echo "expected exactly one molten-fastpath-core rlib in $1" >&2
                      exit 1
                    fi
                    printf '%s\n' "''${rlibs[0]}"
                  }
                  release_rlib=$(rlib_in "$releaseLibrary")
                  fixtures_rlib=$(rlib_in "$fixturesLibrary")
                  # Variant name (crate metadata) and canonical ledger label (code): gated marker, then the
                  # always-compiled sibling selection that proves the same channel is readable.
                  for pair in ExperimentalLoopbackHarness:DeterministicSimulation \
                    experimental-loopback-harness:deterministic-simulation; do
                    gated="''${pair%%:*}"
                    sibling="''${pair#*:}"
                    for rlib in "$release_rlib" "$fixtures_rlib"; do
                      if ! grep -aqF "$sibling" "$rlib"; then
                        echo "probe cannot read $sibling from $rlib; the release check would be vacuous" >&2
                        exit 1
                      fi
                    done
                    if grep -aqF "$gated" "$release_rlib"; then
                      echo "packages.molten's molten-fastpath-core rlib contains $gated" >&2
                      exit 1
                    fi
                    if ! grep -aqF "$gated" "$fixtures_rlib"; then
                      echo "negative control: the root-test molten-fastpath-core rlib lacks $gated" >&2
                      exit 1
                    fi
                  done
                  touch "$out"
                '';
            nodeStateAuthorityCheck =
              pkgs.runCommand "molten-node-state-authority"
                {
                  nativeBuildInputs = [ pkgs.ast-grep ];
                  src = sourceForConfigChecks;
                }
                ''
                  set -euo pipefail
                  cd "$src"
                  ambient_rule=tools/ast-grep/runtime-authority/rules/node-state-ambient-filesystem-call.yml
                  reacquisition_rule=tools/ast-grep/runtime-authority/rules/node-state-root-reacquisition.yml
                  positive=tools/ast-grep/runtime-authority/fixtures/positive/node_state_ambient_authority.rs
                  if ast-grep scan --rule "$ambient_rule" --json=compact "$positive" > "$TMPDIR/ambient-positive.json"; then
                    echo "blocking node-state ambient fixture unexpectedly produced no findings" >&2
                    exit 1
                  fi
                  if ast-grep scan --rule "$reacquisition_rule" --json=compact "$positive" > "$TMPDIR/reacquisition-positive.json"; then
                    echo "blocking node-state reacquisition fixture unexpectedly produced no findings" >&2
                    exit 1
                  fi
                  ast-grep scan --rule "$ambient_rule" --json=compact \
                    tools/ast-grep/runtime-authority/fixtures/negative/node_state_capability_shell.rs \
                    > "$TMPDIR/ambient-negative.json"
                  ast-grep scan --rule "$reacquisition_rule" --json=compact \
                    tools/ast-grep/runtime-authority/fixtures/negative/node_state_carried_authority.rs \
                    > "$TMPDIR/reacquisition-negative.json"
                  ast-grep scan --rule "$ambient_rule" --json=compact \
                    src/node/daemon.rs \
                    src/node/daemon \
                    src/node/ingress \
                    src/node/parts/identity/p001/body.rs \
                    src/node/parts/identity/p004/body.rs \
                    src/job/dag/admission/gatekeeping.rs \
                    src/job/dag/execution/launches.rs \
                    src/job/dag/execution/targeting.rs \
                    src/job/dag/runner/caching.rs \
                    src/job/dag/runner/emit.rs \
                    src/job/dag/runner/ingest.rs \
                    src/job/dag/runner/operators.rs \
                    crates/molten-job-dag-core/src \
                    > "$TMPDIR/ambient-converted.json"
                  ast-grep scan --rule "$reacquisition_rule" --json=compact \
                    src/node/daemon \
                    src/node/ingress \
                    src/node/parts/identity/p001/body.rs \
                    src/node/parts/identity/p004/body.rs \
                    src/job/dag/admission/gatekeeping.rs \
                    src/job/dag/execution/launches.rs \
                    src/job/dag/execution/targeting.rs \
                    src/job/dag/runner/caching.rs \
                    src/job/dag/runner/emit.rs \
                    src/job/dag/runner/ingest.rs \
                    src/job/dag/runner/operators.rs \
                    crates/molten-job-dag-core/src \
                    > "$TMPDIR/reacquisition-converted.json"
                  touch "$out"
                '';
            materializationAuthorityCheck =
              pkgs.runCommand "molten-materialization-authority"
                {
                  nativeBuildInputs = [ pkgs.ast-grep ];
                  src = sourceForConfigChecks;
                }
                ''
                  set -euo pipefail
                  cd "$src"
                  rule=tools/ast-grep/runtime-authority/rules/materialization-ambient-output.yml
                  positive=tools/ast-grep/runtime-authority/fixtures/positive/materialization_ambient_output.rs
                  if ast-grep scan --rule "$rule" --json=compact "$positive" > "$TMPDIR/positive.json"; then
                    echo "blocking materialization fixture unexpectedly produced no findings" >&2
                    exit 1
                  fi
                  ast-grep scan --rule "$rule" --json=compact \
                    tools/ast-grep/runtime-authority/fixtures/negative/materialization_capability_shell.rs \
                    > "$TMPDIR/negative.json"
                  ast-grep scan --rule "$rule" --json=compact \
                    src/cli/runtime/repro/bundle.rs \
                    src/cli/runtime/repro/bundle/unpack.rs \
                    src/retention/parcel \
                    src/retention/rehearsal.rs \
                    src/cli/ops/dogfood/archive.rs \
                    src/cli/ops/dogfood/io.rs \
                    src/operator/parts/dogfood/p008/body.rs \
                    src/operator/parts/dogfood/p021/body.rs \
                    > "$TMPDIR/converted.json"
                  touch "$out"
                '';
            wasmComponentProfileCheck =
              pkgs.runCommand "molten-wasm-component-profile"
                {
                  nativeBuildInputs = [
                    pkgs.nickel
                    pkgs.diffutils
                    pkgs.b3sum
                  ];
                  src = sourceForConfigChecks;
                }
                ''
                  set -euo pipefail
                  cd "$src"
                  profile=docs/wasm-component-runtime/profile.ncl
                  generated=config/wasm-component-runtime/generated/profile.json
                  nickel export "$profile" --format json > "$TMPDIR/profile.json"
                  diff -u "$generated" "$TMPDIR/profile.json"
                  time_sliced_profile=docs/wasm-component-runtime/time-sliced-profile.ncl
                  time_sliced_generated=config/wasm-component-runtime/generated/time-sliced-profile.json
                  nickel export "$time_sliced_profile" --format json > "$TMPDIR/time-sliced-profile.json"
                  diff -u "$time_sliced_generated" "$TMPDIR/time-sliced-profile.json"
                  effect_profile=docs/wasm-component-runtime/effect-profile.ncl
                  effect_profile_generated=config/wasm-component-runtime/generated/effect-profile.json
                  nickel export "$effect_profile" --format json > "$TMPDIR/effect-profile.json"
                  diff -u "$effect_profile_generated" "$TMPDIR/effect-profile.json"
                  nickel export --stdin-format json --format json < "$TMPDIR/effect-profile.json" \
                    > "$TMPDIR/effect-profile-readback.json"
                  diff -u "$effect_profile_generated" "$TMPDIR/effect-profile-readback.json"
                  effect_contract=docs/wasm-component-runtime/effect-contract.ncl
                  effect_generated=config/wasm-component-runtime/generated/effect-contract.json
                  nickel export "$effect_contract" --format json > "$TMPDIR/effect-contract.json"
                  diff -u "$effect_generated" "$TMPDIR/effect-contract.json"
                  nickel export --stdin-format json --format json < "$TMPDIR/effect-contract.json" \
                    > "$TMPDIR/effect-contract-readback.json"
                  diff -u "$effect_generated" "$TMPDIR/effect-contract-readback.json"
                  host_policy=docs/wasm-component-runtime/host-policy.ncl
                  host_policy_generated=config/wasm-component-runtime/generated/host-policy.json
                  nickel export "$host_policy" --format json > "$TMPDIR/host-policy.json"
                  diff -u "$host_policy_generated" "$TMPDIR/host-policy.json"
                  expected_wit_hash=83be349bb27975ada30dbe60817c5404df7862babdf02ae229b399886e76d5e8
                  printf '%s  %s\n' "$expected_wit_hash" wit/molten-component-runtime/runtime.wit \
                    | b3sum --check
                  expected_effect_wit_hash=9478f7ddd9380bcbe898f2101d615674067e0f167ddc6f0fc345553751b5eaa2
                  test "$(nickel export "$effect_contract" --field wit.source_ref --format text)" \
                    = "blake3:$expected_effect_wit_hash"
                  printf '%s  %s\n' "$expected_effect_wit_hash" wit/molten-component-effects/runtime.wit \
                    | b3sum --check
                  for fixture in \
                    docs/wasm-component-runtime/fixtures/negative/stale-cohort.ncl \
                    docs/wasm-component-runtime/fixtures/negative/incomplete-cohort.ncl \
                    docs/wasm-component-runtime/fixtures/negative/ambient-wasi.ncl \
                    docs/wasm-component-runtime/fixtures/negative/nondeterministic-growth.ncl \
                    docs/wasm-component-runtime/fixtures/negative/effect-contract-wasi-import.ncl \
                    docs/wasm-component-runtime/fixtures/negative/effect-contract-extra-operation.ncl \
                    docs/wasm-component-runtime/fixtures/negative/effect-contract-execution-admitted.ncl \
                    docs/wasm-component-runtime/fixtures/negative/effect-contract-max-depth.ncl \
                    docs/wasm-component-runtime/fixtures/negative/effect-profile-wrong-world.ncl \
                    docs/wasm-component-runtime/fixtures/negative/effect-profile-missing-import.ncl \
                    docs/wasm-component-runtime/fixtures/negative/effect-contract-max-nodes.ncl
                  do
                    if nickel export "$fixture" --format json > "$TMPDIR/negative.json" 2> "$TMPDIR/negative.err"; then
                      echo "negative Wasm component profile fixture unexpectedly exported: $fixture" >&2
                      exit 1
                    fi
                  done
                  touch "$out"
                '';
            wasmComponentPerformanceProfileCheck =
              pkgs.runCommand "molten-wasm-component-performance-profile"
                {
                  nativeBuildInputs = [
                    pkgs.nickel
                    pkgs.diffutils
                    pkgs.gnugrep
                  ];
                  src = sourceForConfigChecks;
                }
                ''
                  set -euo pipefail
                  cd "$src"
                  profile=docs/wasm-component-performance/profile.ncl
                  generated=config/wasm-component-performance/generated/profile.json
                  nickel export "$profile" --format json > "$TMPDIR/profile.json"
                  diff -u "$generated" "$TMPDIR/profile.json"
                  grep -q 'c18bbe75803a6a610f7ff3b15549c927c6e02667' "$generated"
                  for fixture in docs/wasm-component-performance/fixtures/negative/*.ncl
                  do
                    if nickel export "$fixture" --format json > "$TMPDIR/negative.json" 2> "$TMPDIR/negative.err"; then
                      echo "negative Wasm performance profile fixture unexpectedly exported: $fixture" >&2
                      exit 1
                    fi
                  done
                  if grep -R -E 'Command::new\([^)]*(wizer|precompile)' src/wasm/performance; then
                    echo "Wasm performance shell must not invoke Wizer or precompile tools" >&2
                    exit 1
                  fi
                  touch "$out"
                '';
            fabricExecutionProfileCheck =
              pkgs.runCommand "molten-fabric-execution-profile"
                {
                  nativeBuildInputs = [
                    pkgs.diffutils
                    pkgs.nickel
                    pkgs.ripgrep
                  ];
                  src = sourceForConfigChecks;
                }
                ''
                  set -euo pipefail
                  cd "$src"
                  profile=docs/fabric-execution/profile.ncl
                  generated=docs/fabric-execution/generated/profile.json
                  nickel format --check \
                    docs/fabric-execution/contracts.ncl \
                    "$profile" \
                    docs/fabric-execution/fixtures/valid.ncl \
                    docs/fabric-execution/fixtures/negative/*.ncl
                  nickel export "$profile" --format json > "$TMPDIR/profile.json"
                  diff -u "$generated" "$TMPDIR/profile.json"
                  nickel export docs/fabric-execution/fixtures/valid.ncl --format json \
                    > "$TMPDIR/valid.json"
                  for fixture in docs/fabric-execution/fixtures/negative/*.ncl
                  do
                    if nickel export "$fixture" --format json > "$TMPDIR/negative.json" 2> "$TMPDIR/negative.err"; then
                      echo "negative execution profile fixture unexpectedly exported: $fixture" >&2
                      exit 1
                    fi
                  done
                  rg -Fq '${boundedExecRepository}' Cargo.toml flake.nix
                  rg -Fq '${boundedExecRevision}' Cargo.toml Cargo.lock flake.nix flake.lock
                  if rg -n 'bounded-exec[[:space:]]*=[[:space:]]*\{[^}]*path[[:space:]]*=' Cargo.toml; then
                    echo 'mutable Bounded Exec path dependency is not admitted' >&2
                    exit 1
                  fi
                  if rg -n 'std::process::Command|Command::new' src/fabric_execution; then
                    echo 'execution adapter bypasses the pinned Bounded Exec mechanism' >&2
                    exit 1
                  fi
                  test "$(rg -l 'pub trait ExecutionFabricPort' src/fabric_execution | wc -l)" -eq 1
                  rg -Fq 'pub trait ExecutionFabricPort' src/fabric_execution/ports.rs
                  touch "$out"
                '';
            nativeSystemExtensionHostProfileCheck =
              pkgs.runCommand "molten-native-system-extension-host-profile"
                {
                  nativeBuildInputs = [
                    pkgs.diffutils
                    pkgs.nickel
                    pkgs.ripgrep
                  ];
                  src = sourceForConfigChecks;
                }
                ''
                  set -euo pipefail
                  cd "$src"
                  profile=docs/native-system-extension-host/profile.ncl
                  generated=docs/native-system-extension-host/generated/profile.json
                  nickel format --check \
                    docs/native-system-extension-host/contracts.ncl \
                    "$profile" \
                    docs/native-system-extension-host/fixtures/valid.ncl \
                    docs/native-system-extension-host/fixtures/negative/*.ncl
                  nickel export "$profile" --format json > "$TMPDIR/profile.json"
                  diff -u "$generated" "$TMPDIR/profile.json"
                  nickel export docs/native-system-extension-host/fixtures/valid.ncl --format json \
                    > "$TMPDIR/valid.json"
                  for fixture in docs/native-system-extension-host/fixtures/negative/*.ncl
                  do
                    if nickel export "$fixture" --format json > "$TMPDIR/negative.json" 2> "$TMPDIR/negative.err"; then
                      echo "negative native-host profile fixture unexpectedly exported: $fixture" >&2
                      exit 1
                    fi
                  done
                  if rg -n 'std::process::Command|Command::new' src/system_extension/native_host; then
                    echo 'native host bypasses the bounded execution fabric port' >&2
                    exit 1
                  fi
                  if rg -n -i 'kiln|mantle|cairn' \
                    --glob '!**/tests.rs' \
                    --glob '!tests/**' \
                    crates/molten-core/src/system_extension/native_host \
                    src/system_extension/native_host \
                    src/node/nativesystemextension.rs; then
                    echo 'native host contains a workload-specific branch' >&2
                    exit 1
                  fi
                  if rg -n 'std::(fs|net|process|env)' \
                    crates/molten-core/src/system_extension/native_host; then
                    echo 'native host functional core contains ambient value I/O' >&2
                    exit 1
                  fi
                  require_literal() {
                    literal="$1"
                    shift
                    if ! rg -Fq -- "$literal" "$@"; then
                      echo "native host profile source requirement missing: '$literal' in $*" >&2
                      exit 1
                    fi
                  }
                  # Type paths may be imported or qualified; import-qualification codemods must not break the scan.
                  type_path='(?:[A-Za-z_][A-Za-z0-9_]*::)*'
                  test "$(rg -l 'pub trait NativeCallbackValuePort' src/system_extension/native_host | wc -l)" -eq 1
                  require_literal 'NativeCallbackValuePort' src/system_extension/native_host/materialization.rs
                  require_literal '.materialize(' src/system_extension/native_host/executor.rs src/system_extension/native_host/parts/executor
                  require_literal '.publish(' src/system_extension/native_host/executor.rs src/system_extension/native_host/parts/executor
                  # r[verify molten.system_extension.native_host.effect_completion_value]
                  if ! rg -Pq "\bmaterialized_output\s*:\s*Option\s*<\s*$type_path""NativeCallbackValue\s*>" \
                    src/system_extension/canonical.rs src/system_extension/parts/canonical; then
                    echo 'canonical effect completion no longer carries an optional materialized NativeCallbackValue' >&2
                    exit 1
                  fi
                  require_literal 'molten.system-extension.effect-completion.v2' crates/molten-core/src/system_extension/mod.rs
                  require_literal 'admit_materialized_effect_output' src/system_extension/native_host/service.rs src/system_extension/native_host/parts/service
                  require_literal 'ExecutionFabricPort' src/system_extension/native_host/executor.rs src/system_extension/native_host/parts/executor
                  require_literal 'NativeHostJournal' src/system_extension/native_host/journal.rs src/system_extension/native_host/parts/journal
                  require_literal 'molten-native-extension-fixture' Cargo.toml
                  touch "$out"
                '';
            fabricMembershipPlacementProfileCheck =
              pkgs.runCommand "molten-fabric-membership-placement-profile"
                {
                  nativeBuildInputs = [
                    pkgs.nickel
                    pkgs.diffutils
                  ];
                  src = sourceForConfigChecks;
                }
                ''
                  set -euo pipefail
                  cd "$src"
                  profile=docs/fabric-membership-placement/profile.ncl
                  generated=docs/fabric-membership-placement/generated/profile.json
                  nickel export "$profile" --format json > "$TMPDIR/profile.json"
                  diff -u "$generated" "$TMPDIR/profile.json"
                  for fixture in docs/fabric-membership-placement/fixtures/negative/*.ncl
                  do
                    if nickel export "$fixture" --format json > "$TMPDIR/negative.json" 2> "$TMPDIR/negative.err"; then
                      echo "negative membership profile fixture unexpectedly exported: $fixture" >&2
                      exit 1
                    fi
                  done
                  touch "$out"
                '';
            fabricCryptographicIdentityProfileCheck =
              pkgs.runCommand "molten-fabric-cryptographic-identity-profile"
                {
                  nativeBuildInputs = [
                    pkgs.nickel
                    pkgs.diffutils
                  ];
                  src = sourceForConfigChecks;
                }
                ''
                  set -euo pipefail
                  cd "$src"
                  profile=docs/fabric-cryptographic-identity/profile.ncl
                  generated=docs/fabric-cryptographic-identity/generated/profile.json
                  nickel export "$profile" --format json > "$TMPDIR/profile.json"
                  diff -u "$generated" "$TMPDIR/profile.json"
                  nickel export docs/fabric-cryptographic-identity/fixtures/positive/tpm2-sealed.ncl \
                    --format json > "$TMPDIR/tpm2-sealed.json"
                  for fixture in docs/fabric-cryptographic-identity/fixtures/negative/*.ncl
                  do
                    if nickel export "$fixture" --format json > "$TMPDIR/negative.json" 2> "$TMPDIR/negative.err"; then
                      echo "negative cryptographic identity profile fixture unexpectedly exported: $fixture" >&2
                      exit 1
                    fi
                  done
                  touch "$out"
                '';
            fabricObservabilityProfileCheck =
              pkgs.runCommand "molten-fabric-observability-profile"
                {
                  nativeBuildInputs = [
                    pkgs.nickel
                    pkgs.diffutils
                  ];
                  src = sourceForConfigChecks;
                }
                ''
                  set -euo pipefail
                  cd "$src"
                  profile=docs/fabric-observability/profile.ncl
                  generated=docs/fabric-observability/generated/profile.json
                  nickel export "$profile" --format json > "$TMPDIR/profile.json"
                  diff -u "$generated" "$TMPDIR/profile.json"
                  for fixture in docs/fabric-observability/fixtures/negative/*.ncl
                  do
                    if nickel export "$fixture" --format json > "$TMPDIR/negative.json" 2> "$TMPDIR/negative.err"; then
                      echo "negative observability profile fixture unexpectedly exported: $fixture" >&2
                      exit 1
                    fi
                  done
                  touch "$out"
                '';
            liveReliabilityProfilesCheck =
              pkgs.runCommand "molten-live-reliability-profiles"
                {
                  nativeBuildInputs = [ nickelPackage ];
                  src = sourceForConfigChecks;
                }
                ''
                  set -euo pipefail
                  fixture="$src/config/live-reliability/fixtures/fault-authoring.ncl"
                  mkdir -p "$out"
                  nickel export "$fixture" --field accepted --color never > "$out/profiles.json"
                  # Real-host campaign selections (molten reliability campaign --config) over guests.
                  nickel export "$src/config/live-reliability/fixtures/cohort-campaign.ncl" --color never \
                    > "$out/cohort-campaigns.json"
                  # Only the snapshot catch-up selection declares the catch-up heal deadline.
                  cohort="$src/config/live-reliability/fixtures/cohort-campaign.ncl"
                  selected() { nickel export "$cohort" --field "$1.scenario.fault.$2" --color never; }
                  test "$(selected snapshot_catch_up heal_deadline_ms)" = 3600000
                  test "$(selected snapshot_catch_up fault.snapshot_catch_up)" = true
                  test "$(selected process_restart heal_deadline_ms)" = 120000
                  # The disk loss keeps the generic heal bound and targets the deployment's named member.
                  test "$(selected disk_loss heal_deadline_ms)" = 120000
                  test "$(selected disk_loss fault.endpoint)" = '"172.16.1.10:7500"'
                  for name in restart_over_heal partition_over_heal restart_outside_cohort \
                    partition_overlap partition_incomplete short_recovery unsupported supplied_effect \
                    majority_stop_all majority_stop_minority majority_stop_outside_cohort \
                    majority_stop_over_heal vm_reboot_over_heal vm_power_loss_over_heal \
                    restart_catch_up_heal restart_catch_up_mark catch_up_over_heal catch_up_unmarked \
                    catch_up_long_recovery catch_up_outside_cohort catch_up_over_down catch_up_long_down \
                    disk_loss_over_heal disk_loss_outside_cohort disk_loss_reboot_heal \
                    disk_loss_several_members disk_loss_catch_up_mark
                  do
                    if nickel export "$fixture" --field "denied.$name" --color never > /dev/null 2> "$TMPDIR/negative.err"; then
                      echo "negative live reliability profile unexpectedly exported: $name" >&2
                      exit 1
                    fi
                    grep -F 'contract broken' "$TMPDIR/negative.err"
                    printf '%s denied\n' "$name" >> "$out/denials.txt"
                  done
                '';
            spacewasmOperatorProfileCheck =
              pkgs.runCommand "molten-spacewasm-operator-profile"
                {
                  nativeBuildInputs = [ nickelPackage ];
                  src = sourceForConfigChecks;
                }
                ''
                  set -euo pipefail
                  fixture="$src/config/spacewasm/fixtures/operator-authoring.ncl"
                  mkdir -p "$out"
                  nickel export "$fixture" --field accepted --color never > "$out/configurations.json"
                  for name in missing_cohort missing_probe malformed_verifier_digest ambient_verifier \
                    wrong_octet_identity traversal unexpected_field wrong_engine promote wrong_host_fixture
                  do
                    if nickel export "$fixture" --field "denied.$name" --color never > /dev/null 2> "$TMPDIR/negative.err"; then
                      echo "negative SpaceWasm operator profile unexpectedly exported: $name" >&2
                      exit 1
                    fi
                    case "$name" in
                      missing_cohort) grep -F 'missing definition for `cohort_identity`' "$TMPDIR/negative.err" ;;
                      missing_probe) grep -F 'missing definition for `probe_blake3`' "$TMPDIR/negative.err" ;;
                      *) grep -F 'contract broken' "$TMPDIR/negative.err" ;;
                    esac
                    printf '%s denied\n' "$name" >> "$out/denials.txt"
                  done
                '';
            worldBenchmarkProfileCheck =
              pkgs.runCommand "molten-world-benchmark-profile"
                {
                  nativeBuildInputs = [
                    pkgs.nickel
                    pkgs.diffutils
                  ];
                  src = sourceForConfigChecks;
                }
                ''
                  set -euo pipefail
                  cd "$src"
                  for profile in config/world-benchmark/profiles/*.ncl
                  do
                    name="$(basename "$profile" .ncl)"
                    nickel export "$profile" --format json > "$TMPDIR/$name.json"
                    diff -u "config/world-benchmark/generated/$name.json" "$TMPDIR/$name.json"
                  done
                  for fixture in config/world-benchmark/fixtures/negative/*.ncl
                  do
                    if nickel export "$fixture" --format json > "$TMPDIR/negative.json" 2> "$TMPDIR/negative.err"; then
                      echo "negative world benchmark fixture unexpectedly exported: $fixture" >&2
                      exit 1
                    fi
                  done
                  test -f ${worldSnapshotSources.chaoscontrol}/crates/chaoscontrol-snapshot-descriptor/src/lib.rs
                  touch "$out"
                '';
            worldFaultsProfileCheck =
              pkgs.runCommand "molten-world-faults-profile"
                {
                  nativeBuildInputs = [
                    pkgs.diffutils
                    pkgs.nickel
                  ];
                  src = sourceForConfigChecks;
                }
                ''
                  set -euo pipefail
                  cd "$src"
                  nickel format --check \
                    config/world-faults/contracts.ncl \
                    config/world-faults/profiles/local-deterministic.ncl \
                    config/world-faults/fixtures/positive/*.ncl \
                    config/world-faults/fixtures/negative/*.ncl
                  nickel export config/world-faults/profiles/local-deterministic.ncl \
                    --format json --output "$TMPDIR/local-deterministic.json"
                  cmp config/world-faults/generated/local-deterministic.json \
                    "$TMPDIR/local-deterministic.json"
                  for fixture in config/world-faults/fixtures/positive/*.ncl
                  do
                    nickel export "$fixture" --format json --output "$TMPDIR/positive.json"
                  done
                  for fixture in config/world-faults/fixtures/negative/*.ncl
                  do
                    if nickel export "$fixture" --format json \
                      > "$TMPDIR/negative.json" 2> "$TMPDIR/negative.err"; then
                      echo "negative world fault fixture unexpectedly exported: $fixture" >&2
                      exit 1
                    fi
                  done
                  touch "$out"
                '';
            worldStateOracleProfileCheck =
              pkgs.runCommand "molten-world-state-oracle-profile"
                {
                  nativeBuildInputs = [
                    pkgs.diffutils
                    pkgs.nickel
                  ];
                  src = sourceForConfigChecks;
                }
                ''
                  set -euo pipefail
                  cd "$src"
                  nickel format --check \
                    config/world-state-oracle/*.ncl \
                    config/world-state-oracle/fixtures/negative/*.ncl
                  nickel export config/world-state-oracle/ledger.ncl \
                    --format json --output "$TMPDIR/ledger.json"
                  cmp config/world-state-oracle/generated/ledger.json \
                    "$TMPDIR/ledger.json"
                  nickel export config/world-state-oracle/source.ncl \
                    --format json --output "$TMPDIR/source.json"
                  cmp config/world-state-oracle/generated/source.json \
                    "$TMPDIR/source.json"
                  for fixture in config/world-state-oracle/fixtures/negative/*.ncl
                  do
                    if nickel export "$fixture" --format json \
                      > "$TMPDIR/negative.json" 2> "$TMPDIR/negative.err"; then
                      echo "negative world state oracle fixture unexpectedly exported: $fixture" >&2
                      exit 1
                    fi
                  done
                  touch "$out"
                '';
            worldStateOracleSourceCheck =
              assert doltliteSourceAdmitted;
              pkgs.runCommand "molten-world-state-oracle-source"
                {
                  nativeBuildInputs = [
                    pkgs.b3sum
                    pkgs.coreutils
                    pkgs.diffutils
                    pkgs.ripgrep
                  ];
                  src = sourceForConfigChecks;
                }
                ''
                  set -euo pipefail
                  source_root=${doltlite-src}
                  package_root=${doltliteOracle}
                  cd "$src"
                  test "$(b3sum "$source_root/APACHE_LICENSE" | cut -d ' ' -f 1)" = \
                    a24e4e2958e399474e4b0913dde32c6be84630b6dcf153af7eae29779399eb2f
                  test "$(b3sum "$source_root/LICENSE.md" | cut -d ' ' -f 1)" = \
                    4f91d1a7d7b99eefb5c81ddb148446616d8260fc0c8113999cf2a48d3589267c
                  test "$(b3sum "$source_root/test/sqlite_compatibility_contract.tsv" | cut -d ' ' -f 1)" = \
                    82d470f924e39e4e6eed5ce48095bcb30e682b15e076476a1caf847dac9ab664
                  test "$(b3sum "$source_root/test/concurrency_contract.tsv" | cut -d ' ' -f 1)" = \
                    9efcaf8c67d3b1d6c1e9eac578810bfd266bb2fb920344230299db143d6afcc8
                  test "$(b3sum "$source_root/test/storage_format_contract.tsv" | cut -d ' ' -f 1)" = \
                    9a24814b1023720459092e2fc0126c09ad6af221b6ec876948d0c67c2bcb5452
                  test "$(b3sum "$package_root/bin/doltlite" | cut -d ' ' -f 1)" = \
                    019983d04bbbd689aec0faac418f99fa49f2f61e888bed8d9e0f34cfc8b3e08b
                  test "$(b3sum src/world_state_oracle/process.rs | cut -d ' ' -f 1)" = \
                    a4b36a1a46cff61a2c4efb5fa4bbd26778467d65b9cc511197470607ac3e393a
                  rg -Fq 'pin_commit_rejected' "$source_root/test/concurrent_commit_test.c"
                  rg -Fq 'mp_conflict_detected' "$source_root/test/multi_process_test.c"
                  rg -Fq 'reader_iter_saw_all_rows' "$source_root/test/multi_process_gc_test.c"
                  rg -Fq 'attached tag readonly' "$source_root/test/detached_head_test.c"
                  rg -Fq 'tampered_wal_offset_detected' "$source_root/test/corruption_test.c"
                  rg -Fq 'bad_version_detected' "$source_root/test/corruption_test.c"
                  rg -Fq 'trunc_before_email_len' "$source_root/test/commit_deserialize_test.c"
                  rg -Fq 'fresh-db image deserializes' "$source_root/test/serialize_pending_test.c"
                  rg -Fq 'reopen_bytes_match' "$source_root/test/catalog_serialize_determinism_test.c"
                  rg -Fq 'skew_version_13_notadb' "$source_root/test/storage_format_contract_test.sh"
                  cmp "$source_root/APACHE_LICENSE" \
                    "$package_root/share/molten-doltlite-oracle/APACHE_LICENSE"
                  cmp "$source_root/LICENSE.md" \
                    "$package_root/share/molten-doltlite-oracle/LICENSE.md"
                  for contract in \
                    sqlite_compatibility_contract.tsv \
                    concurrency_contract.tsv \
                    storage_format_contract.tsv
                  do
                    cmp "$source_root/test/$contract" \
                      "$package_root/share/molten-doltlite-oracle/contracts/$contract"
                  done
                  for harness in \
                    detached_head_test \
                    concurrent_commit_test \
                    vc_concurrency_test \
                    multi_process_test \
                    multi_process_gc_test \
                    gc_tip_survival_test \
                    corruption_test \
                    commit_deserialize_test \
                    catalog_serialize_determinism_test \
                    serialize_pending_test
                  do
                    test -x "$package_root/libexec/molten-doltlite-oracle/$harness"
                  done
                  rg -Fq 'DOLTLITE_ENABLE_REMOTES=0' flake.nix
                  rg -Fq 'DOLTLITE_VEC1=0' flake.nix
                  rg -Fq '#[cfg(feature = "doltlite-oracle")]' src/lib.rs
                  rg -Fq 'pub trait SemanticStateOracle' src/world_state_oracle/ports.rs
                  if rg -n 'std::fs|std::path|PathBuf|sqlite3|bounded_exec|CommandSpec' \
                    crates/molten-core/src/world_state_oracle; then
                    echo "effect or vendor type leaked into the oracle core" >&2
                    exit 1
                  fi
                  touch "$out"
                '';
            # r[verify aspen.marble_store.boundary]
            marbleStoreConfigCheck =
              pkgs.runCommand "molten-marble-store-config"
                {
                  nativeBuildInputs = [
                    pkgs.diffutils
                    pkgs.nickel
                    pkgs.ripgrep
                  ];
                  src = sourceForConfigChecks;
                }
                ''
                  set -euo pipefail
                  cd "$src"
                  nickel format --check \
                    config/marble-store/*.ncl \
                    config/marble-store/fixtures/negative/*.ncl
                  nickel export config/marble-store/selection.ncl \
                    --format json --output "$TMPDIR/selection.json"
                  cmp config/marble-store/generated/selection.json "$TMPDIR/selection.json"
                  nickel export config/marble-store/decision.ncl \
                    --format json --output "$TMPDIR/decision.json"
                  cmp config/marble-store/generated/decision.json "$TMPDIR/decision.json"
                  for fixture in config/marble-store/fixtures/negative/*.ncl
                  do
                    if nickel export "$fixture" --format json \
                      > "$TMPDIR/negative.json" 2> "$TMPDIR/negative.err"; then
                      echo "negative marble store fixture unexpectedly exported: $fixture" >&2
                      exit 1
                    fi
                  done
                  if rg -n 'std::fs|std::path|std::env|std::time|std::thread|\b(marble|art)::|std::process|println!|eprintln!' \
                    crates/molten-core/src/marble_store; then
                    echo "effect or storage-crate type leaked into the marble store core" >&2
                    exit 1
                  fi
                  touch "$out"
                '';
            # r[verify molten.fabric_simulation.protocol_oracle_validation]
            protocolOracleProfileCheck =
              pkgs.runCommand "molten-protocol-oracle-profile"
                {
                  nativeBuildInputs = [
                    pkgs.diffutils
                    pkgs.nickel
                  ];
                  src = sourceForConfigChecks;
                }
                ''
                  set -euo pipefail
                  cd "$src"
                  nickel format --check \
                    config/protocol-oracle/*.ncl \
                    config/protocol-oracle/fixtures/positive/*.ncl \
                    config/protocol-oracle/fixtures/negative/*.ncl
                  nickel export config/protocol-oracle/profile.ncl \
                    --format json --output "$TMPDIR/profile.json"
                  cmp config/protocol-oracle/generated/profile.json "$TMPDIR/profile.json"
                  nickel export config/protocol-oracle/consumer-contract.ncl \
                    --format json --output "$TMPDIR/consumer-contract.json"
                  cmp config/protocol-oracle/generated/consumer-contract.json "$TMPDIR/consumer-contract.json"
                  for fixture in config/protocol-oracle/fixtures/positive/*.ncl
                  do
                    nickel export "$fixture" --format json > "$TMPDIR/positive.json"
                  done
                  for fixture in config/protocol-oracle/fixtures/negative/*.ncl
                  do
                    if nickel export "$fixture" --format json \
                      > "$TMPDIR/negative.json" 2> "$TMPDIR/negative.err"; then
                      echo "negative protocol oracle fixture unexpectedly exported: $fixture" >&2
                      exit 1
                    fi
                  done
                  touch "$out"
                '';
            prollyMapProfileCheck =
              pkgs.runCommand "molten-prolly-map-profile"
                {
                  nativeBuildInputs = [
                    pkgs.diffutils
                    pkgs.nickel
                    pkgs.ripgrep
                  ];
                  src = sourceForConfigChecks;
                }
                ''
                  set -euo pipefail
                  cd "$src"
                  nickel format --check \
                    config/prolly-map/*.ncl \
                    config/prolly-map/fixtures/negative/*.ncl
                  nickel export config/prolly-map/profile.ncl \
                    --format json --output "$TMPDIR/profile.json"
                  cmp config/prolly-map/generated/profile.json "$TMPDIR/profile.json"
                  nickel export config/prolly-map/benchmark.ncl \
                    --format json --output "$TMPDIR/benchmark.json"
                  cmp config/prolly-map/generated/benchmark.json "$TMPDIR/benchmark.json"
                  nickel export config/prolly-map/proof-obligations.ncl \
                    --format json --output "$TMPDIR/proof-obligations.json"
                  cmp config/prolly-map/generated/proof-obligations.json \
                    "$TMPDIR/proof-obligations.json"
                  for fixture in config/prolly-map/fixtures/negative/*.ncl
                  do
                    if nickel export "$fixture" --format json \
                      > "$TMPDIR/negative.json" 2> "$TMPDIR/negative.err"; then
                      echo "negative Prolly map fixture unexpectedly exported: $fixture" >&2
                      exit 1
                    fi
                  done
                  if rg -n 'std::fs|std::path|std::env|std::time|redb::|cap_std::|std::process|println!|eprintln!' \
                    crates/molten-core/src/prolly_map; then
                    echo "effect or infrastructure type leaked into the Prolly map core" >&2
                    exit 1
                  fi
                  touch "$out"
                '';
            coordinationDeliveryProfileCheck =
              pkgs.runCommand "molten-coordination-delivery-profile"
                {
                  nativeBuildInputs = [
                    pkgs.diffutils
                    pkgs.nickel
                    pkgs.ripgrep
                  ];
                  src = sourceForConfigChecks;
                }
                ''
                  set -euo pipefail
                  cd "$src"
                  nickel format --check \
                    config/coordination-delivery/*.ncl \
                    config/coordination-delivery/fixtures/negative/*.ncl
                  nickel export config/coordination-delivery/profile.ncl \
                    --format json --output "$TMPDIR/profile.json"
                  cmp config/coordination-delivery/generated/profile.json \
                    "$TMPDIR/profile.json"
                  for fixture in config/coordination-delivery/fixtures/negative/*.ncl
                  do
                    if nickel export "$fixture" --format json \
                      > "$TMPDIR/negative.json" 2> "$TMPDIR/negative.err"; then
                      echo "negative coordination delivery fixture unexpectedly exported: $fixture" >&2
                      exit 1
                    fi
                  done
                  if rg -n 'std::fs|std::path|std::env|std::time|redb::|cap_std::|std::process|println!|eprintln!' \
                    crates/molten-core/src/coordination_delivery; then
                    echo "effect or infrastructure type leaked into the coordination delivery core" >&2
                    exit 1
                  fi
                  rg -Fq 'pub trait DeliveryCommitPort' \
                    src/coordination_delivery/ports.rs
                  rg -Fq 'pub trait DeliveryTimerPort' \
                    src/coordination_delivery/ports.rs
                  rg -Fq 'pub trait DeliveryStatusPort' \
                    src/coordination_delivery/ports.rs
                  touch "$out"
                '';
            addressableActorProfileCheck =
              pkgs.runCommand "molten-addressable-actor-profile"
                {
                  nativeBuildInputs = [
                    pkgs.diffutils
                    pkgs.nickel
                    pkgs.ripgrep
                  ];
                  src = sourceForConfigChecks;
                }
                ''
                  set -euo pipefail
                  cd "$src"
                  nickel format --check \
                    config/addressable-actor/*.ncl \
                    config/addressable-actor/fixtures/negative/*.ncl
                  nickel export config/addressable-actor/profile.ncl \
                    --format json --output "$TMPDIR/profile.json"
                  cmp config/addressable-actor/generated/profile.json \
                    "$TMPDIR/profile.json"
                  for fixture in config/addressable-actor/fixtures/negative/*.ncl
                  do
                    if nickel export "$fixture" --format json \
                      > "$TMPDIR/negative.json" 2> "$TMPDIR/negative.err"; then
                      echo "negative addressable actor fixture unexpectedly exported: $fixture" >&2
                      exit 1
                    fi
                  done
                  if rg -n 'std::fs|std::path|std::env|std::time|redb::|cap_std::|std::process|println!|eprintln!' \
                    crates/molten-core/src/addressable_actor; then
                    echo "effect or infrastructure type leaked into the addressable actor core" >&2
                    exit 1
                  fi
                  rg -Fq 'pub trait ActorCommitPort' src/addressable_actor/ports.rs
                  rg -Fq 'pub trait ActorEffectPort' src/addressable_actor/ports.rs
                  rg -Fq 'pub trait ActorStatusPort' src/addressable_actor/ports.rs
                  touch "$out"
                '';
            worldOperatorProfileCheck =
              pkgs.runCommand "molten-world-operator-profile"
                {
                  nativeBuildInputs = [
                    moltenPkg
                    pkgs.diffutils
                    pkgs.nickel
                  ];
                  src = sourceForConfigChecks;
                }
                ''
                  set -euo pipefail
                  cd "$src"
                  mkdir -p "$TMPDIR/logical" "$TMPDIR/opaque"
                  nickel export config/world-operator/profiles/logical-dogfood.ncl \
                    --format json --output "$TMPDIR/logical/request.json"
                  diff -u tests/fixtures/world-operator/logical/request.json \
                    "$TMPDIR/logical/request.json"
                  molten world plan \
                    --request "$TMPDIR/logical/request.json" \
                    --out "$TMPDIR/logical/plan.preserves" \
                    --receipt-out "$TMPDIR/logical/receipt.preserves" \
                    --summary-out "$TMPDIR/logical/summary.preserves" \
                    > "$TMPDIR/logical/terminal.txt"
                  cmp tests/fixtures/world-operator/logical/plan.preserves \
                    "$TMPDIR/logical/plan.preserves"
                  cmp tests/fixtures/world-operator/logical/receipt.preserves \
                    "$TMPDIR/logical/receipt.preserves"
                  cmp tests/fixtures/world-operator/logical/summary.preserves \
                    "$TMPDIR/logical/summary.preserves"
                  nickel export config/world-operator/profiles/opaque-replay.ncl \
                    --format json --output "$TMPDIR/opaque/request.json"
                  diff -u tests/fixtures/world-operator/opaque/request.json \
                    "$TMPDIR/opaque/request.json"
                  molten world replay \
                    --request "$TMPDIR/opaque/request.json" \
                    --plan-out "$TMPDIR/opaque/plan.preserves" \
                    --receipt-out "$TMPDIR/opaque/receipt.preserves" \
                    --summary-out "$TMPDIR/opaque/summary.preserves" \
                    > "$TMPDIR/opaque/terminal.txt"
                  cmp tests/fixtures/world-operator/opaque/plan.preserves \
                    "$TMPDIR/opaque/plan.preserves"
                  cmp tests/fixtures/world-operator/opaque/receipt.preserves \
                    "$TMPDIR/opaque/receipt.preserves"
                  cmp tests/fixtures/world-operator/opaque/summary.preserves \
                    "$TMPDIR/opaque/summary.preserves"
                  for fixture in config/world-operator/fixtures/negative/*.ncl
                  do
                    if nickel export "$fixture" --format json \
                      > "$TMPDIR/negative.json" 2> "$TMPDIR/negative.err"; then
                      echo "negative world operator fixture unexpectedly exported: $fixture" >&2
                      exit 1
                    fi
                  done
                  touch "$out"
                '';
            releaseDependencyProfileCheck =
              pkgs.runCommand "molten-release-dependency-profile"
                {
                  nativeBuildInputs = [
                    releasePolicyPkg
                    pkgs.nickel
                  ];
                  src = sourceForConfigChecks;
                }
                ''
                  set -euo pipefail
                  cp -R $src source
                  chmod -R u+w source
                  cd source
                  molten-release-policy \
                    --root . \
                    --evidence-source valence-integrity=${valence-src} \
                    --evidence-source octet-cutover=${octet-toolchain} \
                    --evidence-source hardened-wasmtime-resumable=${hardenedWasmtimeSource} \
                    --evidence-source mantle-wasm-consumer-verifier=${mantleWasmVerifierSource} \
                    > "$out"
                  nickel export config/release-dependencies/fixtures/positive/exact-pins.ncl \
                    > "$TMPDIR/release-profile-positive.json"
                  for fixture in config/release-dependencies/fixtures/negative/*.ncl
                  do
                    if nickel export "$fixture" > "$TMPDIR/release-profile-negative.json" 2> "$TMPDIR/release-profile-negative.err"; then
                      echo "negative release dependency fixture unexpectedly exported: $fixture" >&2
                      exit 1
                    fi
                  done
                '';
            # r[impl molten.prod_release_profile.executable_gate]
            # r[verify molten.prod_release_profile.executable_gate]
            # r[impl molten.prod_release_profile.fixture_non_claim]
            # r[verify molten.prod_release_profile.fixture_non_claim]
            releaseProfileValidationCheck =
              pkgs.runCommand "molten-release-profile-validation"
                {
                  nativeBuildInputs = [ moltenPkg ];
                }
                ''
                  set -euo pipefail
                  fixture_ref=blake3:a043cb9fc4524bda0424a13e2ff02772cce5b0dd9692db4f8dc62b2b0d2e4274
                  placeholder_ref=blake3:0000000000000000000000000000000000000000000000000000000000000000
                  valence_policy_hash=8f5174292fe31f8fc364dc8f49560b21581f2cf01e54ae3fe8820c6d90d62f65
                  run_profile() {
                    local source_gate_ref="$1"
                    shift
                    molten test gate release-profile \
                      --profile-id release-profile-conformance-fixture \
                      --tier release \
                      --source-gate-ref "$source_gate_ref" \
                      --policy-ref "$fixture_ref" \
                      --octet-ref "$fixture_ref" \
                      --cairn-ref "$fixture_ref" \
                      --stack-provenance-ref "$fixture_ref" \
                      --production-profile-ref "$fixture_ref" \
                      --expected-generated-export-ref "$fixture_ref" \
                      --actual-generated-export-ref "$fixture_ref" \
                      --stack-provenance-required \
                      --accepted-valence-policy-hash "$valence_policy_hash" \
                      --caveat validator-wiring-fixture-only \
                      "$@"
                  }

                  run_profile "$fixture_ref" \
                    --candidate-ref "$fixture_ref" \
                    --out "$out"
                  grep -q release-profile-validation-v1 "$out"
                  grep -q 'candidate-ref' "$out"
                  grep -q pass "$out"

                  if run_profile "$fixture_ref" \
                    --out "$TMPDIR/missing-candidate.preserves"; then
                    echo "missing candidate release profile unexpectedly passed" >&2
                    exit 1
                  fi
                  grep -q missing-release-candidate-ref "$TMPDIR/missing-candidate.preserves"

                  if run_profile "$placeholder_ref" \
                    --candidate-ref "$fixture_ref" \
                    --out "$TMPDIR/placeholder-source.preserves"; then
                    echo "placeholder source release profile unexpectedly passed" >&2
                    exit 1
                  fi
                  grep -q placeholder-release-ref "$TMPDIR/placeholder-source.preserves"
                '';
            # r[impl molten.prod_release_candidate.evidence_source_binding]
            # r[verify molten.prod_release_candidate.evidence_source_binding]
            # r[impl molten.prod_release_candidate.evidence_binding_non_claim]
            releaseCandidateBindingCheck =
              pkgs.runCommand "molten-release-candidate-binding"
                {
                  nativeBuildInputs = [ moltenPkg ];
                }
                ''
                  set -euo pipefail
                  candidate_ref=blake3:d54663d8d304af6d5f486ead64a51c06d74e1ab6320f62b2c6e9864dfe5f33c6
                  artifact_ref=blake3:a043cb9fc4524bda0424a13e2ff02772cce5b0dd9692db4f8dc62b2b0d2e4274
                  other_candidate_ref=blake3:6c0498ca351e3817c49603bc14dede0ecc22c5df9718c8f0ffa71f31aba38203
                  binding="$artifact_ref@$candidate_ref"
                  run_candidate() {
                    local rust_binding="$1"
                    shift
                    molten test prod-soak release-candidate-gate \
                      --candidate release-candidate-binding-conformance-fixture \
                      --source-ref "$candidate_ref" \
                      --rust-validation-binding "$rust_binding" \
                      --nextest-binding "$binding" \
                      --nix-check-binding "$binding" \
                      --cairn-validation-binding "$binding" \
                      --octet-binding "$binding" \
                      --dogfood-binding "$binding" \
                      --bundle-verify-binding "$binding" \
                      --promotion-binding "$binding" \
                      --export-verify-binding "$binding" \
                      --pilot-decision-binding "$binding" \
                      "$@"
                  }

                  run_candidate "$binding" --out "$out"
                  grep -q prod-release-candidate-gate-v2 "$out"
                  grep -q candidate-evidence "$out"
                  grep -q "$candidate_ref" "$out"
                  grep -q all-evidence-candidate-bound "$out"

                  mismatch_binding="$artifact_ref@$other_candidate_ref"
                  if run_candidate "$mismatch_binding" \
                    --out "$TMPDIR/mismatch.preserves" \
                    > "$TMPDIR/mismatch.stdout" \
                    2> "$TMPDIR/mismatch.stderr"; then
                    echo "mixed-candidate release evidence unexpectedly passed" >&2
                    exit 1
                  fi
                  grep -q 'Rust validation candidate source mismatch' "$TMPDIR/mismatch.stderr"
                '';
            # r[verify molten.prod_release.pilot_candidate_freeze]
            # r[verify molten.prod_release.pilot_evidence_publication]
            releasePilotManifestCheck =
              pkgs.runCommand "molten-release-pilot-manifest"
                {
                  nativeBuildInputs = [ pkgs.nickel ];
                  src = sourceForConfigChecks;
                }
                ''
                  set -euo pipefail
                  cd "$src"
                  nickel typecheck release/molten-0.1.0-pilot-contracts.ncl
                  nickel export release/molten-0.1.0-pilot.ncl > "$TMPDIR/manifest.json"
                  if nickel export release/fixtures/negative/mixed-source.ncl \
                    > "$TMPDIR/mixed-source.json" \
                    2> "$TMPDIR/mixed-source.stderr"; then
                    echo "mixed-source pilot manifest unexpectedly passed" >&2
                    exit 1
                  fi
                  grep -q 'contract broken by a value' "$TMPDIR/mixed-source.stderr"
                  mkdir -p "$out"
                  cp "$TMPDIR/manifest.json" "$out/manifest.json"
                '';
            contentStoreAdapterProfileCheck =
              pkgs.runCommand "molten-content-store-adapter-profile"
                {
                  nativeBuildInputs = [
                    pkgs.nickel
                    pkgs.diffutils
                  ];
                  src = sourceForConfigChecks;
                }
                ''
                  set -euo pipefail
                  cd "$src"
                  profile=docs/content-store-adapter/profile.ncl
                  generated=docs/content-store-adapter/generated/profile.json
                  nickel export "$profile" --format json > "$TMPDIR/profile.json"
                  diff -u "$generated" "$TMPDIR/profile.json"
                  for fixture in docs/content-store-adapter/fixtures/negative/*.ncl
                  do
                    if nickel export "$fixture" --format json > "$TMPDIR/negative.json" 2> "$TMPDIR/negative.err"; then
                      echo "negative content-store adapter fixture unexpectedly exported: $fixture" >&2
                      exit 1
                    fi
                  done
                  touch "$out"
                '';
            # r[verify molten.project.inherited_tracey_classification.verified_repair]
            # r[verify molten.project.runtime_spine_tracey.direct_repairs]
            # r[verify molten.project.runtime_spine_tracey.exact_manifest]
            # r[impl molten.project.runtime_spine_tracey.growth_denial]
            # r[verify molten.project.runtime_spine_tracey.non_claims]
            inheritedTraceyDebtCheck =
              pkgs.runCommand "molten-inherited-tracey-debt"
                {
                  nativeBuildInputs = [
                    rustToolchain
                    pkgs.nickel
                    pkgs.diffutils
                    pkgs.b3sum
                    pkgs.gnugrep
                    pkgs.jq
                  ];
                  src = sourceForConfigChecks;
                }
                ''
                  set -euo pipefail
                  cd "$src"
                  guard_source=tools/tracey/inherited_debt_guard.rs
                  classifier_source=tools/tracey/inherited_debt_classifier.rs
                  baseline=evidence/tracey/inherited-debt-baseline.txt
                  metadata=evidence/tracey/inherited-debt-baseline.ncl
                  generated=evidence/tracey/inherited-debt-baseline.json
                  classification=evidence/tracey/inherited-debt-classification.tsv
                  classification_summary=evidence/tracey/inherited-debt-classification.md
                  classification_metadata=evidence/tracey/inherited-debt-classification.ncl
                  classification_generated=evidence/tracey/inherited-debt-classification.json
                  runtime_spine_repairs=evidence/tracey/runtime-spine-direct-repairs.ncl
                  runtime_spine_repairs_generated=evidence/tracey/runtime-spine-direct-repairs.json
                  expected_runtime_spine_repair_count=14
                  # r[impl molten.project.runtime_spine_job_dag_tracey.direct_repairs]
                  # r[verify molten.project.runtime_spine_job_dag_tracey.direct_repairs]
                  # r[impl molten.project.runtime_spine_job_dag_tracey.exact_manifest]
                  # r[verify molten.project.runtime_spine_job_dag_tracey.exact_manifest]
                  # r[impl molten.project.runtime_spine_job_dag_tracey.growth_denial]
                  # r[verify molten.project.runtime_spine_job_dag_tracey.growth_denial]
                  # r[impl molten.project.runtime_spine_job_dag_tracey.non_claims]
                  # r[verify molten.project.runtime_spine_job_dag_tracey.non_claims]
                  runtime_spine_job_dag_repairs=evidence/tracey/runtime-spine-job-dag-direct-repairs.ncl
                  runtime_spine_job_dag_repairs_generated=evidence/tracey/runtime-spine-job-dag-direct-repairs.json
                  expected_runtime_spine_job_dag_repair_count=9
                  expected_runtime_spine_job_dag_rejected_count=3
                  # r[impl molten.project.runtime_spine_sam_tracey.direct_repairs]
                  # r[verify molten.project.runtime_spine_sam_tracey.direct_repairs]
                  # r[impl molten.project.runtime_spine_sam_tracey.exact_manifest]
                  # r[verify molten.project.runtime_spine_sam_tracey.exact_manifest]
                  # r[impl molten.project.runtime_spine_sam_tracey.growth_denial]
                  # r[verify molten.project.runtime_spine_sam_tracey.growth_denial]
                  # r[impl molten.project.runtime_spine_sam_tracey.non_claims]
                  # r[verify molten.project.runtime_spine_sam_tracey.non_claims]
                  runtime_spine_sam_repairs=evidence/tracey/runtime-spine-sam-direct-repairs.ncl
                  runtime_spine_sam_repairs_generated=evidence/tracey/runtime-spine-sam-direct-repairs.json
                  expected_runtime_spine_sam_repair_count=13
                  # r[impl molten.project.runtime_spine_content_refs_tracey.direct_repairs]
                  # r[verify molten.project.runtime_spine_content_refs_tracey.direct_repairs]
                  # r[impl molten.project.runtime_spine_content_refs_tracey.exact_manifest]
                  # r[verify molten.project.runtime_spine_content_refs_tracey.exact_manifest]
                  # r[impl molten.project.runtime_spine_content_refs_tracey.growth_denial]
                  # r[verify molten.project.runtime_spine_content_refs_tracey.growth_denial]
                  # r[impl molten.project.runtime_spine_content_refs_tracey.non_claims]
                  # r[verify molten.project.runtime_spine_content_refs_tracey.non_claims]
                  # r[impl molten.runtime_spine.canonical_content_refs.cleanup_tests]
                  # r[verify molten.runtime_spine.canonical_content_refs.cleanup_tests]
                  # r[verify molten.runtime_spine.canonical_content_refs.migration]
                  runtime_spine_content_refs_repairs=evidence/tracey/runtime-spine-content-refs-direct-repairs.ncl
                  runtime_spine_content_refs_repairs_generated=evidence/tracey/runtime-spine-content-refs-direct-repairs.json
                  expected_runtime_spine_content_refs_candidate_count=12
                  expected_runtime_spine_content_refs_repair_count=10
                  expected_runtime_spine_content_refs_rejected_count=2
                  # r[impl molten.project.runtime_spine_preserves_boundary_tracey.direct_repairs]
                  # r[verify molten.project.runtime_spine_preserves_boundary_tracey.direct_repairs]
                  # r[impl molten.project.runtime_spine_preserves_boundary_tracey.exact_manifest]
                  # r[verify molten.project.runtime_spine_preserves_boundary_tracey.exact_manifest]
                  # r[impl molten.project.runtime_spine_preserves_boundary_tracey.growth_denial]
                  # r[verify molten.project.runtime_spine_preserves_boundary_tracey.growth_denial]
                  # r[impl molten.project.runtime_spine_preserves_boundary_tracey.non_claims]
                  # r[verify molten.project.runtime_spine_preserves_boundary_tracey.non_claims]
                  runtime_spine_preserves_boundary_repairs=evidence/tracey/runtime-spine-preserves-boundary-direct-repairs.ncl
                  runtime_spine_preserves_boundary_repairs_generated=evidence/tracey/runtime-spine-preserves-boundary-direct-repairs.json
                  expected_runtime_spine_preserves_boundary_candidate_count=9
                  # r[verify molten.testing.traceability_code_backed_coverage]
                  coverage_corrections=evidence/tracey/2026-11-26-code-backed-coverage-corrections.ncl
                  coverage_corrections_generated=evidence/tracey/2026-11-26-code-backed-coverage-corrections.json
                  expected_withdrawn_repair_count=10

                  # r[verify molten.project.inherited_tracey_debt.active_delta_validation]
                  rustc --edition=2024 --test "$guard_source" -o "$TMPDIR/guard-tests"
                  "$TMPDIR/guard-tests"
                  rustc --edition=2024 "$guard_source" -o "$TMPDIR/guard"
                  "$TMPDIR/guard" --root . --baseline "$baseline" | tee "$TMPDIR/guard.out"
                  for field in requirements referenced covered uncovered dangling uncompiled_marker_files; do
                    expected="$(jq -r ".$field" "$generated")"
                    if ! grep -Fxq "$field=$expected" "$TMPDIR/guard.out"; then
                      echo "guard $field output differs from $generated ($expected)" >&2
                      exit 1
                    fi
                  done

                  nickel typecheck "$coverage_corrections"
                  nickel export "$coverage_corrections" --format json > "$TMPDIR/coverage-corrections.json"
                  diff -u "$coverage_corrections_generated" "$TMPDIR/coverage-corrections.json"
                  withdrawn_count="$(jq '.withdrawn_repairs | length' "$coverage_corrections_generated")"
                  test "$withdrawn_count" -eq "$expected_withdrawn_repair_count"
                  jq -r '.withdrawn_repairs[] | [.manifest, .requirement_id] | @tsv' "$coverage_corrections_generated" \
                    | while IFS="$(printf '\t')" read -r manifest requirement_id
                  do
                    jq -e --arg id "$requirement_id" '.repairs | any(.requirement_id == $id)' "$manifest" > /dev/null
                    if ! grep -Fxq "$requirement_id" "$baseline"; then
                      echo "withdrawn repair left inherited debt: $requirement_id" >&2
                      exit 1
                    fi
                  done
                  jq -r '.superseded_verifications[] | [.requirement_id, .verification_path] | @tsv' \
                    "$coverage_corrections_generated" \
                    | while IFS="$(printf '\t')" read -r requirement_id verification_path
                  do
                    grep -Fq "r[verify $requirement_id]" "$verification_path"
                  done
                  jq -r '.returned_to_debt[].requirement_id' "$coverage_corrections_generated" \
                    | while IFS= read -r requirement_id
                  do
                    if ! grep -Fxq "$requirement_id" "$baseline"; then
                      echo "requirement returned to debt is missing from the baseline: $requirement_id" >&2
                      exit 1
                    fi
                  done

                  rustc --edition=2024 --test "$classifier_source" -o "$TMPDIR/classifier-tests"
                  "$TMPDIR/classifier-tests"
                  rustc --edition=2024 "$classifier_source" -o "$TMPDIR/classifier"
                  "$TMPDIR/classifier" \
                    --root . \
                    --baseline "$baseline" \
                    --output "$TMPDIR/classification.tsv" \
                    --summary-output "$TMPDIR/classification.md"
                  diff -u "$classification" "$TMPDIR/classification.tsv"
                  diff -u "$classification_summary" "$TMPDIR/classification.md"

                  nickel typecheck "$metadata"
                  nickel export "$metadata" --format json > "$TMPDIR/baseline.json"
                  diff -u "$generated" "$TMPDIR/baseline.json"
                  baseline_blake3="$(b3sum "$baseline" | cut -d ' ' -f 1)"
                  grep -Fq "\"uncovered_list_blake3\": \"$baseline_blake3\"" "$generated"

                  nickel typecheck "$classification_metadata"
                  nickel export "$classification_metadata" --format json > "$TMPDIR/classification.json"
                  diff -u "$classification_generated" "$TMPDIR/classification.json"
                  classification_blake3="$(b3sum "$classification" | cut -d ' ' -f 1)"
                  grep -Fq "\"blake3\": \"$classification_blake3\"" "$classification_generated"
                  classification_summary_blake3="$(b3sum "$classification_summary" | cut -d ' ' -f 1)"
                  grep -Fq "\"summary_blake3\": \"$classification_summary_blake3\"" "$classification_generated"

                  nickel typecheck "$runtime_spine_repairs"
                  nickel export "$runtime_spine_repairs" --format json > "$TMPDIR/runtime-spine-repairs.json"
                  diff -u "$runtime_spine_repairs_generated" "$TMPDIR/runtime-spine-repairs.json"
                  repair_count="$(jq '.repairs | length' "$runtime_spine_repairs_generated")"
                  test "$repair_count" -eq "$expected_runtime_spine_repair_count"
                  unique_repair_count="$(jq -r '.repairs[].requirement_id' "$runtime_spine_repairs_generated" | sort -u | wc -l)"
                  test "$unique_repair_count" -eq "$expected_runtime_spine_repair_count"
                  jq -r '.repairs[] | [.requirement_id, .implementation_path, .verification_path] | @tsv' \
                    "$runtime_spine_repairs_generated" \
                    | while IFS="$(printf '\t')" read -r requirement_id implementation_path verification_path
                  do
                    if grep -Fxq "$requirement_id" "$baseline"; then
                      echo "runtime-spine repair remains in inherited debt baseline: $requirement_id" >&2
                      exit 1
                    fi
                    grep -Fq "r[impl $requirement_id]" "$implementation_path"
                    grep -Fq "r[verify $requirement_id]" "$verification_path"
                  done

                  nickel typecheck "$runtime_spine_job_dag_repairs"
                  nickel export "$runtime_spine_job_dag_repairs" --format json > "$TMPDIR/runtime-spine-job-dag-repairs.json"
                  diff -u "$runtime_spine_job_dag_repairs_generated" "$TMPDIR/runtime-spine-job-dag-repairs.json"
                  job_dag_repair_count="$(jq '.repairs | length' "$runtime_spine_job_dag_repairs_generated")"
                  test "$job_dag_repair_count" -eq "$expected_runtime_spine_job_dag_repair_count"
                  unique_job_dag_repair_count="$(jq -r '.repairs[].requirement_id' "$runtime_spine_job_dag_repairs_generated" | sort -u | wc -l)"
                  test "$unique_job_dag_repair_count" -eq "$expected_runtime_spine_job_dag_repair_count"
                  rejected_job_dag_count="$(jq '.rejected_candidates | length' "$runtime_spine_job_dag_repairs_generated")"
                  test "$rejected_job_dag_count" -eq "$expected_runtime_spine_job_dag_rejected_count"
                  unique_rejected_job_dag_count="$(jq -r '.rejected_candidates[]' "$runtime_spine_job_dag_repairs_generated" | sort -u | wc -l)"
                  test "$unique_rejected_job_dag_count" -eq "$expected_runtime_spine_job_dag_rejected_count"
                  jq -r '.repairs[] | [.requirement_id, .implementation_path, .verification_path] | @tsv' \
                    "$runtime_spine_job_dag_repairs_generated" \
                    | while IFS="$(printf '\t')" read -r requirement_id implementation_path verification_path
                  do
                    if grep -Fxq "$requirement_id" "$baseline"; then
                      echo "runtime-spine job-DAG repair remains in inherited debt baseline: $requirement_id" >&2
                      exit 1
                    fi
                    grep -Fq "r[impl $requirement_id]" "$implementation_path"
                    grep -Fq "r[verify $requirement_id]" "$verification_path"
                  done
                  jq -r '.rejected_candidates[]' "$runtime_spine_job_dag_repairs_generated" \
                    | while IFS= read -r requirement_id
                  do
                    if ! grep -Fxq "$requirement_id" "$baseline"; then
                      echo "rejected runtime-spine job-DAG candidate left inherited debt: $requirement_id" >&2
                      exit 1
                    fi
                  done

                  nickel typecheck "$runtime_spine_sam_repairs"
                  nickel export "$runtime_spine_sam_repairs" --format json > "$TMPDIR/runtime-spine-sam-repairs.json"
                  diff -u "$runtime_spine_sam_repairs_generated" "$TMPDIR/runtime-spine-sam-repairs.json"
                  sam_repair_count="$(jq '.repairs | length' "$runtime_spine_sam_repairs_generated")"
                  test "$sam_repair_count" -eq "$expected_runtime_spine_sam_repair_count"
                  unique_sam_repair_count="$(jq -r '.repairs[].requirement_id' "$runtime_spine_sam_repairs_generated" | sort -u | wc -l)"
                  test "$unique_sam_repair_count" -eq "$expected_runtime_spine_sam_repair_count"
                  candidate_sam_count="$(jq '.candidate_count' "$runtime_spine_sam_repairs_generated")"
                  test "$candidate_sam_count" -eq "$expected_runtime_spine_sam_repair_count"
                  rejected_sam_count="$(jq '.rejected_candidates | length' "$runtime_spine_sam_repairs_generated")"
                  test "$rejected_sam_count" -eq 0
                  jq -r '.repairs[] | [.requirement_id, .implementation_path, .verification_path] | @tsv' \
                    "$runtime_spine_sam_repairs_generated" \
                    | while IFS="$(printf '\t')" read -r requirement_id implementation_path verification_path
                  do
                    if grep -Fxq "$requirement_id" "$baseline"; then
                      echo "runtime-spine SAM repair remains in inherited debt baseline: $requirement_id" >&2
                      exit 1
                    fi
                    grep -Fq "r[impl $requirement_id]" "$implementation_path"
                    grep -Fq "r[verify $requirement_id]" "$verification_path"
                  done

                  nickel typecheck "$runtime_spine_content_refs_repairs"
                  nickel export "$runtime_spine_content_refs_repairs" --format json \
                    > "$TMPDIR/runtime-spine-content-refs-repairs.json"
                  diff -u \
                    "$runtime_spine_content_refs_repairs_generated" \
                    "$TMPDIR/runtime-spine-content-refs-repairs.json"
                  content_refs_candidate_count="$(jq '.candidate_count' "$runtime_spine_content_refs_repairs_generated")"
                  test "$content_refs_candidate_count" -eq "$expected_runtime_spine_content_refs_candidate_count"
                  content_refs_repair_count="$(jq '.repairs | length' "$runtime_spine_content_refs_repairs_generated")"
                  test "$content_refs_repair_count" -eq "$expected_runtime_spine_content_refs_repair_count"
                  unique_content_refs_repair_count="$(jq -r '.repairs[].requirement_id' \
                    "$runtime_spine_content_refs_repairs_generated" | sort -u | wc -l)"
                  test "$unique_content_refs_repair_count" -eq "$expected_runtime_spine_content_refs_repair_count"
                  content_refs_rejected_count="$(jq '.rejected_candidates | length' \
                    "$runtime_spine_content_refs_repairs_generated")"
                  test "$content_refs_rejected_count" -eq "$expected_runtime_spine_content_refs_rejected_count"
                  unique_content_refs_rejected_count="$(jq -r '.rejected_candidates[].requirement_id' \
                    "$runtime_spine_content_refs_repairs_generated" | sort -u | wc -l)"
                  test "$unique_content_refs_rejected_count" -eq "$expected_runtime_spine_content_refs_rejected_count"
                  jq -r '.repairs[] | [.requirement_id, .implementation_path, .verification_path] | @tsv' \
                    "$runtime_spine_content_refs_repairs_generated" \
                    | while IFS="$(printf '\t')" read -r requirement_id implementation_path verification_path
                  do
                    if jq -e --arg id "$requirement_id" '.withdrawn_repairs | any(.requirement_id == $id)' \
                      "$coverage_corrections_generated" > /dev/null; then
                      continue
                    fi
                    if grep -Fxq "$requirement_id" "$baseline"; then
                      echo "runtime-spine content-ref repair remains in inherited debt baseline: $requirement_id" >&2
                      exit 1
                    fi
                    grep -Fq "r[impl $requirement_id]" "$implementation_path"
                    grep -Fq "r[verify $requirement_id]" "$verification_path"
                  done
                  jq -r '.rejected_candidates[] | [.requirement_id, .counterexample_path] | @tsv' \
                    "$runtime_spine_content_refs_repairs_generated" \
                    | while IFS="$(printf '\t')" read -r requirement_id counterexample_path
                  do
                    if ! grep -Fxq "$requirement_id" "$baseline"; then
                      echo "rejected runtime-spine content-ref candidate left inherited debt: $requirement_id" >&2
                      exit 1
                    fi
                    test -f "$counterexample_path"
                  done

                  nickel typecheck "$runtime_spine_preserves_boundary_repairs"
                  nickel export "$runtime_spine_preserves_boundary_repairs" --format json \
                    > "$TMPDIR/runtime-spine-preserves-boundary-repairs.json"
                  diff -u \
                    "$runtime_spine_preserves_boundary_repairs_generated" \
                    "$TMPDIR/runtime-spine-preserves-boundary-repairs.json"
                  preserves_boundary_candidate_count="$(jq '.candidate_count' \
                    "$runtime_spine_preserves_boundary_repairs_generated")"
                  test "$preserves_boundary_candidate_count" -eq \
                    "$expected_runtime_spine_preserves_boundary_candidate_count"
                  preserves_boundary_repair_count="$(jq '.repairs | length' \
                    "$runtime_spine_preserves_boundary_repairs_generated")"
                  test "$preserves_boundary_repair_count" -eq \
                    "$expected_runtime_spine_preserves_boundary_candidate_count"
                  unique_preserves_boundary_repair_count="$(jq -r '.repairs[].requirement_id' \
                    "$runtime_spine_preserves_boundary_repairs_generated" | sort -u | wc -l)"
                  test "$unique_preserves_boundary_repair_count" -eq \
                    "$expected_runtime_spine_preserves_boundary_candidate_count"
                  preserves_boundary_rejected_count="$(jq '.rejected_candidates | length' \
                    "$runtime_spine_preserves_boundary_repairs_generated")"
                  test "$preserves_boundary_rejected_count" -eq 0
                  jq -r '.repairs[] | [.requirement_id, .implementation_path, .verification_path] | @tsv' \
                    "$runtime_spine_preserves_boundary_repairs_generated" \
                    | while IFS="$(printf '\t')" read -r requirement_id implementation_path verification_path
                  do
                    if jq -e --arg id "$requirement_id" '.withdrawn_repairs | any(.requirement_id == $id)' \
                      "$coverage_corrections_generated" > /dev/null; then
                      continue
                    fi
                    if grep -Fxq "$requirement_id" "$baseline"; then
                      echo "runtime-spine Preserves boundary repair remains in inherited debt baseline: $requirement_id" >&2
                      exit 1
                    fi
                    grep -Fq "r[impl $requirement_id]" "$implementation_path"
                    grep -Fq "r[verify $requirement_id]" "$verification_path"
                  done

                  for repaired in \
                    molten.choreography.chorus_design_reference \
                    molten.evidence.valence_stack_adapter.docs \
                    molten.testing.receipt_driven_traceability.coverage_derivation
                  do
                    if grep -Fxq "$repaired" "$baseline"; then
                      echo "verified repair remains in inherited debt baseline: $repaired" >&2
                      exit 1
                    fi
                  done
                  grep -Fq 'r[impl molten.choreography.chorus_design_reference]' crates/molten-protocol-session-core/src/conversation/typed/guard.rs
                  grep -Fq 'r[verify molten.choreography.chorus_design_reference]' src/protocol/tests/typed.rs
                  grep -Fq 'r[impl molten.evidence.valence_stack_adapter.docs]' crates/molten-core/src/stack/mod.rs
                  grep -Fq 'r[verify molten.evidence.valence_stack_adapter.docs]' crates/molten-core/src/stack/tests.rs
                  grep -Fq 'r[impl molten.testing.receipt_driven_traceability.coverage_derivation]' crates/molten-evidence-proof-core/src/traceability/tracking/runs.rs
                  grep -Fq 'r[verify molten.testing.receipt_driven_traceability.coverage_derivation]' src/testing/traceability/parts/tests/p001/body.rs
                  touch "$out"
                '';
            # r[impl molten.testing.ci_workspace_member_coverage]
            # `cargo nextest run --profile ci` over prebuilt unit2nix test binaries of the selected workspace
            # members (attrset member -> binaries). `receipt` adds the canonical CI run receipt; `postRun`
            # runs inside the source copy after nextest wrote target/nextest/ci/junit.xml.
            mkWorkspaceNextest =
              {
                name,
                members,
                receipt ? false,
                postRun ? "",
              }:
              pkgs.runCommand name
                {
                  nativeBuildInputs = [
                    rustToolchain
                    pkgs.cargo-nextest
                    pkgs.nickel
                    fastpathQuint.quint
                    pkgs.perl
                    pkgs.python3
                  ]
                  ++ pkgs.lib.optional receipt moltenPkg;
                  src = sourceForConfigChecks;
                  testBinarySets = pkgs.lib.concatStringsSep " " (
                    pkgs.lib.mapAttrsToList (member: binaries: "${member}=${binaries}") members
                  );
                  inherit targetTriple rustLibDir;
                }
                ''
                  set -euo pipefail
                  export HOME="$TMPDIR/home"
                  mkdir -p "$HOME"
                  cp -R $src source
                  chmod -R u+w source
                  cd source
                  cargo metadata --format-version 1 --no-deps --locked > cargo-metadata.json
                  perl -MJSON::PP -e '
                    use strict;
                    use warnings;
                    my $metadata_path = "cargo-metadata.json";
                    my $target_triple = $ENV{targetTriple};
                    my $rust_lib_dir = $ENV{rustLibDir};
                    my $metadata = decode_json(do { local $/; open my $fh, "<", $metadata_path or die "open $metadata_path: $!"; <$fh> });
                    my %packages = map { $_->{name} => $_ } @{$metadata->{packages}};

                    my %rust_binaries;
                    my $target_directory;
                    for my $set (split " ", $ENV{testBinarySets}) {
                      my ($member, $root) = split /=/, $set, 2;
                      my $package = $packages{$member} or die "cargo metadata did not contain package $member\n";
                      my $test_dir = "$root/tests";
                      die "missing unit2nix test binary directory for $member: $test_dir\n" unless -d $test_dir;
                      $target_directory //= $root;
                      my $index = 0;
                      for my $path (sort glob("$test_dir/*")) {
                        next unless -f $path && -x $path;
                        next unless system("$path --list --format terse >/dev/null 2>&1") == 0;
                        (my $name = $path) =~ s{.*/}{};
                        my $id = "$member" . "::nix-test/$index/$name";
                        $rust_binaries{$id} = {
                          "binary-id" => $id,
                          "binary-name" => $name,
                          "package-id" => $package->{id},
                          "kind" => "test",
                          "binary-path" => $path,
                          "build-platform" => "target",
                        };
                        $index++;
                      }
                      die "no libtest-compatible binaries found for $member in $test_dir\n" unless $index;
                    }
                    die "no workspace member test binaries selected\n" unless defined $target_directory;

                    my $binaries_metadata = {
                      "rust-build-meta" => {
                        "target-directory" => $target_directory,
                        "base-output-directories" => ["tests"],
                        "non-test-binaries" => {},
                        "build-script-out-dirs" => {},
                        "build-script-info" => {},
                        "linked-paths" => [],
                        "platforms" => {
                          "host" => {
                            "platform" => {
                              "triple" => $target_triple,
                              "target-features" => "unknown",
                            },
                            "libdir" => {
                              "status" => "available",
                              "path" => $rust_lib_dir,
                            },
                          },
                          "targets" => [],
                        },
                        "target-platforms" => [{
                          "triple" => $target_triple,
                          "target-features" => "unknown",
                        }],
                        "target-platform" => undef,
                      },
                      "rust-binaries" => \%rust_binaries,
                    };

                    open my $out, ">", "binaries-metadata.json" or die "write binaries-metadata.json: $!";
                    print $out JSON::PP->new->canonical->pretty->encode($binaries_metadata);
                  '
                  cargo nextest run \
                    --profile ci \
                    --user-config-file none \
                    --cargo-metadata cargo-metadata.json \
                    --binaries-metadata binaries-metadata.json \
                    --no-tests fail
                  mkdir -p "$out"
                  cp cargo-metadata.json binaries-metadata.json "$out"/
                  if [ ! -s target/nextest/ci/junit.xml ]; then
                    echo "missing CI JUnit evidence at target/nextest/ci/junit.xml" >&2
                    find target/nextest -maxdepth 4 -type f | sort >&2 || true
                    exit 1
                  fi
                  cp target/nextest/ci/junit.xml "$out"/
                  # Every selected member must have executed tests: a member silently dropped by a filter fails.
                  python3 scripts/ci-coverage.py junit-members --junit target/nextest/ci/junit.xml \
                    $(for set in $testBinarySets; do printf ' --member %s' "''${set%%=*}"; done)
                  ${pkgs.lib.optionalString receipt ''
                    molten test traceability ci-run-receipt \
                      --source-marker "$src" \
                      --profile-id ci \
                      --command-surface 'cargo nextest run --profile ci --user-config-file none --cargo-metadata cargo-metadata.json --binaries-metadata binaries-metadata.json --no-tests fail' \
                      --nextest-config .config/nextest.toml \
                      --cargo-metadata cargo-metadata.json \
                      --binaries-metadata binaries-metadata.json \
                      --junit target/nextest/ci/junit.xml \
                      --caveat 'JUnit is a rendered view over canonical CI receipt metadata' \
                      --out "$out/ci-test-run-receipt.preserves"
                  ''}
                  ${postRun}
                '';
            # The hermetic molten-core rail also proves its Hegel properties exist, ran, and passed.
            moltenCoreHegelCoverage = ''
              python3 scripts/ci-coverage.py hegel-coverage --junit target/nextest/ci/junit.xml
              printf 'hegel-coverage decision=pass\n' > "$out/hegel-coverage.txt"
            '';
          in
          rec {
            # The hermetic nextest check supplies binary metadata for CLI tests
            # using CARGO_BIN_EXE_molten; the raw unit2nix libtest runner does not.
            molten = nextest;
            molten-node-host = mkWorkspaceNextest {
              name = "molten-node-host-nextest";
              members = { inherit (workspaceTestBinarySets) molten-node-host; };
            };
            molten-core = mkWorkspaceNextest {
              name = "molten-core-nextest";
              members = { inherit (workspaceTestBinarySets) molten-core; };
              postRun = moltenCoreHegelCoverage;
            };
            molten-release-policy = mkWorkspaceNextest {
              name = "molten-release-policy-nextest";
              members = { inherit (workspaceTestBinarySets) molten-release-policy; };
            };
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
            # Full molten-core unit/property tests under the default std feature set.
            molten-core-tests = ws.test.check."molten-core";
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
            clippy = ws.clippy.allWorkspaceMembers;
            executable-extent-consumer =
              assert executableExtentSource != null;
              assert mantleExecutableExtentFixtureBindings != [ ];
              pkgs.runCommand "molten-executable-extent-consumer"
                {
                  src = ./.;
                  nativeBuildInputs = [
                    pkgs.jq
                    pkgs.nickel
                    pkgs.ripgrep
                  ];
                }
                ''
                  set -eu
                  cd "$src"

                  # The producer fixtures' exact Mantle blob identities are verified here.
                  test -e ${vendoredSourcesCheck}

                  # Product source identities are admitted from parsed manifests and lockfiles above.
                  # The focused Octet snapshot retains its own vendored source carrier.
                  if rg -n '/home/|\.\./\.\./executable-extent' \
                    checks/executable-extent-octet; then
                    echo 'focused Octet source contains an ambient sibling path' >&2
                    exit 1
                  fi
                  if rg -n 'executable-extent-(core|conformance|linux)[[:space:]]*=[[:space:]]*\{[[:space:]]*path' \
                    Cargo.toml crates/molten-core/Cargo.toml; then
                    echo 'executable-extent sibling path is not admitted' >&2
                    exit 1
                  fi

                  nickel format --check \
                    schemas/executable-extent/consumer-receipt-contract.ncl \
                    schemas/executable-extent/fixtures/*.ncl
                  nickel typecheck schemas/executable-extent/fixtures/consumer-receipt.valid.ncl
                  nickel export --format json \
                    schemas/executable-extent/fixtures/consumer-receipt.valid.ncl \
                    > "$TMPDIR/consumer-receipt.json"
                  jq -S . \
                    tests/fixtures/executable-extent/molten-executable-extent-consumer-receipt.valid.json \
                    > "$TMPDIR/checked-consumer-receipt.json"
                  jq -S . "$TMPDIR/consumer-receipt.json" \
                    > "$TMPDIR/exported-consumer-receipt.json"
                  diff -u \
                    "$TMPDIR/checked-consumer-receipt.json" \
                    "$TMPDIR/exported-consumer-receipt.json"
                  for fixture in schemas/executable-extent/fixtures/*.invalid.ncl; do
                    if nickel export --format json "$fixture" \
                      > "$TMPDIR/invalid.json" 2> "$TMPDIR/invalid.stderr"; then
                      echo "invalid executable-extent fixture passed: $fixture" >&2
                      exit 1
                    fi
                  done
                  jq -e '.additionalProperties == false' \
                    schemas/executable-extent/molten-executable-extent-consumer-receipt-v1.schema.json \
                    > /dev/null
                  touch "$out"
                '';
            vendored-sources = vendoredSourcesCheck;
            executable-extent-octet-deny-all =
              assert octetToolchainAdmitted;
              (octet-toolchain.lib.mkConsumerCheck {
                inherit system;
                src = executableExtentOctetWorkspace;
                packages = [ "molten-executable-extent-octet" ];
                cargoExtraArgs = "--all-targets --all-features";
                cargoLock = ./checks/executable-extent-octet/Cargo.lock;
              }).overrideAttrs
                (_previous: {
                  DYLINT_RUSTFLAGS = "--deny warnings";
                });
            fabric-execution-octet-deny-all =
              assert octetToolchainAdmitted;
              (octet-toolchain.lib.mkConsumerCheck {
                inherit system;
                src = fabricExecutionOctetWorkspace;
                packages = [ "molten-fabric-execution-octet" ];
                cargoExtraArgs = "--all-targets --all-features";
                cargoLock = ./checks/fabric-execution-octet/Cargo.lock;
              }).overrideAttrs
                (_previous: {
                  DYLINT_RUSTFLAGS = "--deny warnings";
                });
            native-system-extension-octet-deny-all =
              assert octetToolchainAdmitted;
              (octet-toolchain.lib.mkConsumerCheck {
                inherit system;
                src = nativeSystemExtensionOctetWorkspace;
                packages = [ "molten-native-system-extension-octet" ];
                cargoExtraArgs = "--all-targets --all-features";
                cargoLock = ./checks/native-system-extension-octet/Cargo.lock;
              }).overrideAttrs
                (_previous: {
                  DYLINT_RUSTFLAGS = "--deny warnings";
                });
            world-commit-octet-deny-all =
              assert octetToolchainAdmitted;
              (octet-toolchain.lib.mkConsumerCheck {
                inherit system;
                src = worldCommitOctetWorkspace;
                packages = [ "molten-world-commit-octet" ];
                cargoExtraArgs = "--all-targets --all-features";
                cargoLock = ./checks/world-commit-octet/Cargo.lock;
              }).overrideAttrs
                (_previous: {
                  DYLINT_RUSTFLAGS = "--deny warnings";
                });
            world-head-octet-deny-all =
              assert octetToolchainAdmitted;
              (octet-toolchain.lib.mkConsumerCheck {
                inherit system;
                src = worldHeadOctetWorkspace;
                packages = [ "molten-world-head-octet" ];
                cargoExtraArgs = "--all-targets --all-features";
                cargoLock = ./checks/world-head-octet/Cargo.lock;
              }).overrideAttrs
                (_previous: {
                  DYLINT_RUSTFLAGS = "--deny warnings";
                });
            world-merge-octet-deny-all =
              assert octetToolchainAdmitted;
              (octet-toolchain.lib.mkConsumerCheck {
                inherit system;
                src = worldMergeOctetWorkspace;
                packages = [ "molten-world-merge-octet" ];
                cargoExtraArgs = "--all-targets --all-features";
                cargoLock = ./checks/world-merge-octet/Cargo.lock;
              }).overrideAttrs
                (_previous: {
                  DYLINT_RUSTFLAGS = "--deny warnings";
                });
            world-distribution-octet-deny-all =
              assert octetToolchainAdmitted;
              (octet-toolchain.lib.mkConsumerCheck {
                inherit system;
                src = worldDistributionOctetWorkspace;
                packages = [ "molten-world-distribution-octet" ];
                cargoExtraArgs = "--all-targets --all-features";
                cargoLock = ./checks/world-distribution-octet/Cargo.lock;
              }).overrideAttrs
                (_previous: {
                  DYLINT_RUSTFLAGS = "--deny warnings";
                });
            world-snapshot-octet-deny-all =
              assert octetToolchainAdmitted;
              (octet-toolchain.lib.mkConsumerCheck {
                inherit system;
                src = worldSnapshotOctetWorkspace;
                packages = [ "molten-world-snapshot-octet" ];
                cargoExtraArgs = "--all-targets --all-features";
                cargoLock = ./checks/world-snapshot-octet/Cargo.lock;
              }).overrideAttrs
                (_previous: {
                  DYLINT_RUSTFLAGS = "--deny warnings";
                });
            world-snapshot-dependency-identity =
              pkgs.runCommand "molten-world-snapshot-dependency-identity"
                {
                  nativeBuildInputs = [ pkgs.ripgrep ];
                }
                ''
                  test -f ${worldSnapshotSources.chaoscontrol}/crates/chaoscontrol-snapshot-descriptor/src/lib.rs
                  test -f ${worldSnapshotSources.chaoscontrol}/.cairn/archive/1970-01-01-adopt-vm-cohort-mechanics/tasks.md
                  test -f ${worldSnapshotSources.vmCohort}/crates/vm-cohort-core/src/lib.rs
                  test -f ${worldSnapshotSources.vmCohort}/.cairn/archive/1970-01-01-build-vm-cohort/tasks.md
                  if rg -n 'chaoscontrol_|chaoscontrol-|molten::|molten-' \
                    ${worldSnapshotSources.vmCohort}/crates/vm-cohort-core; then
                    echo "consumer-domain meaning leaked into VM Cohort core" >&2
                    exit 1
                  fi
                  touch "$out"
                '';
            world-benchmark-octet-deny-all =
              assert octetToolchainAdmitted;
              (octet-toolchain.lib.mkConsumerCheck {
                inherit system;
                src = worldBenchmarkOctetWorkspace;
                packages = [ "molten-world-benchmark-octet" ];
                cargoExtraArgs = "--all-targets --all-features";
                cargoLock = ./checks/world-benchmark-octet/Cargo.lock;
              }).overrideAttrs
                (_previous: {
                  DYLINT_RUSTFLAGS = "--deny warnings";
                });
            world-authority-octet-deny-all =
              assert octetToolchainAdmitted;
              (octet-toolchain.lib.mkConsumerCheck {
                inherit system;
                src = worldAuthorityOctetWorkspace;
                packages = [ "molten-world-authority-octet" ];
                cargoExtraArgs = "--all-targets --all-features";
                cargoLock = ./checks/world-authority-octet/Cargo.lock;
              }).overrideAttrs
                (_previous: {
                  DYLINT_RUSTFLAGS = "--deny warnings";
                });
            world-authority-dependency-identity =
              pkgs.runCommand "molten-world-authority-dependency-identity" { }
                ''
                  test -f ${basalt-src}/src/world_branch_authority/mod.rs
                  test -f ${basalt-src}/.cairn/archive/2026-08-26-add-world-branch-authority-policy/tasks.md
                  test -f ${./.cairn/archive/1970-01-01-bind-world-promotion-to-effect-release/tasks.md}
                  test -f ${./crates/molten-core/src/world_branch_authority/mod.rs}
                  test -f ${./src/world_branch_authority/promotion.rs}
                  grep -Fq 'dispatch_authorized: false' ${./src/world_branch_authority/promotion.rs}
                  ! grep -Fq 'fn dispatch' ${./src/world_branch_authority/ports.rs}
                  touch "$out"
                '';
            world-authority-schema-inventory =
              pkgs.runCommand "molten-world-authority-schema-inventory"
                {
                  nativeBuildInputs = [ pkgs.ripgrep ];
                }
                ''
                  schema_root=${./schemas/preserves-boundaries}
                  expected_schema_count=5
                  actual_schema_count="$(find "$schema_root" -maxdepth 1 -type f -name 'molten-world-branch-authority-*.preserves' | wc -l)"
                  test "$actual_schema_count" -eq "$expected_schema_count"
                  for schema_id in \
                    molten.world-branch-authority-plan.v1 \
                    molten.world-branch-authority-observation.v1 \
                    molten.world-branch-authority-activation.v1 \
                    molten.world-branch-authority-transfer.v1 \
                    molten.world-branch-authority-receipt.v1
                  do
                    rg -F "<schema-id \"$schema_id\">" "$schema_root" >/dev/null
                  done
                  touch "$out"
                '';
            world-benchmark-dependency-identity =
              pkgs.runCommand "molten-world-benchmark-dependency-identity" { }
                ''
                  test -f ${worldSnapshotSources.chaoscontrol}/crates/chaoscontrol-snapshot-descriptor/src/lib.rs
                  test -f ${./crates/molten-core/src/world_benchmark/mod.rs}
                  touch "$out"
                '';
            world-replay-octet-deny-all =
              assert octetToolchainAdmitted;
              (octet-toolchain.lib.mkConsumerCheck {
                inherit system;
                src = worldReplayOctetWorkspace;
                packages = [ "molten-world-replay-octet" ];
                cargoExtraArgs = "--all-targets --all-features";
                cargoLock = ./checks/world-replay-octet/Cargo.lock;
              }).overrideAttrs
                (_previous: {
                  DYLINT_RUSTFLAGS = "--deny warnings";
                });
            world-replay-schema-inventory =
              pkgs.runCommand "molten-world-replay-schema-inventory"
                {
                  nativeBuildInputs = [ pkgs.ripgrep ];
                }
                ''
                  test -f ${./schemas/preserves-boundaries/molten-world-transition-trace-v1.preserves}
                  test -f ${./schemas/preserves-boundaries/molten-world-replay-capsule-v1.preserves}
                  test -f ${./schemas/preserves-boundaries/molten-world-replay-plan-v1.preserves}
                  test -f ${./schemas/preserves-boundaries/molten-world-replay-divergence-v1.preserves}
                  test -f ${./schemas/preserves-boundaries/molten-world-replay-receipt-v1.preserves}
                  test -f ${./schemas/preserves-boundaries/molten-world-replay-import-receipt-v1.preserves}
                  rg -q 'molten.world-replay.transition-trace.v1' ${./schemas/preserves-boundaries/molten-world-transition-trace-v1.preserves}
                  rg -q 'molten.world-replay.capsule.v1' ${./schemas/preserves-boundaries/molten-world-replay-capsule-v1.preserves}
                  rg -q 'molten.world-replay.receipt.v1' ${./schemas/preserves-boundaries/molten-world-replay-receipt-v1.preserves}
                  touch "$out"
                '';
            # r[verify molten.world_operator.verification]
            world-operator-octet-deny-all =
              assert octetToolchainAdmitted;
              (octet-toolchain.lib.mkConsumerCheck {
                inherit system;
                src = worldOperatorOctetWorkspace;
                packages = [ "molten-world-operator-octet" ];
                cargoExtraArgs = "--all-targets --all-features";
                cargoLock = ./checks/world-operator-octet/Cargo.lock;
              }).overrideAttrs
                (_previous: {
                  DYLINT_RUSTFLAGS = "--deny warnings";
                });
            # r[verify molten.world_state_oracle.verification]
            world-state-oracle-octet-deny-all =
              assert octetToolchainAdmitted;
              (octet-toolchain.lib.mkConsumerCheck {
                inherit system;
                src = worldStateOracleOctetWorkspace;
                packages = [ "molten-world-state-oracle-octet" ];
                cargoExtraArgs = "--all-targets --all-features";
                cargoLock = ./checks/world-state-oracle-octet/Cargo.lock;
              }).overrideAttrs
                (_previous: {
                  DYLINT_RUSTFLAGS = "--deny warnings";
                });
            world-state-oracle-schema-inventory =
              pkgs.runCommand "molten-world-state-oracle-schema-inventory"
                {
                  nativeBuildInputs = [ pkgs.ripgrep ];
                }
                ''
                  schema_root=${./schemas/preserves-boundaries}
                  expected_schema_count=4
                  actual_schema_count="$(find "$schema_root" -maxdepth 1 -type f -name 'molten-semantic-state-oracle-*.preserves' | wc -l)"
                  test "$actual_schema_count" -eq "$expected_schema_count"
                  for schema_id in \
                    molten.semantic-state-oracle-source.v1 \
                    molten.semantic-state-oracle-observation.v1 \
                    molten.semantic-state-oracle-comparison.v1 \
                    molten.semantic-state-oracle-projection.v1
                  do
                    rg -F "<schema-id \"$schema_id\">" "$schema_root" >/dev/null
                  done
                  touch "$out"
                '';
            world-state-oracle-format-contract =
              pkgs.runCommand "molten-world-state-oracle-format-contract"
                {
                  nativeBuildInputs = [
                    pkgs.bash
                    pkgs.coreutils
                    pkgs.gnugrep
                    pkgs.gnused
                    pkgs.perl
                    pkgs.python3
                  ];
                }
                ''
                  set -euo pipefail
                  cp -R ${doltlite-src} "$TMPDIR/doltlite-source"
                  chmod -R u+w "$TMPDIR/doltlite-source"
                  bash "$TMPDIR/doltlite-source/test/storage_format_contract_test.sh" \
                    ${doltliteOracle}/bin/doltlite
                  touch "$out"
                '';
            world-state-oracle-upstream-harnesses =
              pkgs.runCommand "molten-world-state-oracle-upstream-harnesses" { }
                ''
                  set -euo pipefail
                  harness_root=${doltliteOracle}/libexec/molten-doltlite-oracle
                  for harness in \
                    detached_head_test \
                    concurrent_commit_test \
                    vc_concurrency_test \
                    multi_process_test \
                    multi_process_gc_test \
                    gc_tip_survival_test \
                    corruption_test \
                    commit_deserialize_test \
                    catalog_serialize_determinism_test \
                    serialize_pending_test
                  do
                    "$harness_root/$harness"
                  done
                  touch "$out"
                '';
            # r[verify molten.prolly_map.verification]
            prolly-map-octet-deny-all =
              assert octetToolchainAdmitted;
              (octet-toolchain.lib.mkConsumerCheck {
                inherit system;
                src = prollyMapOctetWorkspace;
                packages = [ "molten-prolly-map-octet" ];
                cargoExtraArgs = "--all-targets --all-features";
                cargoLock = ./checks/prolly-map-octet/Cargo.lock;
              }).overrideAttrs
                (_previous: {
                  DYLINT_RUSTFLAGS = "--deny warnings";
                });
            prolly-map-schema-inventory =
              pkgs.runCommand "molten-prolly-map-schema-inventory"
                {
                  nativeBuildInputs = [ pkgs.ripgrep ];
                }
                ''
                  schema_root=${./schemas/preserves-boundaries}
                  expected_schema_count=10
                  actual_schema_count="$(find "$schema_root" -maxdepth 1 -type f -name 'molten-prolly-*.preserves' | wc -l)"
                  test "$actual_schema_count" -eq "$expected_schema_count"
                  for schema_id in \
                    molten.prolly-map-profile.v1 \
                    molten.prolly-leaf-node.v1 \
                    molten.prolly-internal-node.v1 \
                    molten.prolly-map-root.v1 \
                    molten.prolly-map-edit-plan.v1 \
                    molten.prolly-map-diff.v1 \
                    molten.prolly-map-gc-plan.v1 \
                    molten.prolly-map-publication-receipt.v1 \
                    molten.prolly-map-differential.v1 \
                    molten.prolly-map-benchmark.v1
                  do
                    rg -F "<schema-id \"$schema_id\">" "$schema_root" >/dev/null
                  done
                  touch "$out"
                '';
            # r[verify molten.coordination_delivery.final_validation]
            coordination-delivery-octet-deny-all =
              assert octetToolchainAdmitted;
              (octet-toolchain.lib.mkConsumerCheck {
                inherit system;
                src = coordinationDeliveryOctetWorkspace;
                packages = [ "molten-coordination-delivery-octet" ];
                cargoExtraArgs = "--all-targets --all-features";
                cargoLock = ./checks/coordination-delivery-octet/Cargo.lock;
              }).overrideAttrs
                (_previous: {
                  DYLINT_RUSTFLAGS = "--deny warnings";
                });
            node-ingress-octet-deny-all =
              assert octetToolchainAdmitted;
              (octet-toolchain.lib.mkConsumerCheck {
                inherit system;
                src = nodeIngressOctetWorkspace;
                packages = [ "molten-node-ingress-octet" ];
                cargoExtraArgs = "--all-targets --all-features";
                cargoLock = ./checks/node-ingress-octet/Cargo.lock;
              }).overrideAttrs
                (_previous: {
                  DYLINT_RUSTFLAGS = "--deny warnings";
                });
            coordination-delivery-schema-inventory =
              pkgs.runCommand "molten-coordination-delivery-schema-inventory"
                {
                  nativeBuildInputs = [ pkgs.ripgrep ];
                }
                ''
                  schema_root=${./schemas/preserves-boundaries}
                  expected_schema_count=17
                  actual_schema_count="$(find "$schema_root" -maxdepth 1 -type f -name 'molten-coordination-delivery-*.preserves' | wc -l)"
                  test "$actual_schema_count" -eq "$expected_schema_count"
                  for schema_id in \
                    molten.coordination-delivery-manifest.v1 \
                    molten.coordination-delivery-policy.v1 \
                    molten.coordination-delivery-host-binding.v1 \
                    molten.coordination-delivery-item.v1 \
                    molten.coordination-delivery-token.v1 \
                    molten.coordination-delivery-attempt.v1 \
                    molten.coordination-delivery-state.v1 \
                    molten.coordination-delivery-ack.v1 \
                    molten.coordination-delivery-nack.v1 \
                    molten.coordination-delivery-expiry.v1 \
                    molten.coordination-delivery-retry.v1 \
                    molten.coordination-delivery-dead-letter.v1 \
                    molten.coordination-delivery-redrive.v1 \
                    molten.coordination-delivery-transition.v1 \
                    molten.coordination-delivery-status.v1 \
                    molten.coordination-delivery-commit-receipt.v1 \
                    molten.coordination-delivery-worker-plan.v1
                  do
                    rg -F "<schema-id \"$schema_id\">" "$schema_root" >/dev/null
                  done
                  touch "$out"
                '';
            # r[verify molten.addressable_actor.verification]
            addressable-actor-octet-deny-all =
              assert octetToolchainAdmitted;
              (octet-toolchain.lib.mkConsumerCheck {
                inherit system;
                src = addressableActorOctetWorkspace;
                packages = [ "molten-addressable-actor-octet" ];
                cargoExtraArgs = "--all-targets --all-features";
                cargoLock = ./checks/addressable-actor-octet/Cargo.lock;
              }).overrideAttrs
                (_previous: {
                  DYLINT_RUSTFLAGS = "--deny warnings";
                });
            addressable-actor-schema-inventory =
              pkgs.runCommand "molten-addressable-actor-schema-inventory"
                {
                  nativeBuildInputs = [ pkgs.ripgrep ];
                }
                ''
                  schema_root=${./schemas/preserves-boundaries}
                  expected_schema_count=11
                  actual_schema_count="$(find "$schema_root" -maxdepth 1 -type f -name 'molten-addressable-actor-*.preserves' | wc -l)"
                  test "$actual_schema_count" -eq "$expected_schema_count"
                  for schema_id in \
                    molten.addressable-actor.key.v1 \
                    molten.addressable-actor.profile.v1 \
                    molten.addressable-actor.survival-matrix.v1 \
                    molten.addressable-actor.state.v1 \
                    molten.addressable-actor.request.v1 \
                    molten.addressable-actor.wake.v1 \
                    molten.addressable-actor.transition.v1 \
                    molten.addressable-actor.effect-intent.v1 \
                    molten.addressable-actor.status.v1 \
                    molten.addressable-actor.host-binding.v1 \
                    molten.addressable-actor.commit-receipt.v1
                  do
                    rg -F "<schema-id \"$schema_id\">" "$schema_root" >/dev/null
                  done
                  touch "$out"
                '';
            # r[verify molten.world_faults.verification]
            world-faults-octet-deny-all =
              assert octetToolchainAdmitted;
              (octet-toolchain.lib.mkConsumerCheck {
                inherit system;
                src = worldFaultsOctetWorkspace;
                packages = [ "molten-world-faults-octet" ];
                cargoExtraArgs = "--all-targets --all-features";
                cargoLock = ./checks/world-faults-octet/Cargo.lock;
              }).overrideAttrs
                (_previous: {
                  DYLINT_RUSTFLAGS = "--deny warnings";
                });
            world-faults-schema-inventory =
              pkgs.runCommand "molten-world-faults-schema-inventory"
                {
                  nativeBuildInputs = [ pkgs.ripgrep ];
                }
                ''
                  schema_root=${./schemas/preserves-boundaries}
                  expected_schema_count=3
                  actual_schema_count="$(find "$schema_root" -maxdepth 1 -type f -name 'molten-world-*fault*.preserves' -o -name 'molten-world-mutation-inventory-v1.preserves' | wc -l)"
                  test "$actual_schema_count" -eq "$expected_schema_count"
                  for schema_id in \
                    molten.world-mutation-inventory.v1 \
                    molten.world-fault-profile.v2 \
                    molten.world-fault-conformance-receipt.v2
                  do
                    rg -F "<schema-id \"$schema_id\">" "$schema_root" >/dev/null
                  done
                  touch "$out"
                '';
            world-operator-schema-inventory =
              pkgs.runCommand "molten-world-operator-schema-inventory"
                {
                  nativeBuildInputs = [ pkgs.ripgrep ];
                }
                ''
                  schema_root=${./schemas/preserves-boundaries}
                  expected_schema_count=4
                  actual_schema_count="$(find "$schema_root" -maxdepth 1 -type f -name 'molten-world-workflow-*.preserves' | wc -l)"
                  test "$actual_schema_count" -eq "$expected_schema_count"
                  for schema_id in \
                    molten.world-workflow.request.v1 \
                    molten.world-workflow.plan.v1 \
                    molten.world-workflow.receipt.v1 \
                    molten.world-workflow.summary.v1
                  do
                    rg -F "<schema-id \"$schema_id\">" "$schema_root" >/dev/null
                  done
                  touch "$out"
                '';
            world-operator-dependency-identity =
              pkgs.runCommand "molten-world-operator-dependency-identity" { }
                ''
                  test -f ${./.cairn/archive/2026-08-26-introduce-world-commit-core/tasks.md}
                  test -f ${./.cairn/archive/2026-08-26-add-world-branch-head-protocol/tasks.md}
                  test -f ${./.cairn/archive/2026-08-26-add-world-state-diff-and-merge/tasks.md}
                  test -f ${./.cairn/archive/1970-01-01-add-world-execution-snapshot-profiles/tasks.md}
                  test -f ${./.cairn/archive/1970-01-01-adopt-world-branch-authority-policy/tasks.md}
                  test -f ${./.cairn/archive/1970-01-01-bind-world-promotion-to-effect-release/tasks.md}
                  test -f ${./.cairn/archive/2026-08-27-add-world-commit-replication-and-retention/tasks.md}
                  test -f ${./.cairn/archive/1970-01-01-add-world-commit-replay-capsules/tasks.md}
                  test -f ${./crates/molten-core/src/world_operator/mod.rs}
                  test -f ${./src/world_operator/mod.rs}
                  touch "$out"
                '';
            world-distribution-dependency-identity =
              pkgs.runCommand "molten-world-distribution-dependency-identity" { }
                ''
                  test -f ${artifactSource}/crates/artifact-binding-core/src/lib.rs
                  test -f ${choregraphSource}/crates/choregraph-history/src/refs.rs
                  test -f ${./crates/molten-core/src/dag_sync/mod.rs}
                  test -f ${./crates/molten-core/src/content_replication/mod.rs}
                  touch "$out"
                '';
            world-promotion-octet-deny-all =
              assert octetToolchainAdmitted;
              (octet-toolchain.lib.mkConsumerCheck {
                inherit system;
                src = worldPromotionOctetWorkspace;
                packages = [ "molten-world-promotion-octet" ];
                cargoExtraArgs = "--all-targets --all-features";
                cargoLock = ./checks/world-promotion-octet/Cargo.lock;
              }).overrideAttrs
                (_previous: {
                  DYLINT_RUSTFLAGS = "--deny warnings";
                });
            world-promotion-dependency-identity =
              pkgs.runCommand "molten-world-promotion-dependency-identity" { }
                ''
                  test -f ${transactionalReconciliationSource}/crates/transactional-reconciliation-core/src/lib.rs
                  test -f ${choregraphSource}/crates/choregraph-history/src/lib.rs
                  test '${transactionalReconciliationRid}' = 'rad:z4Tky6zvC8w4Y6c4YBzNxVbq5n752'
                  grep -Fq 'dee51eff9940bc53921bd8675b68c5abce8b05dd' \
                    ${./.cairn/archive/1970-01-01-bind-world-promotion-to-effect-release/proposal.md}
                  ! grep -R -F 'weft-replay' \
                    ${./Cargo.toml} \
                    ${./crates/molten-core/Cargo.toml} \
                    ${./crates/molten-core/src/world_promotion} \
                    ${./src/world_promotion}
                  touch "$out"
                '';
            world-merge-dependency-identity = pkgs.runCommand "molten-world-merge-dependency-identity" { } ''
              test -f ${schemaMigrationSource}/crates/schema-migration-core/src/lib.rs
              test -f ${choregraphSource}/crates/choregraph-history/src/refs.rs
              touch "$out"
            '';
            world-head-dependency-identity = pkgs.runCommand "molten-world-head-dependency-identity" { } ''
              test -f ${choregraphSource}/crates/choregraph-history/src/refs.rs
              test -f ${artifactSource}/crates/artifact-auth-core/src/lib.rs
              test -f ${artifactSource}/crates/artifact-auth-ed25519/src/lib.rs
              touch "$out"
            '';
            cap-std-store-authority = capStdStoreAuthorityCheck;
            cap-std-test-workspaces = capStdTestWorkspaceCheck;
            linux-ebpf-observation-boundary = linuxEbpfObservationBoundaryCheck;
            node-state-authority = nodeStateAuthorityCheck;
            test-fixture-callers = testFixtureCallersCheck;
            fastpath-loopback-release-guard = fastpathLoopbackReleaseGuardCheck;
            materialization-authority = materializationAuthorityCheck;
            wasm-component-profile = wasmComponentProfileCheck;
            wasm-component-performance-profile = wasmComponentPerformanceProfileCheck;
            fabric-execution-profile = fabricExecutionProfileCheck;
            native-system-extension-host-profile = nativeSystemExtensionHostProfileCheck;
            fabric-membership-placement-profile = fabricMembershipPlacementProfileCheck;
            fabric-cryptographic-identity-profile = fabricCryptographicIdentityProfileCheck;
            dependency-audit-scanner-fixture = dependencyAudit.fixtureCheck;
            consensus-fastpath-quint = fastpathQuint.mkConformanceCheck {
              src = sourceForConfigChecks;
              normalTests = moltenTestBinaries;
              mutantTests = fastpathMutantTests;
              inherit rustLibDir;
            };
            fabric-observability-profile = fabricObservabilityProfileCheck;
            live-reliability-profiles = liveReliabilityProfilesCheck;
            spacewasm-operator-profile = spacewasmOperatorProfileCheck;
            content-store-adapter-profile = contentStoreAdapterProfileCheck;
            world-benchmark-profile = worldBenchmarkProfileCheck;
            world-faults-profile = worldFaultsProfileCheck;
            world-state-oracle-profile = worldStateOracleProfileCheck;
            world-state-oracle-source = worldStateOracleSourceCheck;
            prolly-map-profile = prollyMapProfileCheck;
            marble-store-config = marbleStoreConfigCheck;
            protocol-oracle-profile = protocolOracleProfileCheck;
            coordination-delivery-profile = coordinationDeliveryProfileCheck;
            addressable-actor-profile = addressableActorProfileCheck;
            world-operator-profile = worldOperatorProfileCheck;
            inherited-tracey-debt = inheritedTraceyDebtCheck;
            molten-module-eval =
              let
                configureService =
                  supplied:
                  (nixpkgs.lib.nixosSystem {
                    system = system;
                    modules = [
                      self.nixosModules.molten
                      {
                        boot.isContainer = true;
                        services.molten = {
                          enable = true;
                          nodeId = "node:module-eval";
                        }
                        // supplied;
                        system.stateVersion = "24.11";
                      }
                    ];
                  }).config;
                evaluateService =
                  supplied: builtins.tryEval (configureService supplied).system.build.toplevel.drvPath;
                admittedInput = {
                  package = moltenPkg;
                  sourceTrustFile = "/run/molten/source-gate-trust.json";
                };
                admitted = evaluateService admittedInput;
                admittedUnit = (configureService admittedInput).systemd.services.molten;
                classifyUnit =
                  (configureService (
                    admittedInput
                    // {
                      uncleanRestart = "classify";
                      tickIntervalMs = 2000;
                    }
                  )).systemd.services.molten;
                zeroInterval = evaluateService (admittedInput // { tickIntervalMs = 0; });
                longInterval = evaluateService (admittedInput // { tickIntervalMs = 60001; });
                unknownRestart = evaluateService (admittedInput // { uncleanRestart = "auto"; });
                hasText = needle: script: nixpkgs.lib.hasInfix needle script.text;
                stopText = admittedUnit.serviceConfig.ExecStop.text;
                beforeWait = builtins.head (nixpkgs.lib.splitString "kill -0" stopText);
                afterWait = nixpkgs.lib.last (nixpkgs.lib.splitString "kill -0" stopText);
                missingPackage = evaluateService {
                  sourceTrustFile = "/run/molten/source-gate-trust.json";
                };
                missingTrust = evaluateService { package = moltenPkg; };
                observerInput = {
                  package = moltenPkg;
                  sourceTrustFile = "/run/molten/source-gate-trust.json";
                  linuxObservationSelection = "observer-selection.json";
                };
                observer = configureService observerInput;
                observerUnit = observer.systemd.services.molten;
                emptySelection = evaluateService (observerInput // { linuxObservationSelection = ""; });
              in
              assert admitted.success;
              assert !missingPackage.success;
              assert !missingTrust.success;
              # r[verify linux_ebpf_observability.failure]
              assert (builtins.tryEval observer.system.build.toplevel.drvPath).success;
              assert !emptySelection.success;
              assert observerUnit.wantedBy == [ ];
              assert !observerUnit.restartIfChanged;
              assert observerUnit.serviceConfig.Restart == "no";
              # r[verify molten.node.nixos_service_lifecycle]
              assert builtins.elem "nix-daemon.socket" admittedUnit.after;
              assert builtins.elem "nix-daemon.service" admittedUnit.after;
              assert !(builtins.elem "nix-daemon.service" admittedUnit.requires);
              assert hasText "--tick-interval-ms 5000" admittedUnit.serviceConfig.ExecStart;
              assert hasText "--stop-marker stop" admittedUnit.serviceConfig.ExecStart;
              assert hasText "--unclean-restart deny" admittedUnit.serviceConfig.ExecStartPre;
              assert hasText "--tick-interval-ms 2000" classifyUnit.serviceConfig.ExecStart;
              assert hasText "--unclean-restart classify" classifyUnit.serviceConfig.ExecStartPre;
              assert nixpkgs.lib.hasInfix "node stop" afterWait;
              assert !(nixpkgs.lib.hasInfix "node stop" beforeWait);
              assert !(hasText "service.lock.preserves" admittedUnit.serviceConfig.ExecStop);
              assert hasText "service.lock.preserves" classifyUnit.serviceConfig.ExecStop;
              assert !(hasText "EXIT_CODE" classifyUnit.serviceConfig.ExecStop);
              assert !zeroInterval.success;
              assert !longInterval.success;
              assert !unknownRestart.success;
              pkgs.runCommand "molten-module-eval" { } ''
                touch "$out"
              '';
            molten-coordination-module-eval = import ./nix/molten-coordination-module-eval.nix {
              inherit pkgs nixpkgs system moltenPkg;
              moltenModule = self.nixosModules.molten;
              coordinationModule = self.nixosModules.molten-coordination;
            };
            atlas-current =
              pkgs.runCommand "molten-atlas-current"
                {
                  nativeBuildInputs = [
                    pkgs.python3
                    nickelPackage
                  ];
                  src = sourceForConfigChecks;
                }
                ''
                  set -euo pipefail
                  cp -R $src source
                  chmod -R u+w source
                  cd source
                  python3 scripts/test_generate_atlas.py
                  nickel export --format json docs/atlas.ncl > "$TMPDIR/atlas.json"
                  python3 scripts/generate-atlas.py "$TMPDIR/atlas.json" --check
                  touch "$out"
                '';
            # r[impl molten.project.license_boundary.notice_revisions]
            # Selected dependency revisions are bound to their own reviewed notice rows (#27).
            license-boundary =
              pkgs.runCommand "molten-license-boundary"
                {
                  nativeBuildInputs = [ rustToolchain ];
                  src = sourceForConfigChecks;
                }
                ''
                  set -euo pipefail
                  cd "$src"
                  rustc --edition=2024 tools/check-license-boundary.rs -o "$TMPDIR/check-license-boundary"
                  "$TMPDIR/check-license-boundary" .
                  touch "$out"
                '';
            # r[impl molten.project.real_module_encapsulation]
            # Rust embeds (`include_str!`/`include_bytes!`) never read governing docs; data lives under config/.
            docs-embed-hygiene =
              pkgs.runCommand "molten-docs-embed-hygiene"
                {
                  nativeBuildInputs = [ pkgs.python3 ];
                  src = sourceForConfigChecks;
                }
                ''
                  set -euo pipefail
                  cd "$src"
                  python3 scripts/test_check_docs_embeds.py
                  python3 scripts/check-docs-embeds.py --root .
                  touch "$out"
                '';
            # r[impl molten.project.unified_governance_pins_and_defect_tracking]
            # One reviewed revision each for Cairn, Octet and ChaosControl across flake.nix, flake.lock, Cargo.toml and
            # Cargo.lock; no placeholder Cairn policy hash or `.stale-bak` file. Every policy-export digest and the
            # Valence integrity receipt hash in the vendored policy must hash the bytes of the pinned Cairn revision.
            governance-pins =
              pkgs.runCommand "molten-governance-pins"
                {
                  nativeBuildInputs = [
                    pkgs.python3
                    pkgs.jq
                    pkgs.b3sum
                  ];
                  src = sourceForConfigChecks;
                }
                ''
                  set -euo pipefail
                  cd "$src"
                  python3 scripts/test_check_governance_pins.py
                  python3 scripts/check-governance-pins.py --root .
                  jq -r '.authenticated_evidence_policy
                    | (.policy_exports[] | "\(.path) \(.digest_blake3)"),
                      "\(.accepted_valence_integrity_receipt_path) \(.accepted_valence_integrity_receipt_hash)"' \
                    cairn-policy/generated/cairn-policy.json > "$TMPDIR/bound-digests"
                  test "$(wc -l < "$TMPDIR/bound-digests")" -eq 3
                  while read -r path digest; do
                    observed="$(b3sum --no-names "${cairn-validator}/$path")"
                    if [ "$observed" != "$digest" ]; then
                      echo "$path: policy digest $digest does not hash the pinned Cairn bytes ($observed)" >&2
                      exit 1
                    fi
                  done < "$TMPDIR/bound-digests"
                  touch "$out"
                '';
            # r[impl molten.project.documentation_links.local_targets]
            # Local links and anchors in the public entry pages and docs/ resolve (#29).
            doc-links =
              pkgs.runCommand "molten-doc-links"
                {
                  nativeBuildInputs = [ pkgs.python3 ];
                  src = sourceForConfigChecks;
                }
                ''
                  set -euo pipefail
                  cd "$src"
                  python3 scripts/test_check_doc_links.py
                  python3 scripts/test_readme_quickstart.py
                  python3 scripts/check-doc-links.py --root .
                  touch "$out"
                '';
            # r[impl molten.project.documentation_links.quickstart_commands]
            # The README first-workflow commands run with the packaged binary (#29).
            readme-quickstart =
              pkgs.runCommand "molten-readme-quickstart"
                {
                  nativeBuildInputs = [ pkgs.python3 ];
                  src = sourceForConfigChecks;
                }
                ''
                  set -euo pipefail
                  cd "$src"
                  python3 scripts/readme-quickstart.py --molten ${moltenPkg}/bin/molten --readme README.md
                  touch "$out"
                '';
            # Every Molten-owned crate derivation carries the release overflow option (docs/development.md).
            release-overflow-checks =
              let
                missing = builtins.filter (
                  name:
                  !(builtins.elem "overflow-checks=on" (ws.workspaceMembers.${name}.build.extraRustcOpts or [ ]))
                ) moltenOwnedCrates;
              in
              pkgs.runCommand "molten-release-overflow-checks" { } (
                if missing == [ ] then
                  ''touch "$out"''
                else
                  ''
                    echo "release overflow checks missing for: ${builtins.concatStringsSep " " missing}" >&2
                    exit 1
                  ''
              );
            # r[impl molten.project.evidence_publication.host_material]
            # Host paths, host names and private addresses stay out of new published evidence (#52).
            evidence-publication =
              pkgs.runCommand "molten-evidence-publication"
                {
                  nativeBuildInputs = [
                    pkgs.b3sum
                    pkgs.python3
                  ];
                  src = sourceForConfigChecks;
                }
                ''
                  set -euo pipefail
                  cd "$src"
                  python3 scripts/test_evidence_publication_guard.py
                  python3 scripts/evidence-publication-guard.py --all
                  touch "$out"
                '';
            # r[impl molten.project.evidence_publication.archive_dates]
            # Only the recorded historical archives may carry Cairn's 1970-01-01 fallback date (#52).
            epoch-archive-dates =
              pkgs.runCommand "molten-epoch-archive-dates"
                {
                  src = sourceForConfigChecks;
                }
                ''
                  set -euo pipefail
                  cd "$src"
                  grep -v '^#' tools/repository-hygiene/epoch-archives.txt > "$TMPDIR/recorded"
                  LC_ALL=C sort -uc "$TMPDIR/recorded"
                  find .cairn/archive -mindepth 1 -maxdepth 1 -name '1970-01-01-*' -printf '%f\n' \
                    | LC_ALL=C sort > "$TMPDIR/present"
                  LC_ALL=C comm -23 "$TMPDIR/present" "$TMPDIR/recorded" > "$TMPDIR/unexpected"
                  LC_ALL=C comm -13 "$TMPDIR/present" "$TMPDIR/recorded" > "$TMPDIR/missing"
                  if [ -s "$TMPDIR/unexpected" ] || [ -s "$TMPDIR/missing" ]; then
                    sed 's|^|epoch-dated archive not in the historical set (archive with CAIRN_ARCHIVE_DATE): |' \
                      "$TMPDIR/unexpected" >&2
                    sed 's|^|recorded historical archive is missing (archives are preserved): |' "$TMPDIR/missing" >&2
                    exit 1
                  fi
                  touch "$out"
                '';
            release-dependency-profile = releaseDependencyProfileCheck;
            # Generated plans must carry the metadata-free `pkgs.fetchgit` identity for every git source.
            git-source-hash-binding =
              pkgs.runCommand "molten-git-source-hash-binding"
                {
                  nativeBuildInputs = [
                    pkgs.bash
                    pkgs.gawk
                    pkgs.jq
                  ];
                  src = sourceForConfigChecks;
                }
                ''
                  set -euo pipefail
                  MOLTEN_ROOT="$src" bash "$src/scripts/git-source-hashes.sh" --check
                  touch "$out"
                '';
            release-profile-validation = releaseProfileValidationCheck;
            release-candidate-binding = releaseCandidateBindingCheck;
            release-pilot-manifest = releasePilotManifestCheck;

            # r[verify molten.artifact_auth_adoption.source]
            # r[verify molten.artifact_auth_adoption.radicle_transport]
            # r[verify molten.artifact_auth_adoption.radicle_agreement]
            # r[verify molten.artifact_auth_adoption.radicle_behavior]
            # r[verify molten.artifact_auth_adoption.radicle_fallback]
            # r[verify molten.artifact_auth_adoption.radicle_evidence]
            artifact-auth-radicle-cutover =
              pkgs.runCommand "molten-artifact-auth-radicle-cutover"
                {
                  nativeBuildInputs = [
                    pkgs.b3sum
                    pkgs.jq
                    pkgs.nickel
                    pkgs.ripgrep
                  ];
                  src = ./.;
                }
                ''
                  set -euo pipefail
                  cd "$src"

                  nickel typecheck evidence/radicle/artifact-auth-cutover-v1.ncl
                  nickel typecheck lib/artifact-auth-cutover-receipt.ncl
                  nickel export --format json tests/artifact-auth-cutover.ncl > "$TMPDIR/tests.json"
                  grep -Fq '"tests": true' "$TMPDIR/tests.json"

                  nickel export --format json evidence/radicle/artifact-auth-cutover-v1.ncl > "$TMPDIR/cutover.json"
                  jq --sort-keys . "$TMPDIR/cutover.json" > "$TMPDIR/cutover.normalized.json"
                  jq --sort-keys . evidence/radicle/artifact-auth-cutover-v1.json > "$TMPDIR/evidence.normalized.json"
                  diff --unified "$TMPDIR/cutover.normalized.json" "$TMPDIR/evidence.normalized.json"

                  receipt_hash="$(b3sum evidence/radicle/artifact-auth-cutover-v1.json | cut -d ' ' -f 1)"
                  expected_receipt_hash="$(tr -d '\n' < evidence/radicle/artifact-auth-cutover-v1.blake3)"
                  test "$receipt_hash" = "$expected_receipt_hash"

                  nickel typecheck evidence/source/artifact-workspace-migration-v1.ncl
                  nickel typecheck lib/artifact-source-migration-receipt.ncl
                  nickel export --format json tests/artifact-source-migration.ncl > "$TMPDIR/migration-tests.json"
                  grep -Fq '"tests": true' "$TMPDIR/migration-tests.json"
                  nickel export --format json evidence/source/artifact-workspace-migration-v1.ncl > "$TMPDIR/migration.json"
                  jq --sort-keys . "$TMPDIR/migration.json" > "$TMPDIR/migration.normalized.json"
                  jq --sort-keys . evidence/source/artifact-workspace-migration-v1.json > "$TMPDIR/migration-evidence.normalized.json"
                  diff --unified "$TMPDIR/migration.normalized.json" "$TMPDIR/migration-evidence.normalized.json"
                  migration_hash="$(b3sum evidence/source/artifact-workspace-migration-v1.json | cut -d ' ' -f 1)"
                  expected_migration_hash="$(tr -d '\n' < evidence/source/artifact-workspace-migration-v1.blake3)"
                  test "$migration_hash" = "$expected_migration_hash"

                  source_url='https://github.com/OnixResearch/onix-artifact.git'
                  source_rev='5f3962d7471d1547e044f57daeda72f56621fd52'
                  source_nar_hash='sha256-Xr7ocFkPN15XYb6NA4bv3I9Q42NvoSYtXWfsrj7I3WY='
                  jq -e \
                    --arg url "$source_url" \
                    --arg rev "$source_rev" \
                    --arg nar_hash "$source_nar_hash" \
                    '.nodes["artifact-src"] as $source
                     | $source.locked.url == $url
                     and $source.original.url == $url
                     and $source.locked.rev == $rev
                     and $source.original.rev == $rev
                     and $source.locked.narHash == $nar_hash' \
                    flake.lock >/dev/null

                  nickel export --format json config/release-dependencies/profile.ncl > "$TMPDIR/release-profile.json"
                  expected_profile_rows=3
                  test "$(jq --arg url "$source_url" --arg rev "$source_rev" \
                    '[.dependencies[] | select(.package_name == "artifact-auth-core" or .package_name == "artifact-auth-ed25519" or .package_name == "artifact-binding-core") | select(.source_coordinate == $url and .immutable_revision == $rev and .nix_input == "artifact-src" and .transport_policy == "https")] | length' \
                    "$TMPDIR/release-profile.json")" = "$expected_profile_rows"

                  expected_default_packages=3
                  expected_release_packages=2
                  for plan_binding in \
                    "build-plan.json:$expected_default_packages" \
                    "release-policy-build-plan.json:$expected_release_packages"; do
                    plan="''${plan_binding%%:*}"
                    expected_count="''${plan_binding#*:}"
                    actual_count="$(jq --arg url "$source_url" --arg rev "$source_rev" \
                      '[.crates[] | select((.crateName == "artifact-auth-core" or .crateName == "artifact-auth-ed25519" or .crateName == "artifact-binding-core") and .source.url == $url and .source.rev == $rev)] | length' \
                      "$plan")"
                    test "$actual_count" = "$expected_count"
                  done

                  radicle_host='git.onix.computer'
                  radicle_rid='z4JGYYW7WsesXUq7MXVdx16Fawu2f'
                  github_host='github.com'
                  for forbidden_source in \
                    "$radicle_host/$radicle_rid" \
                    "$github_host/OnixResearch/artifact-auth"; do
                    if rg -F "$forbidden_source" \
                      Cargo.toml crates/molten-core/Cargo.toml Cargo.lock \
                      flake.nix flake.lock config/release-dependencies/profile.ncl; then
                      echo "executable predecessor source remains: $forbidden_source" >&2
                      exit 1
                    fi
                    for plan in build-plan.json release-policy-build-plan.json; do
                      if jq -e --arg forbidden "$forbidden_source" \
                        '[.crates | to_entries[] | select((.key | contains($forbidden)) or ((.value.source.url // "") | contains($forbidden)))] | length > 0' \
                        "$plan" >/dev/null; then
                        echo "generated plan retains predecessor source: $plan" >&2
                        exit 1
                      fi
                    done
                  done

                  touch "$out"
                '';

            # r[impl molten.evidence_gates.flake_checks_canonical_non_circular]
            # Drift over Aspen's real spec tree: two independent executions must agree, and a mutated
            # copy of a real spec must be reported as drift. No output is copied onto another.
            deterministic-drift-gate =
              pkgs.runCommand "molten-deterministic-drift-gate"
                {
                  nativeBuildInputs = [
                    moltenPkg
                    pkgs.bash
                  ];
                  src = sourceForConfigChecks;
                }
                ''
                  set -euo pipefail
                  mkdir -p "$out"
                  cp -R $src source
                  chmod -R u+w source
                  repo="$PWD/source"
                  # The real tree lacks coverage inputs, so the manifest denies; drift compares the
                  # canonical manifests themselves, which both executions must still produce.
                  scan='molten test traceability scan --root "$1" --out "$2/traceability.preserves" > /dev/null 2>&1 || true; test -s "$2/traceability.preserves"'
                  molten test drift rerun \
                    --workflow requirement-traceability \
                    --left-root "$TMPDIR/left" \
                    --right-root "$TMPDIR/right" \
                    --command bash \
                    --arg=-c --arg "$scan" --arg scan --arg "$repo" --arg '{root}' \
                    --artifact traceability.preserves \
                    --out "$out/drift-pass.preserves"
                  cp "$TMPDIR/left/traceability.preserves" "$out/real-tree-traceability.preserves"

                  # Negative: an independent execution over a mutated real spec must drift.
                  {
                    printf '\n### Requirement: Drift probe\n'
                    printf '%s\n' 'r[molten.testing.drift_gate.mutation_probe] Aspen MUST report this mutation as drift.'
                  } >> "$repo/.cairn/specs/testing-harness/spec.md"
                  mkdir -p "$TMPDIR/mutated"
                  bash -c "$scan" scan "$repo" "$TMPDIR/mutated"
                  if molten test drift compare \
                    --workflow requirement-traceability \
                    --left "$TMPDIR/left/traceability.preserves" \
                    --right "$TMPDIR/mutated/traceability.preserves" \
                    --out "$out/drift-deny.preserves" 2> "$out/drift-deny.err"; then
                    echo "mutated real spec tree unexpectedly reported no drift" >&2
                    exit 1
                  fi
                  test -s "$out/drift-deny.preserves"
                '';

            # r[impl molten.evidence_gates.flake_checks_canonical_non_circular]
            # Traceability over accepted requirements of Aspen's real spec tree, backed by
            # verification-run receipts from executions in this check: actual unit tests for the
            # positive side and actual `molten` denials of synthetic VM inputs for the negative side.
            requirement-traceability-gate =
              pkgs.runCommand "molten-requirement-traceability-gate"
                {
                  nativeBuildInputs = [
                    moltenPkg
                    pkgs.b3sum
                    pkgs.gnugrep
                  ];
                  src = sourceForConfigChecks;
                  testBinaries = moltenTestBinaries;
                }
                ''
                  set -euo pipefail
                  export LD_LIBRARY_PATH=${pkgs.lib.escapeShellArg rustLibDir}
                  mkdir -p "$out" runs
                  cp -R $src source
                  chmod -R u+w source
                  boundary=molten.testing.vm_shard_scope.synthetic_metadata_boundary
                  aggregate=molten.testing.vm_shard_scope.aggregate_scope_denial
                  file_ref() { printf 'blake3:%s\n' "$(b3sum --no-names "$1")"; }
                  receipt() {
                    requirement=$1; kind=$2; target=$3; status=$4; log=$5; artifact=$6; name=$7; shift 7
                    molten test traceability verification-run --requirement "$requirement" \
                      --coverage-kind "$kind" --target "$target" --profile-ref "$(file_ref "$artifact")" \
                      --exit-status "$status" --stdout-ref "$(file_ref "$log")" --stderr-ref "$(file_ref "$log")" \
                      --artifact-ref "$(file_ref "$artifact")" "$@" --out "runs/$name.preserves"
                  }
                  unit_test() {
                    test_name=$1; name=$2; requirement=$3; target=$4
                    selected=
                    count=0
                    for binary in "$testBinaries"/tests/*; do
                      test -f "$binary" && test -x "$binary" || continue
                      if "$binary" --list --exact "$test_name" > "$TMPDIR/test-list" 2>/dev/null \
                        && grep -Fxq "$test_name: test" "$TMPDIR/test-list"; then
                        selected="$binary"
                        count=$((count + 1))
                      fi
                    done
                    test "$count" -eq 1
                    status=0
                    # Octet metadata fixtures read the workspace manifest, so run from the source root.
                    (cd source && "$selected" --exact "$test_name") > "runs/$name.log" 2>&1 || status=$?
                    if [ "$status" -ne 0 ]; then cat "runs/$name.log" >&2; fi
                    receipt "$requirement" positive "$target" "$status" "runs/$name.log" "$selected" "$name" \
                      --argv "$test_name"
                  }
                  unit_test machine::tests::vm_shard_run_derives_pass_from_observed_node_receipts boundary-positive \
                    "$boundary" src/nixos/shardtests.rs
                  unit_test machine::tests::vm_aggregate_admits_only_derived_shards aggregate-positive \
                    "$aggregate" src/nixos/shardaggtests.rs

                  # Negative executions: the real CLI must deny synthetic, unobserved VM inputs.
                  vm=runs/vm
                  mkdir -p "$vm"
                  for kind in identity startup health control-loop heartbeat; do
                    printf '<vm-synthetic "%s">\n' "$kind" > "$vm/$kind.preserves"
                  done
                  printf 'synthetic\n' > "$vm/run.txt"
                  molten test nixos-vm topology --node node_a --package-ref store:synthetic \
                    --package-path /nix/store/synthetic --caveat 'synthetic negative input' \
                    --out "$vm/topology.preserves"
                  molten test nixos-vm node-evidence --node node_a --state-root /var/lib/molten \
                    --startup "$vm/startup.preserves" --health "$vm/health.preserves" \
                    --control-loop "$vm/control-loop.preserves" --heartbeat "$vm/heartbeat.preserves" \
                    --log "$vm/run.txt" --out "$vm/node-evidence.preserves"
                  molten test nixos-vm run-receipt --topology "$vm/topology.preserves" \
                    --node-evidence "$vm/node-evidence.preserves" --scenario synthetic \
                    --child-ref "$(file_ref "$vm/run.txt")" --log "$vm/run.txt" \
                    --caveat 'synthetic negative input' --out "$vm/test-run.preserves"
                  status=0
                  molten test nixos-vm shard-run --shard-id nixos-vm-synthetic --topology "$vm/topology.preserves" \
                    --node-evidence "$vm/node-evidence.preserves" --test-run "$vm/test-run.preserves" \
                    --log "$vm/run.txt" --caveat 'synthetic negative input' --out "$vm/shard.preserves" \
                    > runs/boundary-negative.log 2>&1 || status=$?
                  receipt "$boundary" negative src/nixos/vm/parts/validation/p008/body.rs "$status" runs/boundary-negative.log \
                    "$vm/shard.preserves" boundary-negative --argv shard-run
                  status=0
                  molten test nixos-vm aggregate --topology-ref "$(file_ref "$vm/topology.preserves")" \
                    --package-ref store:synthetic --manifest-ref "$(file_ref "$vm/run.txt")" \
                    --required-shard-id nixos-vm-synthetic --shard "$vm/shard.preserves" \
                    --caveat 'synthetic negative input' --out "$vm/aggregate.preserves" \
                    > runs/aggregate-negative.log 2>&1 || status=$?
                  receipt "$aggregate" negative src/nixos/vm/parts/validation/p009/body.rs "$status" runs/aggregate-negative.log \
                    "$vm/aggregate.preserves" aggregate-negative --argv aggregate

                  molten test traceability scan --root source --requirement "$boundary" --requirement "$aggregate" \
                    --receipt runs/boundary-positive.preserves --receipt runs/boundary-negative.preserves \
                    --receipt runs/aggregate-positive.preserves --receipt runs/aggregate-negative.preserves \
                    --require-receipt-backed --out "$out/traceability-pass.preserves"

                  # Missing negative evidence for a real requirement must deny.
                  if molten test traceability scan --root source --requirement "$boundary" \
                    --receipt runs/boundary-positive.preserves --require-receipt-backed \
                    --out "$out/traceability-deny.preserves" 2> "$out/traceability-deny.err"; then
                    echo "real requirement without negative evidence unexpectedly passed" >&2
                    exit 1
                  fi
                  # A requirement absent from the real tree cannot be selected.
                  if molten test traceability scan --root source --requirement molten.testing.absent_probe \
                    2> "$out/traceability-absent.err"; then
                    echo "absent requirement unexpectedly scanned" >&2
                    exit 1
                  fi
                  cp -R runs "$out/runs"
                '';

            # r[impl molten.authority.nominal_references.octet]
            # r[verify molten.authority.nominal_references.inventory.complete]
            nominal-reference-domains =
              let
                provider = octet-toolchain.packages.${system};
                toolchain = pkgs.rust-bin.fromRustupToolchainFile "${octet-toolchain}/rust-toolchain.toml";
              in
              pkgs.runCommand "molten-nominal-reference-domains"
                {
                  nativeBuildInputs = [
                    toolchain
                    pkgs.jq
                    pkgs.nickel
                    pkgs.python3
                    pkgs.diffutils
                  ];
                  src = sourceForConfigChecks;
                }
                ''
                  set -euo pipefail
                  mkdir -p "$out" "$PWD/home" "$PWD/library"
                  export HOME="$PWD/home"
                  profile=config/nominal-reference-domains.ncl
                  core=crates/molten-core/src/nominal.rs
                  compatibility=src/authority/nominal.rs

                  # r[impl molten.authority.nominal_references.octet.catalog]
                  # r[verify molten.authority.nominal_references.octet.catalog]
                  nickel typecheck "$src/$profile"
                  nickel export --format json "$src/$profile" > "$out/profile.json"
                  jq '[.domains[].catalog] | sort_by(.domain_id)' "$out/profile.json" > "$out/consumer-catalog.json"
                  jq --arg core "$core" --arg compatibility "$compatibility" '
                    [.domains[] | select(.domain_id | startswith("molten.nominal-reference."))
                      | .core_scopes = [.core_scopes[] | select(. == $core)]
                      | .compatibility_scopes = [.compatibility_scopes[] | select(. == $compatibility)]]
                    | sort_by(.domain_id)
                  ' ${octet-toolchain}/standards/nominal-domains/generated/catalog.json > "$out/provider-catalog.json"
                  diff -u "$out/consumer-catalog.json" "$out/provider-catalog.json"

                  for fixture in positive raw-field raw-alias; do
                    mkdir -p "$fixture/crates/molten-core/src/parts"
                    cp "$src/$core" "$fixture/$core"
                    cp -R "$src/crates/molten-core/src/parts/nominal" "$fixture/crates/molten-core/src/parts/nominal"
                    cp "$src/dylint.toml" "$fixture/dylint.toml"
                    chmod -R u+w "$fixture"
                    printf '%s\n' '[package]' 'name = "molten-nominal-check"' \
                      'version = "0.0.0"' 'edition = "2024"' '[lib]' \
                      'path = "crates/molten-core/src/nominal.rs"' '[workspace]' \
                      '[workspace.metadata.octet]' 'default_scope = ["-p", "molten-nominal-check"]' \
                      'cargo_check_args = ["--lib", "--offline"]' > "$fixture/Cargo.toml"
                    (
                      cd "$fixture"
                      export CARGO_HOME="$PWD/.cargo-home"
                      cargo generate-lockfile --offline
                    )
                  done

                  # Mutate existing fields and the real local macro, never shadow fixtures.
                  # r[impl molten.authority.nominal_references.octet.alias]
                  python3 - <<'PY'
                  from pathlib import Path

                  def replace_once(text, before, after):
                      if text.count(before) != 1:
                          raise SystemExit(f"nominal mutation anchor is not unique: {before}")
                      return text.replace(before, after, 1)

                  field = Path("raw-field/crates/molten-core/src/nominal.rs")
                  field.write_text(replace_once(field.read_text(), "pub holder: PrincipalRef,", "pub holder: String,"))
                  alias = Path("raw-alias/crates/molten-core/src/nominal.rs")
                  text = replace_once(alias.read_text(), "macro_rules! domains {", """macro_rules! domains {
                      (@alias PrincipalRef, $family:ident, $marker:ident) => { String };
                      (@alias $alias:ident, $family:ident, $marker:ident) => { $family<$marker> };""")
                  text = replace_once(text, "pub type $alias = $family<$marker>;",
                                      "pub type $alias = domains!(@alias $alias, $family, $marker);")
                  text = replace_once(text, "AdmittedReference::Principal(PrincipalRef::new(value)?)",
                                      "AdmittedReference::Principal(String::from(value))")
                  alias.write_text(text)
                  PY

                  # r[verify molten.authority.nominal_references.octet.validation]
                  # r[impl molten.authority.nominal_references.octet.guard]
                  # r[verify molten.authority.nominal_references.octet.guard]
                  # r[verify molten.authority.nominal_references.octet.alias]
                  for fixture in positive raw-field raw-alias; do
                    if [ "$fixture" != positive ]; then
                      mkdir -p "$out/$fixture-plain"
                      rustc --edition=2024 --crate-type=lib --crate-name nominal_check \
                        "$fixture/$core" --out-dir "$out/$fixture-plain"
                    fi
                    if (
                      cd "$fixture"
                      export CARGO_HOME="$PWD/.cargo-home" CARGO_TARGET_DIR="$PWD/target"
                      unset RUSTC_WRAPPER RUSTC_WORKSPACE_WRAPPER DYLINT_LIBS
                      ${provider.cargo-octet}/bin/cargo-octet check --output-format json \
                        --artifact-dir "$out/$fixture" -- --lib --offline
                    ) > "$out/$fixture.stdout" 2> "$out/$fixture.stderr"; then
                      status=0
                    else
                      status=$?
                    fi
                    if [ "$fixture" = positive ]; then
                      test "$status" = 0
                      jq -e '.status == "clean" and .total_findings == 0' "$out/$fixture/status.json"
                    else
                      test "$status" != 0
                      lint=raw_domain_value
                      if [ "$fixture" = raw-alias ]; then lint=primitive_domain_alias; fi
                      jq -e -s --arg lint "$lint" --arg core "$core" 'any(.[];
                        .lint == $lint and .severity == "error" and .file == $core)' \
                        "$out/$fixture/results.jsonl"
                    fi
                  done
                '';

            # r[impl molten.modularity.fabric_boundary.enforcement.adapter_trait]
            # r[impl molten.modularity.fabric_boundary.enforcement.raw_error]
            # r[impl molten.modularity.fabric_boundary.enforcement.construction]
            # r[verify molten.modularity.fabric_boundary.core]
            fabric-port-boundaries =
              pkgs.runCommand "molten-fabric-port-boundaries"
                {
                  nativeBuildInputs = [ pkgs.ripgrep ];
                  src = sourceForConfigChecks;
                }
                ''
                  set -euo pipefail
                  cd "$src"
                  adapters=(
                    src/fabric_membership/adapters.rs
                    src/fabric_time/adapters.rs
                    src/fabric_time/parts/adapters
                    src/fabric_transport/adapters.rs
                    src/fabric_transport/parts/adapters
                    src/fabric_durability/adapters.rs
                    src/fabric_durability/parts/adapters
                  )
                  ports=(
                    src/fabric_membership/ports.rs
                    src/fabric_time/ports.rs
                    src/fabric_transport/ports.rs
                    src/fabric_durability/ports.rs
                  )

                  if rg -n 'pub trait ' "''${adapters[@]}"; then
                    echo "maintained adapter module owns an application port" >&2
                    exit 1
                  fi
                  if rg -n 'Result<[^>]*, *String>' "''${ports[@]}"; then
                    echo "maintained fabric port returns a raw string failure" >&2
                    exit 1
                  fi
                  if rg -n --glob '!**/tests.rs' --glob '!**/*_tests.rs' --glob '!**/tests/**' 'std::fs::|std::env::|std::process::|SystemTime::now|Instant::now|std::thread::sleep|iroh::Endpoint|redb::Database' crates/molten-core/src; then
                    echo "pure fabric core contains a host effect" >&2
                    exit 1
                  fi
                  if rg -n --glob '!**/tests.rs' --glob '!**/*_tests.rs' --glob '!**/tests/**' 'LiveClockAdapter::new|OperatingSystemEntropySource::default|IrohTransportAdapter::new|RedbDurableStateAdapter::' crates/molten-core/src; then
                    echo "pure fabric core constructs a concrete adapter" >&2
                    exit 1
                  fi
                  touch "$out"
                '';

            consensus-fastpath-model-profile =
              pkgs.runCommand "molten-consensus-fastpath-model-profile"
                {
                  nativeBuildInputs = [
                    pkgs.nickel
                    pkgs.jq
                    pkgs.ripgrep
                  ];
                  src = sourceForConfigChecks;
                }
                ''
                  set -euo pipefail
                  cd "$src"
                  profile=config/consensus-fastpath/profile.ncl
                  negative_production=config/consensus-fastpath/negative-production.ncl
                  negative_reference=config/consensus-fastpath/negative-reference.ncl
                  expected_profiles=2
                  expected_three_replicas=3
                  expected_five_replicas=5

                  nickel typecheck "$profile"
                  nickel export --format json "$profile" > "$TMPDIR/profile.json"
                  test "$(jq 'length' "$TMPDIR/profile.json")" = "$expected_profiles"
                  jq -e '.three_replica.claim_profile == "pure-model-only"' "$TMPDIR/profile.json"
                  jq -e \
                    --argjson three "$expected_three_replicas" \
                    --argjson five "$expected_five_replicas" \
                    '.three_replica.node_count == $three and .five_replica.node_count == $five' \
                    "$TMPDIR/profile.json"

                  for fixture in "$negative_production" "$negative_reference"; do
                    if nickel export --format json "$fixture" > "$TMPDIR/negative.json" 2> "$TMPDIR/negative.stderr"; then
                      echo "negative fast-path profile unexpectedly passed: $fixture" >&2
                      exit 1
                    fi
                  done

                  # Acceleration descriptors stay default-off and model/simulation-scoped, each over
                  # the live base its voter count runs; service profiles select them from a group
                  # manifest and bind the same replica. Every negative case must fail while the
                  # unmodified control descriptors and service profiles pass.
                  # r[verify molten.consensus.fast_path_acceleration.profile]
                  # r[verify molten.consensus.fast_path_acceleration.compatibility]
                  acceleration=config/consensus-fastpath/acceleration-profile.ncl
                  negative_acceleration=config/consensus-fastpath/negative-acceleration.ncl
                  expected_negative_acceleration_cases=29
                  nickel typecheck "$acceleration"
                  nickel export --format json "$acceleration" > "$TMPDIR/acceleration.json"
                  jq -e '[.three_replica, .five_replica] | all(
                    .enablement == "disabled"
                    and .claim_profile == "experimental-default-off"
                    and (.environment.selection == "pure-model" or .environment.selection == "deterministic-simulation")
                  )' "$TMPDIR/acceleration.json"
                  jq -e '.three_replica.base.implementation_profile == "live-raft-static-v1"
                    and .five_replica.base.implementation_profile == "live-raft-static-5-v1"' "$TMPDIR/acceleration.json"
                  jq -e '.selection.selection_source == "group-manifest"' "$TMPDIR/acceleration.json"
                  jq -e '[.three_replica_service, .five_replica_service] | all(
                    .selection.selection_source == "group-manifest"
                    and .replica.membership == "static"
                    and .replica.implementation_profile == .descriptor.base.implementation_profile
                    and .descriptor.enablement == "disabled"
                  )' "$TMPDIR/acceleration.json"
                  nickel export --format json "$negative_acceleration" --field control > "$TMPDIR/control.json"
                  printf 'std.record.fields (import "%s/%s")\n' "$PWD" "$negative_acceleration" > "$TMPDIR/cases.ncl"
                  nickel export --format json "$TMPDIR/cases.ncl" | jq -r '.[] | select(. != "control")' > "$TMPDIR/cases.txt"
                  test "$(wc -l < "$TMPDIR/cases.txt")" = "$expected_negative_acceleration_cases"
                  while read -r case; do
                    if nickel export --format json "$negative_acceleration" --field "$case" > "$TMPDIR/negative.json" 2> "$TMPDIR/negative.stderr"; then
                      echo "negative acceleration descriptor unexpectedly passed: $case" >&2
                      exit 1
                    fi
                  done < "$TMPDIR/cases.txt"

                  # Routing profiles are typed, default-free and default-off: the only routing
                  # default is original-only, every descriptor references it, every adaptive
                  # profile is disabled, and every negative routing case fails while both
                  # unmodified controls pass.
                  # r[verify molten.consensus.fast_path_acceleration.adaptive_policy]
                  routing=config/consensus-fastpath/routing-profile.ncl
                  negative_routing=config/consensus-fastpath/routing-negative.ncl
                  expected_negative_routing_cases=38
                  nickel typecheck "$routing"
                  nickel export --format json "$routing" > "$TMPDIR/routing.json"
                  jq -e '.original_only.identity.routing_id == "original-only-routing-v1"
                    and .original_only.mode == "original-only"
                    and (.original_only | has("adaptive") | not)' "$TMPDIR/routing.json"
                  jq -e '[.[] | select(.mode == "adaptive")] | all(.enablement == "disabled")' "$TMPDIR/routing.json"
                  jq -e '[.[] | .claim_profile] | all(. == "experimental-default-off")' "$TMPDIR/routing.json"
                  jq -e '[.three_replica, .five_replica] | all(.routing_profile_ref == "original-only-routing-v1")' \
                    "$TMPDIR/acceleration.json"
                  for control in control original_only_control; do
                    nickel export --format json "$negative_routing" --field "$control" > "$TMPDIR/routing-control.json"
                  done
                  printf 'std.record.fields (import "%s/%s")\n' "$PWD" "$negative_routing" > "$TMPDIR/routing-cases.ncl"
                  nickel export --format json "$TMPDIR/routing-cases.ncl" \
                    | jq -r '.[] | select(. != "control" and . != "original_only_control")' > "$TMPDIR/routing-cases.txt"
                  test "$(wc -l < "$TMPDIR/routing-cases.txt")" = "$expected_negative_routing_cases"
                  while read -r case; do
                    if nickel export --format json "$negative_routing" --field "$case" > "$TMPDIR/negative.json" 2> "$TMPDIR/negative.stderr"; then
                      echo "negative routing profile unexpectedly passed: $case" >&2
                      exit 1
                    fi
                  done < "$TMPDIR/routing-cases.txt"

                  # Benchmark profiles are loopback, environment-unbound non-claims whose thresholds
                  # stay unaccepted (H1, H3). The Rust harness mirror (fastpath/bench/profile.rs)
                  # uses exactly these workloads, and every negative benchmark case fails while both
                  # unmodified controls pass.
                  # r[verify molten.consensus.fast_path_acceleration.production_admission]
                  # r[verify molten.consensus.fast_path_acceleration.nonclaims]
                  benchmark=config/consensus-fastpath/benchmark-profile.ncl
                  negative_benchmark=config/consensus-fastpath/benchmark-negative.ncl
                  expected_negative_benchmark_cases=40
                  nickel typecheck "$benchmark"
                  nickel export --format json "$benchmark" > "$TMPDIR/benchmark.json"
                  jq -e '[.[]] | length == 1 and all(
                    .environment.kind == "loopback"
                    and .environment.binding == "unbound"
                    and .environment.environment_ref == "loopback-experimental-v1"
                    and .claim == "non-claim"
                    and .thresholds.status == "unaccepted"
                    and .replica_count == 3
                    and .fault_schedule == "minority-partition"
                    and .arms.adaptive.tick_micros == 1000
                  )' "$TMPDIR/benchmark.json"
                  jq -e '.loopback_smoke.workload == {"latency_operations": 4, "batch_operations": 4, "hot_key_every": 2}
                    and .loopback_smoke.warmup_operations == 1
                    and .loopback_smoke.duration.max_arm_seconds == 120' "$TMPDIR/benchmark.json"
                  jq -e '.adaptive_loopback.identity.routing_id == "adaptive-loopback-routing-v1"' "$TMPDIR/routing.json"
                  nickel export --format json "$negative_benchmark" --field control > "$TMPDIR/benchmark-control.json"
                  printf 'std.record.fields (import "%s/%s")\n' "$PWD" "$negative_benchmark" > "$TMPDIR/benchmark-cases.ncl"
                  nickel export --format json "$TMPDIR/benchmark-cases.ncl" \
                    | jq -r '.[] | select(. != "control")' > "$TMPDIR/benchmark-cases.txt"
                  test "$(wc -l < "$TMPDIR/benchmark-cases.txt")" = "$expected_negative_benchmark_cases"
                  while read -r case; do
                    if nickel export --format json "$negative_benchmark" --field "$case" > "$TMPDIR/negative.json" 2> "$TMPDIR/negative.stderr"; then
                      echo "negative benchmark profile unexpectedly passed: $case" >&2
                      exit 1
                    fi
                  done < "$TMPDIR/benchmark-cases.txt"

                  # The pure core reads no ambient time, files, or environment at all; the live shell
                  # takes its clock as an injected `fn() -> Instant` port, so outside its test-only
                  # `tests/` and `bench/` modules it never calls `Instant::now` or reads the system
                  # clock, files, or environment either.
                  shell_ambient='flux_profiler|enable_profiler|std::fs|std::env|Instant::now|SystemTime'
                  shell_guard() { rg -n -g '!**/tests/**' -g '!**/bench/**' "$shell_ambient" "$1"; }
                  if rg -n 'flux_profiler|enable_profiler|std::fs|std::env|std::time::Instant' crates/molten-fastpath-core/src \
                    || shell_guard src/fabric_consistency/fastpath; then
                    echo "pure fast-path model contains an ambient shell dependency" >&2
                    exit 1
                  fi
                  # Negative fixture: the same guard catches `Instant::now` planted in a shell file,
                  # and still ignores it in a test-only module.
                  planted="$TMPDIR/planted-shell"
                  mkdir -p "$planted/shell" "$planted/tests"
                  printf 'fn tick() -> std::time::Instant { std::time::Instant::now() }\n' > "$planted/tests/clock.rs"
                  if shell_guard "$planted" > /dev/null; then
                    echo "shell ambient guard flagged a test-only module" >&2
                    exit 1
                  fi
                  cp "$planted/tests/clock.rs" "$planted/shell/clock.rs"
                  if ! shell_guard "$planted" > /dev/null; then
                    echo "shell ambient guard missed Instant::now in a shell file" >&2
                    exit 1
                  fi
                  touch "$out"
                '';

            # r[impl molten.nickel_toolchain.cohort]
            # r[verify molten.nickel_toolchain.cohort]
            # r[verify molten.nickel_toolchain.compatibility]
            # r[verify molten.nickel_toolchain.validation]
            nickel-toolchain-cohort =
              pkgs.runCommand "molten-nickel-toolchain-cohort"
                {
                  nativeBuildInputs = [
                    pkgs.nickel
                    pkgs.jq
                    pkgs.ripgrep
                  ];
                  src = sourceForConfigChecks;
                }
                ''
                  set -euo pipefail
                  cd "$src"
                  nickel --version | tee "$TMPDIR/nickel-version.txt"
                  grep -Fq 'nickel 1.17.0 (rev 1320a98)' "$TMPDIR/nickel-version.txt"
                  rg -U 'name = "nickel-lang"\nversion = "2.2.0"' Cargo.lock
                  rg -U 'name = "nickel-lang-core"\nversion = "0.18.0"' Cargo.lock
                  rg -U 'name = "nickel-lang-parser"\nversion = "0.3.0"' Cargo.lock
                  rg -U 'name = "nickel-lang-vector"\nversion = "0.2.0"' Cargo.lock
                  jq -e '.nodes."nickel-cli".locked.rev == "1320a983e6c3d1e2fb53dd2464b084b4903b1426"' flake.lock >/dev/null
                  fixture_candidate_ref=blake3:d54663d8d304af6d5f486ead64a51c06d74e1ab6320f62b2c6e9864dfe5f33c6
                  candidate_input="candidate_source_ref=\"$fixture_candidate_ref\""
                  nickel export docs/production-node-profile.ncl -- "$candidate_input" > "$TMPDIR/production-profile.json"
                  for fixture in \
                    docs/production-profile-fixtures/negative/malformed-ref.ncl \
                    docs/production-profile-fixtures/negative/fractional-limit.ncl \
                    docs/production-profile-fixtures/negative/unsupported-metadata.ncl \
                    docs/production-profile-fixtures/negative/missing-required-adapter.ncl
                  do
                    if nickel export "$fixture" > "$TMPDIR/negative.json" 2> "$TMPDIR/negative.err"; then
                      echo "negative Nickel cohort fixture unexpectedly exported: $fixture" >&2
                      exit 1
                    fi
                  done
                  printf '%s\n' 'import "missing-cohort-import.ncl"' > "$TMPDIR/missing-import.ncl"
                  if nickel export "$TMPDIR/missing-import.ncl" > "$TMPDIR/missing-import.json" 2> "$TMPDIR/missing-import.err"; then
                    echo 'missing Nickel import unexpectedly exported' >&2
                    exit 1
                  fi
                  touch "$out"
                '';

            production-profile-fixtures =
              pkgs.runCommand "molten-production-profile-fixtures"
                {
                  nativeBuildInputs = [
                    pkgs.nickel
                    pkgs.diffutils
                  ];
                  src = sourceForConfigChecks;
                }
                ''
                  set -euo pipefail
                  cp -R $src source
                  chmod -R u+w source
                  cd source

                  fixture_candidate_ref=blake3:d54663d8d304af6d5f486ead64a51c06d74e1ab6320f62b2c6e9864dfe5f33c6
                  candidate_input="candidate_source_ref=\"$fixture_candidate_ref\""
                  nickel export docs/production-node-profile.ncl -- "$candidate_input" > "$TMPDIR/production-node-profile.json"
                  nickel export docs/production-profile-fixtures/valid.ncl > "$TMPDIR/production-profile-valid.json"
                  diff -u "$TMPDIR/production-profile-valid.json" "$TMPDIR/production-node-profile.json"
                  nickel export docs/production-node-profile.ncl --field profile.resource_limits -- "$candidate_input" > "$TMPDIR/resource-limits.json"
                  diff -u docs/production-profile-fixtures/expected-resource-limits.json "$TMPDIR/resource-limits.json"

                  if nickel export docs/production-node-profile.ncl > "$TMPDIR/missing-candidate.json" 2> "$TMPDIR/missing-candidate.err"; then
                    echo "production profile without a candidate input unexpectedly exported" >&2
                    exit 1
                  fi

                  failed=0
                  for fixture in docs/production-profile-fixtures/negative/*.ncl; do
                    name=$(basename "$fixture")
                    if nickel export "$fixture" > "$TMPDIR/$name.json" 2> "$TMPDIR/$name.err"; then
                      echo "negative fixture unexpectedly exported: $fixture" >&2
                      failed=1
                    fi
                  done
                  if [ "$failed" -ne 0 ]; then
                    exit 1
                  fi
                  touch "$out"
                '';

            contract-export-drift-gate =
              pkgs.runCommand "molten-contract-export-drift-gate"
                {
                  nativeBuildInputs = [
                    pkgs.nickel
                    pkgs.diffutils
                  ];
                  src = sourceForConfigChecks;
                }
                ''
                  set -euo pipefail
                  cp -R $src source
                  chmod -R u+w source
                  cd source

                  nickel export cairn-policy/default.ncl > "$TMPDIR/cairn-policy.json"
                  diff -u cairn-policy/generated/cairn-policy.json "$TMPDIR/cairn-policy.json"

                  nickel export docs/plugin-extension-contracts/storage.contract-envelope.ncl > "$TMPDIR/storage.contract-envelope.json"
                  diff -u docs/plugin-extension-contracts/generated/storage.contract-envelope.json "$TMPDIR/storage.contract-envelope.json"
                  nickel export docs/plugin-extension-contracts/storage.grant-envelope.ncl > "$TMPDIR/storage.grant-envelope.json"
                  diff -u docs/plugin-extension-contracts/generated/storage.grant-envelope.json "$TMPDIR/storage.grant-envelope.json"

                  fixture_candidate_ref=blake3:d54663d8d304af6d5f486ead64a51c06d74e1ab6320f62b2c6e9864dfe5f33c6
                  candidate_input="candidate_source_ref=\"$fixture_candidate_ref\""
                  nickel export docs/production-node-profile.ncl --field profile.resource_limits -- "$candidate_input" > "$TMPDIR/resource-limits.json"
                  diff -u docs/production-profile-fixtures/expected-resource-limits.json "$TMPDIR/resource-limits.json"

                  failed=0
                  positive_fixture() {
                    label="$1"
                    fixture="$2"
                    if ! nickel export "$fixture" > "$TMPDIR/$label.json" 2> "$TMPDIR/$label.err"; then
                      echo "positive fixture failed: $fixture" >&2
                      cat "$TMPDIR/$label.err" >&2
                      failed=1
                    fi
                  }
                  negative_fixture() {
                    label="$1"
                    fixture="$2"
                    if nickel export "$fixture" > "$TMPDIR/$label.json" 2> "$TMPDIR/$label.err"; then
                      echo "negative fixture unexpectedly exported: $fixture" >&2
                      failed=1
                    fi
                  }

                  if ! nickel export docs/production-node-profile.ncl -- "$candidate_input" > "$TMPDIR/production-node-profile.json" 2> "$TMPDIR/production-node-profile.err"; then
                    echo "customized production profile failed" >&2
                    cat "$TMPDIR/production-node-profile.err" >&2
                    failed=1
                  fi
                  if nickel export docs/production-node-profile.ncl > "$TMPDIR/production-node-profile-missing.json" 2> "$TMPDIR/production-node-profile-missing.err"; then
                    echo "production profile without candidate input unexpectedly exported" >&2
                    failed=1
                  fi
                  positive_fixture production-profile-valid docs/production-profile-fixtures/valid.ncl
                  diff -u "$TMPDIR/production-profile-valid.json" "$TMPDIR/production-node-profile.json"
                  for fixture in docs/production-profile-fixtures/negative/*.ncl; do
                    negative_fixture "production-$(basename "$fixture" .ncl)" "$fixture"
                  done
                  # r[impl molten.runtime_spine.preserves_boundary_profile.final_validation]
                  # r[impl molten.runtime_spine.preserves_boundary_profile.final_validation.fixtures]
                  # r[verify molten.runtime_spine.preserves_boundary_profile.docs]
                  # r[verify molten.runtime_spine.preserves_boundary_profile.docs.non_claims]
                  # r[verify molten.runtime_spine.preserves_boundary_profile.fixtures.positive]
                  # r[verify molten.runtime_spine.preserves_boundary_profile.fixtures.negative]
                  positive_fixture preserves-boundary-profile-valid docs/preserves-boundary-profile/valid.ncl
                  # r[verify molten.runtime_spine.preserves_boundary_profile.validation]
                  # Each negative must fail with the diagnostic of the rule it breaks, not an unrelated error.
                  while IFS='|' read -r name expected; do
                    fixture="docs/preserves-boundary-profile/$name.ncl"
                    label="preserves-boundary-$name"
                    negative_fixture "$label" "$fixture"
                    if ! grep -Fq "$expected" "$TMPDIR/$label.err"; then
                      echo "negative fixture $fixture did not report: $expected" >&2
                      failed=1
                    fi
                  done <<'PROFILE_NEGATIVES'
                  non-canonical|non-canonical-bytes: node-control-envelope
                  missing-schema-label|missing definition for `schema_label`
                  stale-ref|stale-blake3-ref:
                  uppercase-ref|stale-blake3-ref:
                  unsupported-consumer|unsupported-consumer: evidence-envelope
                  missing-non-claim|missing-boundary-non-claim:
                  raw-core-coupling|raw-preserves-core-coupling: receipt
                  PROFILE_NEGATIVES
                  grep -Fq 'Profile success proves canonical boundary identity and adapter placement only' \
                    docs/modularity-boundaries.md
                  grep -Fq 'it does not prove transport liveness, actor authority correctness, replay completeness, or Valence Evidence IR acceptance' \
                    docs/modularity-boundaries.md
                  positive_fixture peer-profile-valid docs/peer-profile-fixtures/valid.ncl
                  for fixture in docs/peer-profile-fixtures/negative/*.ncl; do
                    negative_fixture "peer-$(basename "$fixture" .ncl)" "$fixture"
                  done
                  for fixture in docs/multinode-scenario-fixtures/valid/*.ncl; do
                    positive_fixture "multinode-valid-$(basename "$fixture" .ncl)" "$fixture"
                  done
                  for fixture in docs/multinode-scenario-fixtures/negative/*.ncl; do
                    negative_fixture "multinode-negative-$(basename "$fixture" .ncl)" "$fixture"
                  done
                  positive_fixture plugin-storage docs/plugin-extension-contracts/storage.ncl
                  positive_fixture plugin-storage-grant docs/plugin-extension-contracts/storage.grant.ncl
                  positive_fixture plugin-storage-revoked-grant docs/plugin-extension-contracts/storage-revoked.grant.ncl
                  positive_fixture plugin-storage-contract-envelope docs/plugin-extension-contracts/storage.contract-envelope.ncl
                  positive_fixture plugin-storage-grant-envelope docs/plugin-extension-contracts/storage.grant-envelope.ncl
                  for fixture in docs/plugin-extension-contracts/storage-*.ncl docs/plugin-extension-contracts/storage-*.grant.ncl; do
                    case "$fixture" in
                      docs/plugin-extension-contracts/storage-revoked.grant.ncl|docs/plugin-extension-contracts/storage.contract-envelope.ncl|docs/plugin-extension-contracts/storage.grant-envelope.ncl) continue ;;
                    esac
                    negative_fixture "plugin-$(basename "$fixture" .ncl)" "$fixture"
                  done
                  positive_fixture cairn-policy-default cairn-policy/default.ncl
                  for fixture in cairn-policy/fixtures/*.ncl; do
                    name=$(basename "$fixture" .ncl)
                    case "$name" in
                      valid*) positive_fixture "cairn-$name" "$fixture" ;;
                      *) negative_fixture "cairn-$name" "$fixture" ;;
                    esac
                  done

                  if [ "$failed" -ne 0 ]; then
                    exit 1
                  fi
                  touch "$out"
                '';

            # r[verify molten.onixpkgs_kache.contract]
            kache-nix-rust-wrapper-contract =
              let
                missingCacheDiagnostic = "cache directory is not writable";
                fakeKache = pkgs.writeShellApplication {
                  name = "kache";
                  text = ''
                    if [ -n "''${KACHE_NIX_TRACE:-}" ]; then
                      {
                        printf 'fake_kache_invoked=true\n'
                        printf 'argv=%s\n' "$*"
                        printf 'KACHE_KEY_SALT=%s\n' "''${KACHE_KEY_SALT:-}"
                        printf 'KACHE_CACHE_DIR=%s\n' "''${KACHE_CACHE_DIR:-}"
                      } >> "$KACHE_NIX_TRACE"
                    fi
                    exec "$@"
                  '';
                };
                checkedKacheLib = onixpkgs.lib.kacheNixRust {
                  lib = pkgs.lib;
                  inherit pkgs;
                  kachePackage = fakeKache;
                };
                checkedWrappedRust = checkedKacheLib.mkWrappedRustPackage {
                  name = "molten-checked-kache-rust";
                  rust = rustToolchain;
                  cacheDir = kacheCacheDir;
                  keySalt = kacheKeySalt;
                };
                disabledRust = mkUnit2nixRust { enableKache = false; };
              in
              pkgs.runCommand "molten-kache-nix-rust-wrapper-contract" { } ''
                set -eu

                if [ ${pkgs.lib.escapeShellArg (toString disabledRust)} != ${pkgs.lib.escapeShellArg (toString rustToolchain)} ]; then
                  echo "negative: disabled unit2nix path must use the unwrapped Rust toolchain" >&2
                  exit 1
                fi
                if [ ${pkgs.lib.escapeShellArg (toString checkedWrappedRust)} = ${pkgs.lib.escapeShellArg (toString rustToolchain)} ]; then
                  echo "positive: enabled unit2nix path must use a wrapped Rust toolchain" >&2
                  exit 1
                fi

                wrapper=${checkedWrappedRust}/bin/rustc
                cache_dir="$PWD/cache"
                trace="$PWD/kache.trace"

                KACHE_NIX_DISABLED=1 KACHE_NIX_TRACE="$PWD/disabled.trace" "$wrapper" -vV > "$PWD/disabled-rustc-version.txt"
                if [ -s "$PWD/disabled.trace" ]; then
                  echo "negative: disabled mode should not invoke kache" >&2
                  exit 1
                fi

                if KACHE_NIX_CACHE_DIR="$PWD/missing-cache" "$wrapper" -vV > "$PWD/missing-cache.stdout" 2> "$PWD/missing-cache.stderr"; then
                  echo "negative: missing cache directory unexpectedly succeeded" >&2
                  exit 1
                fi
                if ! ${pkgs.gnugrep}/bin/grep -Fq ${pkgs.lib.escapeShellArg missingCacheDiagnostic} "$PWD/missing-cache.stderr"; then
                  echo "negative: missing cache directory did not produce the expected diagnostic" >&2
                  cat "$PWD/missing-cache.stderr" >&2
                  exit 1
                fi

                mkdir -p "$cache_dir"
                KACHE_NIX_CACHE_DIR="$cache_dir" KACHE_NIX_TRACE="$trace" "$wrapper" -vV > "$PWD/wrapped-rustc-version.txt"
                if ! ${pkgs.gnugrep}/bin/grep -Fq 'fake_kache_invoked=true' "$trace"; then
                  echo "positive: wrapper did not invoke kache" >&2
                  cat "$trace" >&2
                  exit 1
                fi
                if ! ${pkgs.gnugrep}/bin/grep -Fq "KACHE_CACHE_DIR=$cache_dir" "$trace"; then
                  echo "positive: wrapper did not export the runtime cache directory" >&2
                  cat "$trace" >&2
                  exit 1
                fi
                if ! ${pkgs.gnugrep}/bin/grep -Fq 'operator=${kacheKeySalt}' "$trace"; then
                  echo "positive: wrapper did not include the operator key salt" >&2
                  cat "$trace" >&2
                  exit 1
                fi
                if ! [ -x ${checkedWrappedRust}/bin/rustdoc ]; then
                  echo "positive: wrapped rust package must preserve rustdoc compatibility" >&2
                  exit 1
                fi
                if ${pkgs.gnugrep}/bin/grep -R -Fq '/home/<user>/.cache/kache' ${checkedWrappedRust}; then
                  echo "negative: wrapper must not reference the user-level kache cache" >&2
                  exit 1
                fi
                if ${pkgs.gnugrep}/bin/grep -R -Fq '/home/<user>/.cargo/config.toml' ${checkedWrappedRust}; then
                  echo "negative: wrapper must not read user-level Cargo config" >&2
                  exit 1
                fi

                touch "$out"
              '';

            # Every workspace member's tests under the CI profile, plus the canonical CI run receipt.
            nextest = mkWorkspaceNextest {
              name = "molten-nextest";
              members = workspaceTestBinarySets;
              receipt = true;
              postRun = moltenCoreHegelCoverage;
            };

            dogfood-local-node =
              pkgs.runCommand "molten-dogfood-local-node"
                {
                  nativeBuildInputs = [
                    moltenPkg
                    pkgs.gnugrep
                    octet-toolchain.inputs.cairn.packages.${system}.cairn
                  ];
                  src = sourceForConfigChecks;
                  nextestCheck = nextest;
                  # Real Octet strict-ci gate receipt produced over this same source by the pinned cohort.
                  octetGateReceipt = "${startupSourceBinding}/gate-receipt.preserves";
                  # The object corpus that gate receipt binds; release-promote re-reads its sources.
                  octetObjectCorpus = "${startupSourceBinding}/primary/object-corpus-receipt.json";
                  cairnPolicy = "${octet-toolchain.inputs.cairn}/cairn-policy/generated/cairn-policy.json";
                }
                ''
                  set -euo pipefail
                  export HOME="$TMPDIR/home"
                  mkdir -p "$HOME"
                  cp -R $src source
                  chmod -R u+w source
                  cd source
                  molten dogfood local-node \
                    --state-root "$TMPDIR/dogfood-state" \
                    --out dogfood-report.preserves \
                    --release-gate-out release-gate.preserves \
                    --replay-verify-out replay-verify.preserves \
                    --replay-index-out replay-evidence-index.preserves \
                    > dogfood-summary.txt
                  # Canonical receipt readback gates the run; the rendered summary is non-normative.
                  molten dogfood verify-decision dogfood-report.preserves
                  molten dogfood verify-decision release-gate.preserves
                  molten dogfood verify-decision replay-verify.preserves
                  mkdir -p "$out"
                  cp dogfood-summary.txt dogfood-report.preserves release-gate.preserves replay-verify.preserves replay-evidence-index.preserves "$out"/
                  printf '%s\n' "$nextestCheck" > "$out/after-nextest.txt"
                  molten dogfood nix-release-export \
                    --output-path "$out" \
                    --out "$out/nix-dogfood-evidence.preserves"
                  molten dogfood nix-release-verify \
                    --output-path "$out" \
                    --evidence "$out/nix-dogfood-evidence.preserves" \
                    --receipt-out "$out/nix-dogfood-verify.preserves" \
                    | tee "$out/nix-dogfood-verify.txt"
                  molten dogfood verify-decision "$out/nix-dogfood-verify.preserves"
                  molten dogfood release-bundle-export \
                    --output-path "$out" \
                    --out "$out/release-evidence-bundle.preserves"
                  mkdir -p "$out/signed-keyring"
                  molten receipts key import \
                    --ledger "$out/signed-keyring" \
                    --key-id local-release-key-v1 \
                    --signer local-release-signer \
                    --trust-root local-release-trust-root \
                    --key local-release-key \
                    > "$out/signed-keyring-import.txt"
                  molten receipts sign "$out/dogfood-report.preserves" \
                    --out "$out/dogfood-report.signed.preserves" \
                    --signer local-release-signer \
                    --purpose release-evidence \
                    --trust-root local-release-trust-root \
                    --key local-release-key
                  molten receipts sign "$out/release-gate.preserves" \
                    --out "$out/release-gate.signed.preserves" \
                    --signer local-release-signer \
                    --purpose release-evidence \
                    --trust-root local-release-trust-root \
                    --key local-release-key
                  molten receipts sign "$out/replay-verify.preserves" \
                    --out "$out/replay-verify.signed.preserves" \
                    --signer local-release-signer \
                    --purpose release-evidence \
                    --trust-root local-release-trust-root \
                    --key local-release-key
                  molten receipts sign "$out/replay-evidence-index.preserves" \
                    --out "$out/replay-evidence-index.signed.preserves" \
                    --signer local-release-signer \
                    --purpose release-evidence \
                    --trust-root local-release-trust-root \
                    --key local-release-key
                  molten receipts sign "$out/nix-dogfood-evidence.preserves" \
                    --out "$out/nix-dogfood-evidence.signed.preserves" \
                    --signer local-release-signer \
                    --purpose release-evidence \
                    --trust-root local-release-trust-root \
                    --key local-release-key
                  molten receipts sign "$out/nix-dogfood-verify.preserves" \
                    --out "$out/nix-dogfood-verify.signed.preserves" \
                    --signer local-release-signer \
                    --purpose release-evidence \
                    --trust-root local-release-trust-root \
                    --key local-release-key
                  molten dogfood release-bundle-verify \
                    --output-path "$out" \
                    --bundle "$out/release-evidence-bundle.preserves" \
                    --receipt-out "$out/release-evidence-bundle-verify.preserves" \
                    --require-signed-members \
                    --signed-purpose release-evidence \
                    --signed-trust-root local-release-trust-root \
                    --signed-key-ledger "$out/signed-keyring" \
                    --signed-key-id local-release-key-v1 \
                    --signed-signer local-release-signer \
                    --signed-member "$out/dogfood-report.signed.preserves" \
                    --signed-member "$out/release-gate.signed.preserves" \
                    --signed-member "$out/replay-verify.signed.preserves" \
                    --signed-member "$out/replay-evidence-index.signed.preserves" \
                    --signed-member "$out/nix-dogfood-evidence.signed.preserves" \
                    --signed-member "$out/nix-dogfood-verify.signed.preserves" \
                    | tee "$out/release-evidence-bundle-verify.txt"
                  molten dogfood verify-decision "$out/release-evidence-bundle-verify.preserves"
                  # Strict Cairn validation of this candidate tree, bound to every validated document.
                  molten dogfood cairn-validate --cairn "$(command -v cairn)" --policy "$cairnPolicy" \
                    --out "$out/cairn-validation.preserves"
                  printf '%s' octet:external-clean-gate-required > "$TMPDIR/octet-placeholder"
                  printf '%s' cairn:external-strict-validate-required > "$TMPDIR/cairn-placeholder"
                  molten dogfood release-promote \
                    --output-path "$out" \
                    --bundle-verify "$out/release-evidence-bundle-verify.preserves" \
                    --receipt-out "$TMPDIR/placeholder-promotion.preserves" \
                    --signed-key-ledger "$out/signed-keyring" \
                    --signed-key-id local-release-key-v1 \
                    --signed-trust-root local-release-trust-root \
                    --signed-signer local-release-signer \
                    --source-evidence "flake-source:$src" \
                    --octet-gate-receipt "$TMPDIR/octet-placeholder" \
                    --octet-object-corpus "$octetObjectCorpus" \
                    --cairn-validation-receipt "$TMPDIR/cairn-placeholder"
                  molten dogfood verify-decision --expect deny "$TMPDIR/placeholder-promotion.preserves"
                  # The same receipts must not promote a candidate whose source or specs changed.
                  for stale in src/main.rs .cairn/specs/evidence-gates/spec.md; do
                    stale_root="$TMPDIR/stale-$(basename "$stale")"
                    cp -R . "$stale_root"
                    chmod -R u+w "$stale_root"
                    printf '\n// changed after the gate and strict validation\n' >> "$stale_root/$stale"
                    (cd "$stale_root" && molten dogfood release-promote \
                      --output-path "$out" \
                      --bundle-verify "$out/release-evidence-bundle-verify.preserves" \
                      --receipt-out "$TMPDIR/stale-promotion.preserves" \
                      --signed-key-ledger "$out/signed-keyring" \
                      --signed-key-id local-release-key-v1 \
                      --signed-trust-root local-release-trust-root \
                      --signed-signer local-release-signer \
                      --source-evidence "flake-source:$src" \
                      --octet-gate-receipt "$octetGateReceipt" \
                      --octet-object-corpus "$octetObjectCorpus" \
                      --cairn-validation-receipt "$out/cairn-validation.preserves")
                    molten dogfood verify-decision --expect deny "$TMPDIR/stale-promotion.preserves"
                    rm -rf "$stale_root"
                  done
                  molten dogfood release-promote \
                    --output-path "$out" \
                    --bundle-verify "$out/release-evidence-bundle-verify.preserves" \
                    --receipt-out "$out/release-promotion-gate.preserves" \
                    --signed-key-ledger "$out/signed-keyring" \
                    --signed-key-id local-release-key-v1 \
                    --signed-trust-root local-release-trust-root \
                    --signed-signer local-release-signer \
                    --source-evidence "flake-source:$src" \
                    --octet-gate-receipt "$octetGateReceipt" \
                    --octet-object-corpus "$octetObjectCorpus" \
                    --cairn-validation-receipt "$out/cairn-validation.preserves" \
                    | tee "$out/release-promotion-gate.txt"
                  molten dogfood verify-decision "$out/release-promotion-gate.preserves"
                  molten receipts sign "$out/release-promotion-gate.preserves" \
                    --out "$out/release-promotion-gate.signed.preserves" \
                    --signer local-release-signer \
                    --purpose release-promotion \
                    --trust-root local-release-trust-root \
                    --key local-release-key
                  promotion_ref=$(sed -n 's/.* receipt=\([^ ]*\).*/\1/p' "$out/release-promotion-gate.txt")
                  test -n "$promotion_ref"
                  molten receipts verify-signed "$out/release-promotion-gate.signed.preserves" \
                    --purpose release-promotion \
                    --trust-root local-release-trust-root \
                    --key-ledger "$out/signed-keyring" \
                    --key-id local-release-key-v1 \
                    --signer local-release-signer \
                    --subject-ref "$promotion_ref" \
                    | tee "$out/release-promotion-gate-signed-verify.txt"
                  # verify-signed exits non-zero unless the signed envelope verifies for this subject.
                  molten dogfood release-promotion-summary \
                    --output-path "$out" \
                    --out "$out/release-promotion-summary.preserves" \
                    --signed-key-ledger "$out/signed-keyring" \
                    --signed-key-id local-release-key-v1 \
                    --signed-trust-root local-release-trust-root \
                    --signed-signer local-release-signer \
                    | tee "$out/release-promotion-summary.txt"
                  molten dogfood verify-decision "$out/release-promotion-summary.preserves"
                  molten dogfood release-export \
                    --output-path "$out" \
                    --out "$out/release-evidence.tar.zst" \
                    --manifest-out "$out/release-export-manifest.preserves" \
                    | tee "$out/release-export.txt"
                  molten dogfood release-export-verify \
                    --bundle "$out/release-evidence.tar.zst" \
                    --receipt-out "$out/release-export-verify.preserves" \
                    | tee "$out/release-export-verify.txt"
                  molten dogfood verify-decision "$out/release-export-verify.preserves"
                '';

            # Unsigned denial only: no Aspen node logic runs past source admission here.
            nixos-vm-unsigned-startup-denial = pkgs.testers.runNixOSTest {
              name = "molten-nixos-vm-unsigned-startup-denial";
              nodes = {
                node_a = (moltenVmNodeModule null) "node-a";
                node_b = (moltenVmNodeModule null) "node-b";
              };
              testScript = ''
                start_all()
                # An unsigned build must fail closed before publishing any lifecycle evidence.
                for machine in [node_a, node_b]:
                    machine.wait_until_succeeds("systemctl is-failed --quiet molten-node.service", timeout=180)
                    machine.succeed("test ! -e /var/lib/molten/source-gate-trust.json")
                    machine.succeed("test -s /var/lib/molten/vm-evidence/identity.preserves")
                    for receipt in ["startup", "health", "control-loop", "heartbeat"]:
                        machine.succeed(f"test ! -e /var/lib/molten/vm-evidence/{receipt}.preserves")
                    # A direct admission attempt fails by exit status and publishes no startup receipt.
                    machine.fail(
                        "molten node run --state-root /var/lib/molten --startup-out /tmp/startup.preserves"
                    )
                    machine.succeed("test ! -e /tmp/startup.preserves")
              '';
            };

            # Real execution: two independently signed, source-admitted Aspen nodes (see the file).
            nixos-vm-multinode = vmMultinodeCheck;

            # The runtime binding's closure has no derivation and stays under its declared bound.
            startup-source-binding-runtime-closure = startupSourceBindingRuntimeClosureCheck;

            # Real execution: three source-admitted members of one fixture cohort reach coordination quorum.
            nixos-vm-molten-coordination = import ./nix/vm-molten-coordination.nix {
              inherit pkgs sourceForConfigChecks;
              binding = startupSourceBinding;
              nickel = nickelPackage;
              moltenModule = self.nixosModules.molten;
              coordinationModule = self.nixosModules.molten-coordination;
            };

            nextest-config =
              pkgs.runCommand "molten-nextest-config-check"
                {
                  nativeBuildInputs = [
                    rustToolchain
                    pkgs.cargo-nextest
                    pkgs.gnugrep
                    pkgs.python3
                  ];
                  src = sourceForConfigChecks;
                }
                ''
                  set -euo pipefail
                  cp -R $src source
                  chmod -R u+w source
                  cd source
                  cargo nextest show-config version --user-config-file none --profile default > default.txt
                  cargo nextest show-config version --user-config-file none --profile ci > ci.txt
                  cargo nextest show-config version --user-config-file none --profile deterministic > deterministic.txt
                  cargo nextest show-config version --user-config-file none --profile exploratory > exploratory.txt
                  cargo nextest show-config version --user-config-file none --profile fast-core > fast-core.txt
                  cargo nextest show-config version --user-config-file none --profile harness > harness.txt
                  cargo nextest show-config version --user-config-file none --profile cli > cli.txt
                  cargo nextest show-config version --user-config-file none --profile distributed-simulation > distributed-simulation.txt
                  cargo nextest show-config version --user-config-file none --profile outside-in > outside-in.txt
                  cargo nextest show-config version --user-config-file none --profile vm-platform > vm-platform.txt
                  cargo nextest show-config version --user-config-file none --profile dogfood-soak > dogfood-soak.txt
                  mkdir -p $out
                  cp default.txt ci.txt deterministic.txt exploratory.txt fast-core.txt harness.txt cli.txt distributed-simulation.txt outside-in.txt vm-platform.txt dogfood-soak.txt .config/nextest.toml $out/
                  profiles='ci deterministic exploratory fast-core harness cli distributed-simulation outside-in vm-platform dogfood-soak'
                  profile_block_context=16
                  for profile in $profiles; do
                    grep -q "^\[profile.$profile\]" .config/nextest.toml
                    grep -A $profile_block_context "^\[profile.$profile\]" .config/nextest.toml | grep '^default-filter = ' > "$out/$profile-filter.txt"
                    grep -A $profile_block_context "^\[profile.$profile\]" .config/nextest.toml | grep '^junit = ' > "$out/$profile-junit-config.txt"
                  done
                  grep -A $profile_block_context '^\[profile.exploratory\]' .config/nextest.toml | grep '^retries = 1' > $out/exploratory-retry-policy.txt
                  grep -A $profile_block_context '^\[profile.exploratory\]' .config/nextest.toml | grep '^flaky-result = "pass"' > $out/exploratory-flaky-result.txt
                  # r[impl molten.testing.ci_workspace_member_coverage]
                  # CI and deterministic profiles must name every workspace member; a planted drop must deny.
                  python3 scripts/ci-coverage.py nextest-scope
                  planted="$TMPDIR/planted-scope"
                  mkdir -p "$planted/.config"
                  cp Cargo.toml "$planted/"
                  for member in crates/molten-*/; do
                    mkdir -p "$planted/$member"
                    cp "$member/Cargo.toml" "$planted/$member/"
                  done
                  sed 's/all()/all() \& not package(molten-core)/' .config/nextest.toml > "$planted/.config/nextest.toml"
                  if python3 scripts/ci-coverage.py --root "$planted" nextest-scope 2> "$out/planted-scope.txt"; then
                    echo "nextest scope guard admitted a profile without molten-core" >&2
                    exit 1
                  fi
                  grep -Fxq 'nextest-profile-missing-member:ci:molten-core' "$out/planted-scope.txt"
                  grep -Fxq 'nextest-profile-missing-member:deterministic:molten-core' "$out/planted-scope.txt"
                  # The fast-path aggregate suite (task 17) selects the fast-path kernel crate and
                  # every `fastpath` module of `molten`, and the benchmark runs hold every thread.
                  # r[verify molten.consensus.fast_path_acceleration.validation]
                  cargo nextest show-config version --user-config-file none --profile fastpath > "$out/fastpath.txt"
                  grep -A $profile_block_context '^\[profile.fastpath\]' .config/nextest.toml | grep '^default-filter = ' > "$out/fastpath-filter.txt"
                  grep -Fxq "default-filter = 'package(molten-fastpath-core) | (package(molten) & test(/fastpath::/))'" "$out/fastpath-filter.txt"
                  grep -A 3 'live_process::fastpath::bench::run::' .config/nextest.toml | grep -Fxq 'threads-required = "num-test-threads"'
                  printf 'cargo nextest run --workspace --profile fastpath\n' > $out/fastpath-command.txt
                  printf 'nextest-profile-matrix decision=pass diagnostics=none\n' > $out/nextest-profile-matrix.txt
                  printf 'cargo nextest run --profile ci\n' > $out/ci-command.txt
                  printf 'cargo nextest run --profile deterministic\n' > $out/deterministic-command.txt
                  printf 'cargo nextest run --profile exploratory\n' > $out/exploratory-command.txt
                  printf 'cargo nextest run --profile fast-core\n' > $out/fast-core-command.txt
                  printf 'cargo nextest run --profile harness\n' > $out/harness-command.txt
                  printf 'cargo nextest run --profile cli\n' > $out/cli-command.txt
                  printf 'cargo nextest run --profile distributed-simulation\n' > $out/distributed-simulation-command.txt
                  printf 'cargo nextest run --profile outside-in\n' > $out/outside-in-command.txt
                  printf 'cargo nextest run --profile vm-platform\n' > $out/vm-platform-command.txt
                  printf 'cargo nextest run --profile dogfood-soak\n' > $out/dogfood-soak-command.txt
                  printf 'target/nextest/ci/junit.xml\n' > $out/ci-junit-path.txt
                  printf 'target/nextest/deterministic/junit.xml\n' > $out/deterministic-junit-path.txt
                  printf 'target/nextest/exploratory/junit.xml\n' > $out/exploratory-junit-path.txt
                  printf 'target/nextest/fast-core/junit.xml\n' > $out/fast-core-junit-path.txt
                  printf 'target/nextest/harness/junit.xml\n' > $out/harness-junit-path.txt
                  printf 'target/nextest/cli/junit.xml\n' > $out/cli-junit-path.txt
                  printf 'target/nextest/distributed-simulation/junit.xml\n' > $out/distributed-simulation-junit-path.txt
                  printf 'target/nextest/outside-in/junit.xml\n' > $out/outside-in-junit-path.txt
                  printf 'target/nextest/vm-platform/junit.xml\n' > $out/vm-platform-junit-path.txt
                  printf 'target/nextest/dogfood-soak/junit.xml\n' > $out/dogfood-soak-junit-path.txt
                '';

            fmt =
              pkgs.runCommand "cargo-fmt-check"
                {
                  nativeBuildInputs = [ rustToolchain ];
                  src = ./.;
                }
                ''
                  cp -R $src source
                  chmod -R u+w source
                  cd source
                  cargo fmt --check
                  touch $out
                '';

            # r[impl molten.evidence_gates.ci_octet_and_cairn_hermetic]
            # Workspace Octet over every member must report no finding at all, every member must be in
            # `[workspace.metadata.octet] default_scope`, and the planted molten-core violation must be the
            # planted run's only diagnostic.
            octet-workspace =
              pkgs.runCommand "molten-octet-workspace"
                {
                  nativeBuildInputs = [ pkgs.python3 ];
                  src = sourceForConfigChecks;
                  findings = workspaceOctetFindings;
                }
                ''
                  set -euo pipefail
                  cd "$src"
                  python3 scripts/test_ci_coverage.py
                  python3 scripts/ci-coverage.py octet-clean --artifacts "$findings/workspace" \
                    --scope ${pkgs.lib.concatStringsSep "," workspacePackageNames}
                  mkdir -p "$out"
                  if python3 scripts/ci-coverage.py octet-clean --artifacts "$findings/planted" \
                    --scope molten-core 2> "$out/planted.txt"; then
                    echo "workspace Octet check admitted the planted molten-core violation" >&2
                    exit 1
                  fi
                  # The planted line follows a blank line appended after the last line of codec.rs. Octet
                  # reports it once per target that compiles codec.rs, so compare the distinct diagnostics.
                  planted_line=$(( $(wc -l < crates/molten-core/src/codec.rs) + 2 ))
                  expected="octet-finding:molten_core:crates/molten-core/src/codec.rs:$planted_line:no_unwrap"
                  printf '%s\n' "$expected" > "$TMPDIR/planted-expected.txt"
                  if ! sort -u "$out/planted.txt" | cmp -s - "$TMPDIR/planted-expected.txt"; then
                    echo "planted Octet run must report only $expected" >&2
                    cat "$out/planted.txt" >&2
                    exit 1
                  fi
                  cp "$findings/workspace/summary.txt" "$out/workspace-summary.txt"
                '';

            # r[impl molten.evidence_gates.ci_octet_and_cairn_hermetic]
            # Strict Cairn validation with the pinned validator and its packaged policy export; a planted
            # malformed change must deny. Nothing outside this source and the pinned input is read.
            cairn-validate-strict =
              pkgs.runCommand "molten-cairn-validate-strict"
                {
                  nativeBuildInputs = [ cairnValidator ];
                  src = sourceForConfigChecks;
                  policy = "${cairnValidator}/share/cairn/cairn-policy.json";
                }
                ''
                  set -euo pipefail
                  mkdir -p "$out" source
                  cp -R "$src/.cairn" source/.cairn
                  chmod -R u+w source
                  cairn validate --root source --policy "$policy" --strict > "$out/validate.json"
                  planted="$TMPDIR/planted"
                  cp -R source "$planted"
                  mkdir -p "$planted/.cairn/changes/planted-malformed-change"
                  printf 'not a proposal\n' > "$planted/.cairn/changes/planted-malformed-change/proposal.md"
                  if cairn validate --root "$planted" --policy "$policy" --strict > "$out/planted.json" 2>&1; then
                    echo "strict Cairn validation admitted a malformed change" >&2
                    exit 1
                  fi
                  grep -Fq 'planted-malformed-change: missing tasks.md' "$out/planted.json"
                '';

            # r[impl molten.testing.feature_and_ignore_ci_accounting]
            # r[impl molten.project.safety_suppression_ratchet]
            # Reviewed `#[ignore]` inventory and Hegel-property presence over the source, with the
            # audit script's own positive and negative tests.
            ci-coverage-audit =
              pkgs.runCommand "molten-ci-coverage-audit"
                {
                  nativeBuildInputs = [
                    pkgs.python3
                    pkgs.ast-grep
                    pkgs.git
                  ];
                  src = sourceForConfigChecks;
                }
                ''
                  set -euo pipefail
                  cd "$src"
                  python3 scripts/test_ci_coverage.py
                  python3 scripts/ci-coverage.py ignored-tests
                  python3 scripts/ci-coverage.py hegel-coverage
                  python3 scripts/ci-coverage.py nextest-scope
                  python3 scripts/ci-coverage.py release-overflow
                  python3 scripts/test_safety_suppressions.py
                  python3 scripts/safety-suppressions.py --source-snapshot
                  touch "$out"
                '';

            feature-matrix = featureMatrix;
          }
          // import ./nix/consensus-fastpath-model.nix {
            inherit pkgs;
            src = sourceForConfigChecks;
          }
          // import ./nix/consensus-production-admission.nix {
            inherit pkgs startupBindingSource;
            src = sourceForConfigChecks;
          }
          // import ./nix/production-raft-model.nix { inherit pkgs; }
          // pkgs.lib.optionalAttrs (system == "x86_64-linux") {
            dev-function-profiling = fluxProfilerCli;
            chaoscontrol-guest-closure = chaosControlGuest.check;
            tpm2-sealed-identity = import ./nix/tpm2-identity.nix {
              inherit pkgs rustLibDir;
              testBinaries = moltenTestBinaries;
              source = sourceForConfigChecks;
            };
            # r[impl molten.testing.feature_and_ignore_ci_accounting]
            # Same-host rail for the ignored captured-Nickel job tests: pinned Nickel and util-linux prlimit.
            # Its libtest output must show every inventory test assigned to this rail passed.
            job-captured-nickel =
              pkgs.runCommand "molten-job-captured-nickel"
                {
                  nativeBuildInputs = [
                    pkgs.gnugrep
                    pkgs.python3
                  ];
                  src = sourceForConfigChecks;
                  testBinaries = moltenTestBinaries;
                  MOLTEN_GRAPH_NICKEL = "${pkgs.nickel}/bin/nickel";
                  MOLTEN_GRAPH_PRLIMIT = "${pkgs.util-linux}/bin/prlimit";
                }
                ''
                  set -euo pipefail
                  export LD_LIBRARY_PATH=${pkgs.lib.escapeShellArg rustLibDir}
                  mkdir -p "$out"
                  selected=0
                  for binary in "$testBinaries"/tests/*; do
                    test -f "$binary" && test -x "$binary" || continue
                    "$binary" --list --ignored captured_nickel_live_ 2>/dev/null \
                      | sed -n 's/: test$//p' > "$TMPDIR/list" || continue
                    count=$(wc -l < "$TMPDIR/list")
                    [ "$count" -gt 0 ] || continue
                    selected=$((selected + count))
                    "$binary" --ignored --test-threads 1 captured_nickel_live_ | tee -a "$out/run.txt"
                  done
                  test "$selected" -eq 4
                  grep -Eq '^test result: ok\. 4 passed' "$out/run.txt"
                  python3 "$src/scripts/ci-coverage.py" --root "$src" \
                    ignored-rail-evidence --rail nix:job-captured-nickel --log "$out/run.txt"
                '';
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
