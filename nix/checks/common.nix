# Shared test-binary derivation helpers used across check modules and flake ignored-test rails.
{
  pkgs,
  ws,
}:
let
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

  moltenTestBinaries = moltenRootTestBinaries ws;
in
{
  inherit moltenRootTestBinaries moltenTestBinaries;
}
