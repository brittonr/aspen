# Aggregates all modular check suites under `nix/checks/*.nix` with a disjoint-key guard
# so no two modules can silently shadow a flake check attribute.
{
  pkgs,
  nixpkgs,
  system,
  self,
  unit2nix,
  onixpkgs,
  rustToolchain,
  targetTriple,
  rustLibDir,
  nickelPackage,
  ws,
  releasePolicyWs,
  mkUnit2nixWorkspace,
  mkUnit2nixRust,
  kacheCacheDir,
  kacheKeySalt,
  moltenPkg,
  releasePolicyPkg,
  moltenOwnedCrates,
  moltenRootTestBinaries,
  moltenTestBinaries,
  sourceForConfigChecks,
  startupBindingSource,
  startupSourceBinding,
  moltenVmNodeModule,
  workspacePackageNames,
  workspaceOctetFindings,
  octet-toolchain,
  octetToolchainAdmitted,
  cairn-validator,
  cairnValidator,
  valence-src,
  basalt-src,
  doltlite-src,
  doltliteSourceAdmitted,
  doltliteOracle,
  artifactSource,
  boundedExecRepository,
  boundedExecRevision,
  hardenedWasmtimeSource,
  mantleWasmVerifierSource,
  choregraphSource,
  worldSnapshotSources,
  executableExtentSource,
  mantleExecutableExtentFixtureBindings,
  kamaciteSource,
  schemaMigrationSource,
  transactionalReconciliationSource,
  transactionalReconciliationRid,
  dependencyAudit,
  fastpathQuint,
  featureMatrix,
  fluxProfilerCli,
  chaosControlGuest,
  tpm2SealedIdentity,
}:
let
  mergeDisjoint =
    modules:
    builtins.foldl' (
      acc: entry:
      let
        duplicates = builtins.filter (name: builtins.hasAttr name acc) (builtins.attrNames entry.checks);
      in
      assert pkgs.lib.assertMsg (duplicates == [ ])
        "nix/checks/${entry.name}.nix defines duplicate check attribute(s): ${builtins.concatStringsSep ", " duplicates}";
      acc // entry.checks
    ) { } modules;

  noStdKernelsChecks = import ./no-std-kernels.nix {
    inherit
      pkgs
      system
      unit2nix
      ws
      mkUnit2nixWorkspace
      sourceForConfigChecks
      ;
  };

  # Derive the 17 Tier-1 no_std kernel crate names from `no-std-kernels.nix` keys (lazy: no
  # derivation or plan assertion is forced by `builtins.attrNames`).
  noStdKernelNames = map (pkgs.lib.removeSuffix "-no-std") (
    builtins.filter (name: name != "molten-core-no-std") (builtins.attrNames noStdKernelsChecks)
  );

  coreChecks = import ./core.nix {
    inherit
      pkgs
      system
      onixpkgs
      rustToolchain
      targetTriple
      rustLibDir
      ws
      releasePolicyWs
      mkUnit2nixWorkspace
      mkUnit2nixRust
      kacheCacheDir
      kacheKeySalt
      moltenPkg
      moltenOwnedCrates
      moltenRootTestBinaries
      moltenTestBinaries
      noStdKernelNames
      sourceForConfigChecks
      startupBindingSource
      startupSourceBinding
      octet-toolchain
      dependencyAudit
      fastpathQuint
      doltlite-src
      doltliteSourceAdmitted
      doltliteOracle
      ;
  };

  octetCairnChecks = import ./octet-cairn.nix {
    inherit
      pkgs
      system
      sourceForConfigChecks
      workspacePackageNames
      workspaceOctetFindings
      octet-toolchain
      octetToolchainAdmitted
      cairnValidator
      artifactSource
      executableExtentSource
      choregraphSource
      kamaciteSource
      worldSnapshotSources
      basalt-src
      ;
  };

  vmTestsChecks = import ./vm-tests.nix {
    inherit
      pkgs
      nixpkgs
      system
      self
      moltenPkg
      nickelPackage
      sourceForConfigChecks
      startupSourceBinding
      moltenVmNodeModule
      ;
  };

  policyAndDocsChecks = import ./policy-and-docs.nix {
    inherit
      pkgs
      rustToolchain
      rustLibDir
      nickelPackage
      moltenPkg
      releasePolicyPkg
      moltenTestBinaries
      sourceForConfigChecks
      cairn-validator
      octet-toolchain
      valence-src
      basalt-src
      artifactSource
      boundedExecRepository
      boundedExecRevision
      hardenedWasmtimeSource
      mantleWasmVerifierSource
      choregraphSource
      worldSnapshotSources
      executableExtentSource
      mantleExecutableExtentFixtureBindings
      schemaMigrationSource
      transactionalReconciliationSource
      transactionalReconciliationRid
      ;
  };

  featureMatrixChecks = import ./feature-matrix.nix {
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
  };
in
mergeDisjoint [
  {
    name = "core";
    checks = coreChecks;
  }
  {
    name = "no-std-kernels";
    checks = noStdKernelsChecks;
  }
  {
    name = "octet-cairn";
    checks = octetCairnChecks;
  }
  {
    name = "vm-tests";
    checks = vmTestsChecks;
  }
  {
    name = "policy-and-docs";
    checks = policyAndDocsChecks;
  }
  {
    name = "feature-matrix";
    checks = featureMatrixChecks;
  }
]
