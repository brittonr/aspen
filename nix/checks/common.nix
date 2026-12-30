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
      isPreservesShell = dependency: dependency.crateName == "molten-preserves-shell";
      preservesShellWithSeams = withCargoFeatureEnv (
        workspace.workspaceMembers."molten-preserves-shell".build.override (old: {
          dependencies =
            assert pkgs.lib.assertMsg (builtins.any isNodeHost old.dependencies)
              "molten-preserves-shell must depend on molten-node-host";
            map (dependency: if isNodeHost dependency then nodeHostWithSeams else dependency) old.dependencies;
        })
      );
      isProllyMap = dependency: dependency.crateName == "molten-prolly-map";
      prollyMapWithSeams = withCargoFeatureEnv (
        workspace.workspaceMembers."molten-prolly-map".build.override (old: {
          dependencies =
            assert pkgs.lib.assertMsg (builtins.any isNodeHost old.dependencies)
              "molten-prolly-map must depend on molten-node-host";
            assert pkgs.lib.assertMsg (builtins.any isPreservesShell old.dependencies)
              "molten-prolly-map must depend on molten-preserves-shell";
            map (
              dependency:
              if isNodeHost dependency then
                nodeHostWithSeams
              else if isPreservesShell dependency then
                preservesShellWithSeams
              else
                dependency
            ) old.dependencies;
        })
      );
      isWorldOps = dependency: dependency.crateName == "molten-world-ops";
      worldOpsWithSeams = withCargoFeatureEnv (
        workspace.workspaceMembers."molten-world-ops".build.override (old: {
          dependencies =
            assert pkgs.lib.assertMsg (builtins.any isNodeHost old.dependencies)
              "molten-world-ops must depend on molten-node-host";
            assert pkgs.lib.assertMsg (builtins.any isPreservesShell old.dependencies)
              "molten-world-ops must depend on molten-preserves-shell";
            map (
              dependency:
              if isNodeHost dependency then
                nodeHostWithSeams
              else if isPreservesShell dependency then
                preservesShellWithSeams
              else
                dependency
            ) old.dependencies;
        })
      );
      isWorldVerification = dependency: dependency.crateName == "molten-world-verification";
      worldVerificationWithSeams = withCargoFeatureEnv (
        workspace.workspaceMembers."molten-world-verification".build.override (old: {
          dependencies =
            assert pkgs.lib.assertMsg (builtins.any isNodeHost old.dependencies)
              "molten-world-verification must depend on molten-node-host";
            assert pkgs.lib.assertMsg (builtins.any isPreservesShell old.dependencies)
              "molten-world-verification must depend on molten-preserves-shell";
            map (
              dependency:
              if isNodeHost dependency then
                nodeHostWithSeams
              else if isPreservesShell dependency then
                preservesShellWithSeams
              else
                dependency
            ) old.dependencies;
        })
      );
      isLaunchPeering = dependency: dependency.crateName == "molten-launch-peering";
      launchPeeringWithSeams = withCargoFeatureEnv (
        workspace.workspaceMembers."molten-launch-peering".build.override (old: {
          dependencies =
            assert pkgs.lib.assertMsg (builtins.any isNodeHost old.dependencies)
              "molten-launch-peering must depend on molten-node-host";
            assert pkgs.lib.assertMsg (builtins.any isPreservesShell old.dependencies)
              "molten-launch-peering must depend on molten-preserves-shell";
            map (
              dependency:
              if isNodeHost dependency then
                nodeHostWithSeams
              else if isPreservesShell dependency then
                preservesShellWithSeams
              else
                dependency
            ) old.dependencies;
        })
      );
      isWorldCommitMerge = dependency: dependency.crateName == "molten-world-commit-merge";
      worldCommitMergeWithSeams = withCargoFeatureEnv (
        workspace.workspaceMembers."molten-world-commit-merge".build.override (old: {
          dependencies =
            assert pkgs.lib.assertMsg (builtins.any isNodeHost old.dependencies)
              "molten-world-commit-merge must depend on molten-node-host";
            assert pkgs.lib.assertMsg (builtins.any isPreservesShell old.dependencies)
              "molten-world-commit-merge must depend on molten-preserves-shell";
            map (
              dependency:
              if isNodeHost dependency then
                nodeHostWithSeams
              else if isPreservesShell dependency then
                preservesShellWithSeams
              else
                dependency
            ) old.dependencies;
        })
      );
      isRuntimeSupport = dependency: dependency.crateName == "molten-runtime-support";
      runtimeSupportWithSeams = withCargoFeatureEnv (
        workspace.workspaceMembers."molten-runtime-support".build.override (old: {
          dependencies =
            assert pkgs.lib.assertMsg (builtins.any isNodeHost old.dependencies)
              "molten-runtime-support must depend on molten-node-host";
            assert pkgs.lib.assertMsg (builtins.any isPreservesShell old.dependencies)
              "molten-runtime-support must depend on molten-preserves-shell";
            map (
              dependency:
              if isNodeHost dependency then
                nodeHostWithSeams
              else if isPreservesShell dependency then
                preservesShellWithSeams
              else
                dependency
            ) old.dependencies;
        })
      );
      isTransportFabric = dependency: dependency.crateName == "molten-transport-fabric";
      transportFabricWithSeams = withCargoFeatureEnv (
        workspace.workspaceMembers."molten-transport-fabric".build.override (old: {
          dependencies =
            assert pkgs.lib.assertMsg (builtins.any isNodeHost old.dependencies)
              "molten-transport-fabric must depend on molten-node-host";
            assert pkgs.lib.assertMsg (builtins.any isPreservesShell old.dependencies)
              "molten-transport-fabric must depend on molten-preserves-shell";
            map (
              dependency:
              if isNodeHost dependency then
                nodeHostWithSeams
              else if isPreservesShell dependency then
                preservesShellWithSeams
              else
                dependency
            ) old.dependencies;
        })
      );
      isFabricExecution = dependency: dependency.crateName == "molten-fabric-execution";
      fabricExecutionWithSeams = withCargoFeatureEnv (
        workspace.workspaceMembers."molten-fabric-execution".build.override (old: {
          dependencies =
            assert pkgs.lib.assertMsg (builtins.any isNodeHost old.dependencies)
              "molten-fabric-execution must depend on molten-node-host";
            assert pkgs.lib.assertMsg (builtins.any isPreservesShell old.dependencies)
              "molten-fabric-execution must depend on molten-preserves-shell";
            assert pkgs.lib.assertMsg (builtins.any isTransportFabric old.dependencies)
              "molten-fabric-execution must depend on molten-transport-fabric";
            map (
              dependency:
              if isNodeHost dependency then
                nodeHostWithSeams
              else if isPreservesShell dependency then
                preservesShellWithSeams
              else if isTransportFabric dependency then
                transportFabricWithSeams
              else
                dependency
            ) old.dependencies;
        })
      );
      isLocalMaterialization = dependency: dependency.crateName == "molten-local-materialization";
      localMaterializationWithSeams = withCargoFeatureEnv (
        workspace.workspaceMembers."molten-local-materialization".build.override (old: {
          dependencies =
            assert pkgs.lib.assertMsg (builtins.any isNodeHost old.dependencies)
              "molten-local-materialization must depend on molten-node-host";
            assert pkgs.lib.assertMsg (builtins.any isPreservesShell old.dependencies)
              "molten-local-materialization must depend on molten-preserves-shell";
            map (
              dependency:
              if isNodeHost dependency then
                nodeHostWithSeams
              else if isPreservesShell dependency then
                preservesShellWithSeams
              else
                dependency
            ) old.dependencies;
        })
      );
      isDedupe = dependency: dependency.crateName == "molten-dedupe";
      dedupeWithSeams = withCargoFeatureEnv (
        workspace.workspaceMembers."molten-dedupe".build.override (old: {
          dependencies =
            assert pkgs.lib.assertMsg (builtins.any isNodeHost old.dependencies)
              "molten-dedupe must depend on molten-node-host";
            assert pkgs.lib.assertMsg (builtins.any isPreservesShell old.dependencies)
              "molten-dedupe must depend on molten-preserves-shell";
            assert pkgs.lib.assertMsg (builtins.any isLocalMaterialization old.dependencies)
              "molten-dedupe must depend on molten-local-materialization";
            map (
              dependency:
              if isNodeHost dependency then
                nodeHostWithSeams
              else if isPreservesShell dependency then
                preservesShellWithSeams
              else if isLocalMaterialization dependency then
                localMaterializationWithSeams
              else
                dependency
            ) old.dependencies;
        })
      );
      isProfileConfigCore = dependency: dependency.crateName == "molten-profile-config-core";
      profileConfigCoreWithSeams = withCargoFeatureEnv (
        workspace.workspaceMembers."molten-profile-config-core".build.override (old: {
          dependencies =
            assert pkgs.lib.assertMsg (builtins.any isNodeHost old.dependencies)
              "molten-profile-config-core must depend on molten-node-host";
            assert pkgs.lib.assertMsg (builtins.any isPreservesShell old.dependencies)
              "molten-profile-config-core must depend on molten-preserves-shell";
            map (
              dependency:
              if isNodeHost dependency then
                nodeHostWithSeams
              else if isPreservesShell dependency then
                preservesShellWithSeams
              else
                dependency
            ) old.dependencies;
        })
      );
      isProtocolClusterCore = dependency: dependency.crateName == "molten-protocol-cluster-core";
      protocolClusterCoreWithSeams = withCargoFeatureEnv (
        workspace.workspaceMembers."molten-protocol-cluster-core".build.override (old: {
          dependencies =
            assert pkgs.lib.assertMsg (builtins.any isNodeHost old.dependencies)
              "molten-protocol-cluster-core must depend on molten-node-host";
            assert pkgs.lib.assertMsg (builtins.any isPreservesShell old.dependencies)
              "molten-protocol-cluster-core must depend on molten-preserves-shell";
            map (
              dependency:
              if isNodeHost dependency then
                nodeHostWithSeams
              else if isPreservesShell dependency then
                preservesShellWithSeams
              else
                dependency
            ) old.dependencies;
        })
      );
      isEvidenceClusterShell = dependency: dependency.crateName == "molten-evidence-cluster-shell";
      evidenceClusterShellWithSeams = withCargoFeatureEnv (
        workspace.workspaceMembers."molten-evidence-cluster-shell".build.override (old: {
          dependencies =
            assert pkgs.lib.assertMsg (builtins.any isNodeHost old.dependencies)
              "molten-evidence-cluster-shell must depend on molten-node-host";
            assert pkgs.lib.assertMsg (builtins.any isPreservesShell old.dependencies)
              "molten-evidence-cluster-shell must depend on molten-preserves-shell";
            map (
              dependency:
              if isNodeHost dependency then
                nodeHostWithSeams
              else if isPreservesShell dependency then
                preservesShellWithSeams
              else
                dependency
            ) old.dependencies;
        })
      );
      isDistributedMultinodeCore =
        dependency: dependency.crateName == "molten-distributed-multinode-core";
      distributedMultinodeCoreWithSeams = withCargoFeatureEnv (
        workspace.workspaceMembers."molten-distributed-multinode-core".build.override (old: {
          dependencies =
            assert pkgs.lib.assertMsg (builtins.any isNodeHost old.dependencies)
              "molten-distributed-multinode-core must depend on molten-node-host";
            assert pkgs.lib.assertMsg (builtins.any isPreservesShell old.dependencies)
              "molten-distributed-multinode-core must depend on molten-preserves-shell";
            assert pkgs.lib.assertMsg (builtins.any isEvidenceClusterShell old.dependencies)
              "molten-distributed-multinode-core must depend on molten-evidence-cluster-shell";
            map (
              dependency:
              if isNodeHost dependency then
                nodeHostWithSeams
              else if isPreservesShell dependency then
                preservesShellWithSeams
              else if isEvidenceClusterShell dependency then
                evidenceClusterShellWithSeams
              else
                dependency
            ) old.dependencies;
        })
      );
      isServiceHardeningShell =
        dependency: dependency.crateName == "molten-service-hardening-shell";
      serviceHardeningShellWithSeams = withCargoFeatureEnv (
        workspace.workspaceMembers."molten-service-hardening-shell".build.override (old: {
          dependencies =
            assert pkgs.lib.assertMsg (builtins.any isNodeHost old.dependencies)
              "molten-service-hardening-shell must depend on molten-node-host";
            assert pkgs.lib.assertMsg (builtins.any isPreservesShell old.dependencies)
              "molten-service-hardening-shell must depend on molten-preserves-shell";
            assert pkgs.lib.assertMsg (builtins.any isEvidenceClusterShell old.dependencies)
              "molten-service-hardening-shell must depend on molten-evidence-cluster-shell";
            map (
              dependency:
              if isNodeHost dependency then
                nodeHostWithSeams
              else if isPreservesShell dependency then
                preservesShellWithSeams
              else if isEvidenceClusterShell dependency then
                evidenceClusterShellWithSeams
              else
                dependency
            ) old.dependencies;
        })
      );
      isRuntimePolicyShell = dependency: dependency.crateName == "molten-runtime-policy-shell";
      runtimePolicyShellWithSeams = withCargoFeatureEnv (
        workspace.workspaceMembers."molten-runtime-policy-shell".build.override (old: {
          dependencies =
            assert pkgs.lib.assertMsg (builtins.any isNodeHost old.dependencies)
              "molten-runtime-policy-shell must depend on molten-node-host";
            assert pkgs.lib.assertMsg (builtins.any isPreservesShell old.dependencies)
              "molten-runtime-policy-shell must depend on molten-preserves-shell";
            assert pkgs.lib.assertMsg (builtins.any isEvidenceClusterShell old.dependencies)
              "molten-runtime-policy-shell must depend on molten-evidence-cluster-shell";
            map (
              dependency:
              if isNodeHost dependency then
                nodeHostWithSeams
              else if isPreservesShell dependency then
                preservesShellWithSeams
              else if isEvidenceClusterShell dependency then
                evidenceClusterShellWithSeams
              else
                dependency
            ) old.dependencies;
        })
      );
      isComputeCapacity = dependency: dependency.crateName == "molten-compute-capacity";
      computeCapacityWithSeams = withCargoFeatureEnv (
        workspace.workspaceMembers."molten-compute-capacity".build.override (old: {
          dependencies =
            assert pkgs.lib.assertMsg (builtins.any isNodeHost old.dependencies)
              "molten-compute-capacity must depend on molten-node-host";
            assert pkgs.lib.assertMsg (builtins.any isPreservesShell old.dependencies)
              "molten-compute-capacity must depend on molten-preserves-shell";
            assert pkgs.lib.assertMsg (builtins.any isTransportFabric old.dependencies)
              "molten-compute-capacity must depend on molten-transport-fabric";
            assert pkgs.lib.assertMsg (builtins.any isLocalMaterialization old.dependencies)
              "molten-compute-capacity must depend on molten-local-materialization";
            map (
              dependency:
              if isNodeHost dependency then
                nodeHostWithSeams
              else if isPreservesShell dependency then
                preservesShellWithSeams
              else if isTransportFabric dependency then
                transportFabricWithSeams
              else if isLocalMaterialization dependency then
                localMaterializationWithSeams
              else
                dependency
            ) old.dependencies;
        })
      );
      isFabricCryptoIdentity = dependency: dependency.crateName == "molten-fabric-crypto-identity";
      fabricCryptoIdentityWithSeams = withCargoFeatureEnv (
        workspace.workspaceMembers."molten-fabric-crypto-identity".build.override (old: {
          dependencies =
            assert pkgs.lib.assertMsg (builtins.any isNodeHost old.dependencies)
              "molten-fabric-crypto-identity must depend on molten-node-host";
            assert pkgs.lib.assertMsg (builtins.any isPreservesShell old.dependencies)
              "molten-fabric-crypto-identity must depend on molten-preserves-shell";
            assert pkgs.lib.assertMsg (builtins.any isTransportFabric old.dependencies)
              "molten-fabric-crypto-identity must depend on molten-transport-fabric";
            map (
              dependency:
              if isNodeHost dependency then
                nodeHostWithSeams
              else if isPreservesShell dependency then
                preservesShellWithSeams
              else if isTransportFabric dependency then
                transportFabricWithSeams
              else
                dependency
            ) old.dependencies;
        })
      );
      isWorldHead = dependency: dependency.crateName == "molten-world-head";
      worldHeadWithSeams = withCargoFeatureEnv (
        workspace.workspaceMembers."molten-world-head".build.override (old: {
          dependencies =
            assert pkgs.lib.assertMsg (builtins.any isNodeHost old.dependencies)
              "molten-world-head must depend on molten-node-host";
            assert pkgs.lib.assertMsg (builtins.any isPreservesShell old.dependencies)
              "molten-world-head must depend on molten-preserves-shell";
            assert pkgs.lib.assertMsg (builtins.any isFabricCryptoIdentity old.dependencies)
              "molten-world-head must depend on molten-fabric-crypto-identity";
            map (
              dependency:
              if isNodeHost dependency then
                nodeHostWithSeams
              else if isPreservesShell dependency then
                preservesShellWithSeams
              else if isFabricCryptoIdentity dependency then
                fabricCryptoIdentityWithSeams
              else
                dependency
            ) old.dependencies;
        })
      );
      isWorldPromotion = dependency: dependency.crateName == "molten-world-promotion";
      worldPromotionWithSeams = withCargoFeatureEnv (
        workspace.workspaceMembers."molten-world-promotion".build.override (old: {
          dependencies =
            assert pkgs.lib.assertMsg (builtins.any isNodeHost old.dependencies)
              "molten-world-promotion must depend on molten-node-host";
            assert pkgs.lib.assertMsg (builtins.any isPreservesShell old.dependencies)
              "molten-world-promotion must depend on molten-preserves-shell";
            assert pkgs.lib.assertMsg (builtins.any isWorldHead old.dependencies)
              "molten-world-promotion must depend on molten-world-head";
            map (
              dependency:
              if isNodeHost dependency then
                nodeHostWithSeams
              else if isPreservesShell dependency then
                preservesShellWithSeams
              else if isWorldHead dependency then
                worldHeadWithSeams
              else
                dependency
            ) old.dependencies;
        })
      );
      isActions = dependency: dependency.crateName == "molten-actions";
      actionsWithSeams = withCargoFeatureEnv (
        workspace.workspaceMembers."molten-actions".build.override (old: {
          dependencies =
            assert pkgs.lib.assertMsg (builtins.any isNodeHost old.dependencies)
              "molten-actions must depend on molten-node-host";
            assert pkgs.lib.assertMsg (builtins.any isPreservesShell old.dependencies)
              "molten-actions must depend on molten-preserves-shell";
            map (
              dependency:
              if isNodeHost dependency then
                nodeHostWithSeams
              else if isPreservesShell dependency then
                preservesShellWithSeams
              else
                dependency
            ) old.dependencies;
        })
      );
      isCapabilitiesShell = dependency: dependency.crateName == "molten-capabilities-shell";
      capabilitiesShellWithSeams = withCargoFeatureEnv (
        workspace.workspaceMembers."molten-capabilities-shell".build.override (old: {
          dependencies =
            assert pkgs.lib.assertMsg (builtins.any isNodeHost old.dependencies)
              "molten-capabilities-shell must depend on molten-node-host";
            assert pkgs.lib.assertMsg (builtins.any isPreservesShell old.dependencies)
              "molten-capabilities-shell must depend on molten-preserves-shell";
            assert pkgs.lib.assertMsg (builtins.any isActions old.dependencies)
              "molten-capabilities-shell must depend on molten-actions";
            map (
              dependency:
              if isNodeHost dependency then
                nodeHostWithSeams
              else if isPreservesShell dependency then
                preservesShellWithSeams
              else if isActions dependency then
                actionsWithSeams
              else
                dependency
            ) old.dependencies;
        })
      );
      isAuthorityShell = dependency: dependency.crateName == "molten-authority-shell";
      authorityShellWithSeams = withCargoFeatureEnv (
        workspace.workspaceMembers."molten-authority-shell".build.override (old: {
          dependencies =
            assert pkgs.lib.assertMsg (builtins.any isNodeHost old.dependencies)
              "molten-authority-shell must depend on molten-node-host";
            assert pkgs.lib.assertMsg (builtins.any isPreservesShell old.dependencies)
              "molten-authority-shell must depend on molten-preserves-shell";
            assert pkgs.lib.assertMsg (builtins.any isActions old.dependencies)
              "molten-authority-shell must depend on molten-actions";
            map (
              dependency:
              if isNodeHost dependency then
                nodeHostWithSeams
              else if isPreservesShell dependency then
                preservesShellWithSeams
              else if isActions dependency then
                actionsWithSeams
              else
                dependency
            ) old.dependencies;
        })
      );
      isEngineShell = dependency: dependency.crateName == "molten-engine-shell";
      engineShellWithSeams = withCargoFeatureEnv (
        workspace.workspaceMembers."molten-engine-shell".build.override (old: {
          dependencies =
            assert pkgs.lib.assertMsg (builtins.any isNodeHost old.dependencies)
              "molten-engine-shell must depend on molten-node-host";
            assert pkgs.lib.assertMsg (builtins.any isPreservesShell old.dependencies)
              "molten-engine-shell must depend on molten-preserves-shell";
            assert pkgs.lib.assertMsg (builtins.any isRuntimePolicyShell old.dependencies)
              "molten-engine-shell must depend on molten-runtime-policy-shell";
            map (
              dependency:
              if isNodeHost dependency then
                nodeHostWithSeams
              else if isPreservesShell dependency then
                preservesShellWithSeams
              else if isRuntimePolicyShell dependency then
                runtimePolicyShellWithSeams
              else
                dependency
            ) old.dependencies;
        })
      );
      isPhasesShell = dependency: dependency.crateName == "molten-phases-shell";
      phasesShellWithSeams = withCargoFeatureEnv (
        workspace.workspaceMembers."molten-phases-shell".build.override (old: {
          dependencies =
            assert pkgs.lib.assertMsg (builtins.any isNodeHost old.dependencies)
              "molten-phases-shell must depend on molten-node-host";
            assert pkgs.lib.assertMsg (builtins.any isPreservesShell old.dependencies)
              "molten-phases-shell must depend on molten-preserves-shell";
            assert pkgs.lib.assertMsg (builtins.any isEngineShell old.dependencies)
              "molten-phases-shell must depend on molten-engine-shell";
            map (
              dependency:
              if isNodeHost dependency then
                nodeHostWithSeams
              else if isPreservesShell dependency then
                preservesShellWithSeams
              else if isEngineShell dependency then
                engineShellWithSeams
              else
                dependency
            ) old.dependencies;
        })
      );
      isFabricDurability = dependency: dependency.crateName == "molten-fabric-durability";
      fabricDurabilityWithSeams = withCargoFeatureEnv (
        workspace.workspaceMembers."molten-fabric-durability".build.override (old: {
          features = (old.features or [ ]) ++ [ "test-fixtures" ];
          dependencies =
            assert pkgs.lib.assertMsg (builtins.any isNodeHost old.dependencies)
              "molten-fabric-durability must depend on molten-node-host";
            assert pkgs.lib.assertMsg (builtins.any isPreservesShell old.dependencies)
              "molten-fabric-durability must depend on molten-preserves-shell";
            assert pkgs.lib.assertMsg (builtins.any isTransportFabric old.dependencies)
              "molten-fabric-durability must depend on molten-transport-fabric";
            assert pkgs.lib.assertMsg (builtins.any isLocalMaterialization old.dependencies)
              "molten-fabric-durability must depend on molten-local-materialization";
            map (
              dependency:
              if isNodeHost dependency then
                nodeHostWithSeams
              else if isPreservesShell dependency then
                preservesShellWithSeams
              else if isTransportFabric dependency then
                transportFabricWithSeams
              else if isLocalMaterialization dependency then
                localMaterializationWithSeams
              else
                dependency
            ) old.dependencies;
        })
      );
      isFabricMembership = dependency: dependency.crateName == "molten-fabric-membership";
      fabricMembershipWithSeams = withCargoFeatureEnv (
        workspace.workspaceMembers."molten-fabric-membership".build.override (old: {
          dependencies =
            assert pkgs.lib.assertMsg (builtins.any isNodeHost old.dependencies)
              "molten-fabric-membership must depend on molten-node-host";
            assert pkgs.lib.assertMsg (builtins.any isPreservesShell old.dependencies)
              "molten-fabric-membership must depend on molten-preserves-shell";
            assert pkgs.lib.assertMsg (builtins.any isTransportFabric old.dependencies)
              "molten-fabric-membership must depend on molten-transport-fabric";
            assert pkgs.lib.assertMsg (builtins.any isLocalMaterialization old.dependencies)
              "molten-fabric-membership must depend on molten-local-materialization";
            map (
              dependency:
              if isNodeHost dependency then
                nodeHostWithSeams
              else if isPreservesShell dependency then
                preservesShellWithSeams
              else if isTransportFabric dependency then
                transportFabricWithSeams
              else if isLocalMaterialization dependency then
                localMaterializationWithSeams
              else
                dependency
            ) old.dependencies;
        })
      );
      isFabricTime = dependency: dependency.crateName == "molten-fabric-time";
      fabricTimeWithSeams = withCargoFeatureEnv (
        workspace.workspaceMembers."molten-fabric-time".build.override (old: {
          features = (old.features or [ ]) ++ [ "test-fixtures" ];
          dependencies =
            assert pkgs.lib.assertMsg (builtins.any isNodeHost old.dependencies)
              "molten-fabric-time must depend on molten-node-host";
            assert pkgs.lib.assertMsg (builtins.any isPreservesShell old.dependencies)
              "molten-fabric-time must depend on molten-preserves-shell";
            assert pkgs.lib.assertMsg (builtins.any isTransportFabric old.dependencies)
              "molten-fabric-time must depend on molten-transport-fabric";
            map (
              dependency:
              if isNodeHost dependency then
                nodeHostWithSeams
              else if isPreservesShell dependency then
                preservesShellWithSeams
              else if isTransportFabric dependency then
                transportFabricWithSeams
              else
                dependency
            ) old.dependencies;
        })
      );
      isFabricTransport = dependency: dependency.crateName == "molten-fabric-transport";
      fabricTransportWithSeams = withCargoFeatureEnv (
        workspace.workspaceMembers."molten-fabric-transport".build.override (old: {
          features = (old.features or [ ]) ++ [ "test-fixtures" ];
          dependencies =
            assert pkgs.lib.assertMsg (builtins.any isNodeHost old.dependencies)
              "molten-fabric-transport must depend on molten-node-host";
            assert pkgs.lib.assertMsg (builtins.any isPreservesShell old.dependencies)
              "molten-fabric-transport must depend on molten-preserves-shell";
            assert pkgs.lib.assertMsg (builtins.any isTransportFabric old.dependencies)
              "molten-fabric-transport must depend on molten-transport-fabric";
            map (
              dependency:
              if isNodeHost dependency then
                nodeHostWithSeams
              else if isPreservesShell dependency then
                preservesShellWithSeams
              else if isTransportFabric dependency then
                transportFabricWithSeams
              else
                dependency
            ) old.dependencies;
        })
      );
      isWorldWitness = dependency: dependency.crateName == "molten-world-witness";
      worldWitnessWithSeams = withCargoFeatureEnv (
        workspace.workspaceMembers."molten-world-witness".build.override (old: {
          dependencies =
            assert pkgs.lib.assertMsg (builtins.any isNodeHost old.dependencies)
              "molten-world-witness must depend on molten-node-host";
            assert pkgs.lib.assertMsg (builtins.any isPreservesShell old.dependencies)
              "molten-world-witness must depend on molten-preserves-shell";
            assert pkgs.lib.assertMsg (builtins.any isTransportFabric old.dependencies)
              "molten-world-witness must depend on molten-transport-fabric";
            assert pkgs.lib.assertMsg (builtins.any isFabricTime old.dependencies)
              "molten-world-witness must depend on molten-fabric-time";
            assert pkgs.lib.assertMsg (builtins.any isWorldHead old.dependencies)
              "molten-world-witness must depend on molten-world-head";
            map (
              dependency:
              if isNodeHost dependency then
                nodeHostWithSeams
              else if isPreservesShell dependency then
                preservesShellWithSeams
              else if isTransportFabric dependency then
                transportFabricWithSeams
              else if isFabricTime dependency then
                fabricTimeWithSeams
              else if isWorldHead dependency then
                worldHeadWithSeams
              else
                dependency
            ) old.dependencies;
        })
      );
      isCoordinationDelivery = dependency: dependency.crateName == "molten-coordination-delivery";
      coordinationDeliveryWithSeams = withCargoFeatureEnv (
        workspace.workspaceMembers."molten-coordination-delivery".build.override (old: {
          dependencies =
            assert pkgs.lib.assertMsg (builtins.any isNodeHost old.dependencies)
              "molten-coordination-delivery must depend on molten-node-host";
            assert pkgs.lib.assertMsg (builtins.any isPreservesShell old.dependencies)
              "molten-coordination-delivery must depend on molten-preserves-shell";
            map (
              dependency:
              if isNodeHost dependency then
                nodeHostWithSeams
              else if isPreservesShell dependency then
                preservesShellWithSeams
              else
                dependency
            ) old.dependencies;
        })
      );
      isWorldSnapshot = dependency: dependency.crateName == "molten-world-snapshot";
      worldSnapshotWithSeams = withCargoFeatureEnv (
        workspace.workspaceMembers."molten-world-snapshot".build.override (old: {
          dependencies =
            assert pkgs.lib.assertMsg (builtins.any isNodeHost old.dependencies)
              "molten-world-snapshot must depend on molten-node-host";
            assert pkgs.lib.assertMsg (builtins.any isPreservesShell old.dependencies)
              "molten-world-snapshot must depend on molten-preserves-shell";
            assert pkgs.lib.assertMsg (builtins.any isEngineShell old.dependencies)
              "molten-world-snapshot must depend on molten-engine-shell";
            assert pkgs.lib.assertMsg (builtins.any isLocalMaterialization old.dependencies)
              "molten-world-snapshot must depend on molten-local-materialization";
            assert pkgs.lib.assertMsg (builtins.any isWorldWitness old.dependencies)
              "molten-world-snapshot must depend on molten-world-witness";
            map (
              dependency:
              if isNodeHost dependency then
                nodeHostWithSeams
              else if isPreservesShell dependency then
                preservesShellWithSeams
              else if isEngineShell dependency then
                engineShellWithSeams
              else if isLocalMaterialization dependency then
                localMaterializationWithSeams
              else if isWorldWitness dependency then
                worldWitnessWithSeams
              else
                dependency
            ) old.dependencies;
        })
      );
      isOctet = dependency: dependency.crateName == "molten-octet";
      octetWithSeams = withCargoFeatureEnv (
        workspace.workspaceMembers."molten-octet".build.override (old: {
          features = (old.features or [ ]) ++ [ "test-fixtures" ];
          dependencies =
            assert pkgs.lib.assertMsg (builtins.any isNodeHost old.dependencies)
              "molten-octet must depend on molten-node-host";
            assert pkgs.lib.assertMsg (builtins.any isPreservesShell old.dependencies)
              "molten-octet must depend on molten-preserves-shell";
            map (
              dependency:
              if isNodeHost dependency then
                nodeHostWithSeams
              else if isPreservesShell dependency then
                preservesShellWithSeams
              else
                dependency
            ) old.dependencies;
        })
      );
      isPlayback = dependency: dependency.crateName == "molten-playback";
      playbackWithSeams = withCargoFeatureEnv (
        workspace.workspaceMembers."molten-playback".build.override (old: {
          dependencies =
            assert pkgs.lib.assertMsg (builtins.any isNodeHost old.dependencies)
              "molten-playback must depend on molten-node-host";
            assert pkgs.lib.assertMsg (builtins.any isPreservesShell old.dependencies)
              "molten-playback must depend on molten-preserves-shell";
            map (
              dependency:
              if isNodeHost dependency then
                nodeHostWithSeams
              else if isPreservesShell dependency then
                preservesShellWithSeams
              else
                dependency
            ) old.dependencies;
        })
      );
      isArtifacts = dependency: dependency.crateName == "molten-artifacts";
      artifactsWithSeams = withCargoFeatureEnv (
        workspace.workspaceMembers."molten-artifacts".build.override (old: {
          dependencies =
            assert pkgs.lib.assertMsg (builtins.any isNodeHost old.dependencies)
              "molten-artifacts must depend on molten-node-host";
            assert pkgs.lib.assertMsg (builtins.any isPreservesShell old.dependencies)
              "molten-artifacts must depend on molten-preserves-shell";
            assert pkgs.lib.assertMsg (builtins.any isLocalMaterialization old.dependencies)
              "molten-artifacts must depend on molten-local-materialization";
            map (
              dependency:
              if isNodeHost dependency then
                nodeHostWithSeams
              else if isPreservesShell dependency then
                preservesShellWithSeams
              else if isLocalMaterialization dependency then
                localMaterializationWithSeams
              else
                dependency
            ) old.dependencies;
        })
      );
      isWorldReplay = dependency: dependency.crateName == "molten-world-replay";
      worldReplayWithSeams = withCargoFeatureEnv (
        workspace.workspaceMembers."molten-world-replay".build.override (old: {
          dependencies =
            assert pkgs.lib.assertMsg (builtins.any isNodeHost old.dependencies)
              "molten-world-replay must depend on molten-node-host";
            assert pkgs.lib.assertMsg (builtins.any isPreservesShell old.dependencies)
              "molten-world-replay must depend on molten-preserves-shell";
            assert pkgs.lib.assertMsg (builtins.any isEngineShell old.dependencies)
              "molten-world-replay must depend on molten-engine-shell";
            assert pkgs.lib.assertMsg (builtins.any isWorldCommitMerge old.dependencies)
              "molten-world-replay must depend on molten-world-commit-merge";
            assert pkgs.lib.assertMsg (builtins.any isWorldSnapshot old.dependencies)
              "molten-world-replay must depend on molten-world-snapshot";
            map (
              dependency:
              if isNodeHost dependency then
                nodeHostWithSeams
              else if isPreservesShell dependency then
                preservesShellWithSeams
              else if isEngineShell dependency then
                engineShellWithSeams
              else if isWorldCommitMerge dependency then
                worldCommitMergeWithSeams
              else if isWorldSnapshot dependency then
                worldSnapshotWithSeams
              else
                dependency
            ) old.dependencies;
        })
      );
      isDagSync = dependency: dependency.crateName == "molten-dag-sync";
      dagSyncWithSeams = withCargoFeatureEnv (
        workspace.workspaceMembers."molten-dag-sync".build.override (old: {
          dependencies =
            assert pkgs.lib.assertMsg (builtins.any isNodeHost old.dependencies)
              "molten-dag-sync must depend on molten-node-host";
            assert pkgs.lib.assertMsg (builtins.any isPreservesShell old.dependencies)
              "molten-dag-sync must depend on molten-preserves-shell";
            assert pkgs.lib.assertMsg (builtins.any isTransportFabric old.dependencies)
              "molten-dag-sync must depend on molten-transport-fabric";
            assert pkgs.lib.assertMsg (builtins.any isFabricTransport old.dependencies)
              "molten-dag-sync must depend on molten-fabric-transport";
            assert pkgs.lib.assertMsg (builtins.any isArtifacts old.dependencies)
              "molten-dag-sync must depend on molten-artifacts";
            map (
              dependency:
              if isNodeHost dependency then
                nodeHostWithSeams
              else if isPreservesShell dependency then
                preservesShellWithSeams
              else if isTransportFabric dependency then
                transportFabricWithSeams
              else if isFabricTransport dependency then
                fabricTransportWithSeams
              else if isArtifacts dependency then
                artifactsWithSeams
              else
                dependency
            ) old.dependencies;
        })
      );
      isDescriptor = dependency: dependency.crateName == "molten-descriptor";
      descriptorWithSeams = withCargoFeatureEnv (
        workspace.workspaceMembers."molten-descriptor".build.override (old: {
          dependencies =
            assert pkgs.lib.assertMsg (builtins.any isNodeHost old.dependencies)
              "molten-descriptor must depend on molten-node-host";
            assert pkgs.lib.assertMsg (builtins.any isPreservesShell old.dependencies)
              "molten-descriptor must depend on molten-preserves-shell";
            assert pkgs.lib.assertMsg (builtins.any isArtifacts old.dependencies)
              "molten-descriptor must depend on molten-artifacts";
            map (
              dependency:
              if isNodeHost dependency then
                nodeHostWithSeams
              else if isPreservesShell dependency then
                preservesShellWithSeams
              else if isArtifacts dependency then
                artifactsWithSeams
              else
                dependency
            ) old.dependencies;
        })
      );
      isCells = dependency: dependency.crateName == "molten-cells";
      cellsWithSeams = withCargoFeatureEnv (
        workspace.workspaceMembers."molten-cells".build.override (old: {
          dependencies =
            assert pkgs.lib.assertMsg (builtins.any isNodeHost old.dependencies)
              "molten-cells must depend on molten-node-host";
            assert pkgs.lib.assertMsg (builtins.any isPreservesShell old.dependencies)
              "molten-cells must depend on molten-preserves-shell";
            assert pkgs.lib.assertMsg (builtins.any isActions old.dependencies)
              "molten-cells must depend on molten-actions";
            assert pkgs.lib.assertMsg (builtins.any isDescriptor old.dependencies)
              "molten-cells must depend on molten-descriptor";
            map (
              dependency:
              if isNodeHost dependency then
                nodeHostWithSeams
              else if isPreservesShell dependency then
                preservesShellWithSeams
              else if isActions dependency then
                actionsWithSeams
              else if isDescriptor dependency then
                descriptorWithSeams
              else
                dependency
            ) old.dependencies;
        })
      );
      isFastpathCore = dependency: dependency.crateName == "molten-fastpath-core";
      fastpathCoreWithFixtures = withCargoFeatureEnv (
        workspace.workspaceMembers."molten-fastpath-core".build.override (old: {
          features = (old.features or [ ]) ++ [ "test-fixtures" ];
        })
      );
    in
    (withCargoFeatureEnv (
      (workspace.test.workspaceMembers."molten".build).override (old: {
        buildTests = true;
        features = (old.features or [ ]) ++ [ "test-fixtures" ];
        # molten, molten-preserves-shell, molten-prolly-map, molten-world-ops,
        # molten-world-verification, molten-launch-peering, molten-world-commit-merge,
        # molten-runtime-support, molten-transport-fabric, molten-fabric-execution,
        # molten-local-materialization, molten-dedupe, molten-profile-config-core,
        # molten-protocol-cluster-core, molten-evidence-cluster-shell,
        # molten-distributed-multinode-core, molten-service-hardening-shell,
        # molten-runtime-policy-shell, molten-compute-capacity, molten-fabric-crypto-identity,
        # molten-world-head, molten-world-promotion, molten-world-witness,
        # molten-world-snapshot, molten-world-replay, molten-dag-sync, molten-descriptor, molten-cells, molten-octet, molten-playback, molten-artifacts, molten-coordination-delivery, molten-actions,
        # molten-capabilities-shell, molten-authority-shell, molten-engine-shell,
        # molten-phases-shell, molten-fabric-durability, molten-fabric-membership,
        # molten-fabric-time, and molten-fabric-transport are the only reverse dependencies of
        # molten-node-host (and
        # molten + molten-prolly-map + molten-world-ops +
        # molten-world-verification + molten-launch-peering + molten-world-commit-merge +
        # molten-runtime-support + molten-transport-fabric + molten-fabric-execution +
        # molten-local-materialization + molten-dedupe + molten-profile-config-core +
        # molten-protocol-cluster-core + molten-evidence-cluster-shell +
        # molten-distributed-multinode-core + molten-service-hardening-shell +
        # molten-runtime-policy-shell + molten-compute-capacity + molten-fabric-crypto-identity +
        # molten-world-head + molten-world-promotion + molten-world-witness +
        # molten-world-snapshot + molten-world-replay + molten-dag-sync + molten-descriptor + molten-cells + molten-octet + molten-playback + molten-artifacts + molten-coordination-delivery + molten-actions +
        # molten-capabilities-shell + molten-authority-shell + molten-engine-shell +
        # molten-phases-shell + molten-fabric-durability + molten-fabric-membership +
        # molten-fabric-time + molten-fabric-transport for molten-preserves-shell;
        # molten + molten-distributed-multinode-core + molten-service-hardening-shell +
        # molten-runtime-policy-shell for molten-evidence-cluster-shell; molten +
        # molten-engine-shell for molten-runtime-policy-shell; molten +
        # molten-phases-shell + molten-world-snapshot + molten-world-replay for molten-engine-shell; molten +
        # molten-world-replay for molten-world-commit-merge; molten + molten-world-replay for
        # molten-world-snapshot; molten +
        # molten-fabric-execution + molten-compute-capacity + molten-fabric-crypto-identity +
        # molten-fabric-durability + molten-fabric-membership + molten-fabric-time +
        # molten-fabric-transport + molten-world-witness + molten-dag-sync for molten-transport-fabric; molten +
        # molten-dag-sync for molten-fabric-transport; molten + molten-dag-sync + molten-descriptor for molten-artifacts; molten +
        # molten-dedupe + molten-compute-capacity + molten-fabric-durability +
        # molten-fabric-membership + molten-world-snapshot + molten-artifacts for molten-local-materialization;
        # molten + molten-world-head for molten-fabric-crypto-identity; molten +
        # molten-world-promotion + molten-world-witness for molten-world-head; molten +
        # molten-world-witness for molten-fabric-time; molten + molten-world-snapshot for
        # molten-world-witness; molten + molten-cells + molten-capabilities-shell + molten-authority-shell for
        # molten-actions; molten + molten-cells for molten-descriptor),
        # and molten is the only reverse dependency of
        # molten-fastpath-core, so no second copy of any of them is linked.
        dependencies =
          assert pkgs.lib.assertMsg (builtins.any isNodeHost old.dependencies)
            "molten root tests must depend on molten-node-host";
          assert pkgs.lib.assertMsg (builtins.any isPreservesShell old.dependencies)
            "molten root tests must depend on molten-preserves-shell";
          assert pkgs.lib.assertMsg (builtins.any isProllyMap old.dependencies)
            "molten root tests must depend on molten-prolly-map";
          assert pkgs.lib.assertMsg (builtins.any isWorldOps old.dependencies)
            "molten root tests must depend on molten-world-ops";
          assert pkgs.lib.assertMsg (builtins.any isWorldVerification old.dependencies)
            "molten root tests must depend on molten-world-verification";
          assert pkgs.lib.assertMsg (builtins.any isLaunchPeering old.dependencies)
            "molten root tests must depend on molten-launch-peering";
          assert pkgs.lib.assertMsg (builtins.any isWorldCommitMerge old.dependencies)
            "molten root tests must depend on molten-world-commit-merge";
          assert pkgs.lib.assertMsg (builtins.any isRuntimeSupport old.dependencies)
            "molten root tests must depend on molten-runtime-support";
          assert pkgs.lib.assertMsg (builtins.any isTransportFabric old.dependencies)
            "molten root tests must depend on molten-transport-fabric";
          assert pkgs.lib.assertMsg (builtins.any isFabricExecution old.dependencies)
            "molten root tests must depend on molten-fabric-execution";
          assert pkgs.lib.assertMsg (builtins.any isLocalMaterialization old.dependencies)
            "molten root tests must depend on molten-local-materialization";
          assert pkgs.lib.assertMsg (builtins.any isDedupe old.dependencies)
            "molten root tests must depend on molten-dedupe";
          assert pkgs.lib.assertMsg (builtins.any isProfileConfigCore old.dependencies)
            "molten root tests must depend on molten-profile-config-core";
          assert pkgs.lib.assertMsg (builtins.any isProtocolClusterCore old.dependencies)
            "molten root tests must depend on molten-protocol-cluster-core";
          assert pkgs.lib.assertMsg (builtins.any isEvidenceClusterShell old.dependencies)
            "molten root tests must depend on molten-evidence-cluster-shell";
          assert pkgs.lib.assertMsg (builtins.any isDistributedMultinodeCore old.dependencies)
            "molten root tests must depend on molten-distributed-multinode-core";
          assert pkgs.lib.assertMsg (builtins.any isServiceHardeningShell old.dependencies)
            "molten root tests must depend on molten-service-hardening-shell";
          assert pkgs.lib.assertMsg (builtins.any isRuntimePolicyShell old.dependencies)
            "molten root tests must depend on molten-runtime-policy-shell";
          assert pkgs.lib.assertMsg (builtins.any isComputeCapacity old.dependencies)
            "molten root tests must depend on molten-compute-capacity";
          assert pkgs.lib.assertMsg (builtins.any isFabricCryptoIdentity old.dependencies)
            "molten root tests must depend on molten-fabric-crypto-identity";
          assert pkgs.lib.assertMsg (builtins.any isWorldHead old.dependencies)
            "molten root tests must depend on molten-world-head";
          assert pkgs.lib.assertMsg (builtins.any isWorldPromotion old.dependencies)
            "molten root tests must depend on molten-world-promotion";
          assert pkgs.lib.assertMsg (builtins.any isWorldWitness old.dependencies)
            "molten root tests must depend on molten-world-witness";
          assert pkgs.lib.assertMsg (builtins.any isWorldSnapshot old.dependencies)
            "molten root tests must depend on molten-world-snapshot";
          assert pkgs.lib.assertMsg (builtins.any isWorldReplay old.dependencies)
            "molten root tests must depend on molten-world-replay";
          assert pkgs.lib.assertMsg (builtins.any isDagSync old.dependencies)
            "molten root tests must depend on molten-dag-sync";
          assert pkgs.lib.assertMsg (builtins.any isDescriptor old.dependencies)
            "molten root tests must depend on molten-descriptor";
          assert pkgs.lib.assertMsg (builtins.any isCells old.dependencies)
            "molten root tests must depend on molten-cells";
          assert pkgs.lib.assertMsg (builtins.any isOctet old.dependencies)
            "molten root tests must depend on molten-octet";
          assert pkgs.lib.assertMsg (builtins.any isPlayback old.dependencies)
            "molten root tests must depend on molten-playback";
          assert pkgs.lib.assertMsg (builtins.any isArtifacts old.dependencies)
            "molten root tests must depend on molten-artifacts";
          assert pkgs.lib.assertMsg (builtins.any isCoordinationDelivery old.dependencies)
            "molten root tests must depend on molten-coordination-delivery";
          assert pkgs.lib.assertMsg (builtins.any isActions old.dependencies)
            "molten root tests must depend on molten-actions";
          assert pkgs.lib.assertMsg (builtins.any isCapabilitiesShell old.dependencies)
            "molten root tests must depend on molten-capabilities-shell";
          assert pkgs.lib.assertMsg (builtins.any isAuthorityShell old.dependencies)
            "molten root tests must depend on molten-authority-shell";
          assert pkgs.lib.assertMsg (builtins.any isEngineShell old.dependencies)
            "molten root tests must depend on molten-engine-shell";
          assert pkgs.lib.assertMsg (builtins.any isPhasesShell old.dependencies)
            "molten root tests must depend on molten-phases-shell";
          assert pkgs.lib.assertMsg (builtins.any isFabricDurability old.dependencies)
            "molten root tests must depend on molten-fabric-durability";
          assert pkgs.lib.assertMsg (builtins.any isFabricMembership old.dependencies)
            "molten root tests must depend on molten-fabric-membership";
          assert pkgs.lib.assertMsg (builtins.any isFabricTime old.dependencies)
            "molten root tests must depend on molten-fabric-time";
          assert pkgs.lib.assertMsg (builtins.any isFabricTransport old.dependencies)
            "molten root tests must depend on molten-fabric-transport";
          assert pkgs.lib.assertMsg (builtins.any isFastpathCore old.dependencies)
            "molten root tests must depend on molten-fastpath-core";
          map (
            dependency:
            if isNodeHost dependency then
              nodeHostWithSeams
            else if isPreservesShell dependency then
              preservesShellWithSeams
            else if isProllyMap dependency then
              prollyMapWithSeams
            else if isWorldOps dependency then
              worldOpsWithSeams
            else if isWorldVerification dependency then
              worldVerificationWithSeams
            else if isLaunchPeering dependency then
              launchPeeringWithSeams
            else if isWorldCommitMerge dependency then
              worldCommitMergeWithSeams
            else if isRuntimeSupport dependency then
              runtimeSupportWithSeams
            else if isTransportFabric dependency then
              transportFabricWithSeams
            else if isFabricExecution dependency then
              fabricExecutionWithSeams
            else if isLocalMaterialization dependency then
              localMaterializationWithSeams
            else if isDedupe dependency then
              dedupeWithSeams
            else if isProfileConfigCore dependency then
              profileConfigCoreWithSeams
            else if isProtocolClusterCore dependency then
              protocolClusterCoreWithSeams
            else if isEvidenceClusterShell dependency then
              evidenceClusterShellWithSeams
            else if isDistributedMultinodeCore dependency then
              distributedMultinodeCoreWithSeams
            else if isServiceHardeningShell dependency then
              serviceHardeningShellWithSeams
            else if isRuntimePolicyShell dependency then
              runtimePolicyShellWithSeams
            else if isComputeCapacity dependency then
              computeCapacityWithSeams
            else if isFabricCryptoIdentity dependency then
              fabricCryptoIdentityWithSeams
            else if isWorldHead dependency then
              worldHeadWithSeams
            else if isWorldPromotion dependency then
              worldPromotionWithSeams
            else if isWorldWitness dependency then
              worldWitnessWithSeams
            else if isWorldSnapshot dependency then
              worldSnapshotWithSeams
            else if isWorldReplay dependency then
              worldReplayWithSeams
            else if isDagSync dependency then
              dagSyncWithSeams
            else if isDescriptor dependency then
              descriptorWithSeams
            else if isCells dependency then
              cellsWithSeams
            else if isOctet dependency then
              octetWithSeams
            else if isPlayback dependency then
              playbackWithSeams
            else if isArtifacts dependency then
              artifactsWithSeams
            else if isCoordinationDelivery dependency then
              coordinationDeliveryWithSeams
            else if isActions dependency then
              actionsWithSeams
            else if isCapabilitiesShell dependency then
              capabilitiesShellWithSeams
            else if isAuthorityShell dependency then
              authorityShellWithSeams
            else if isEngineShell dependency then
              engineShellWithSeams
            else if isPhasesShell dependency then
              phasesShellWithSeams
            else if isFabricDurability dependency then
              fabricDurabilityWithSeams
            else if isFabricMembership dependency then
              fabricMembershipWithSeams
            else if isFabricTime dependency then
              fabricTimeWithSeams
            else if isFabricTransport dependency then
              fabricTransportWithSeams
            else if isFastpathCore dependency then
              fastpathCoreWithFixtures
            else
              dependency
          ) old.dependencies;
      })
    )).overrideAttrs (old: {
      # Root Cargo.toml sets `autotests = false` and delegates the 8 CLI integration tests to
      # `crates/molten-cli/Cargo.toml` (which owns `[[bin]] name = "molten"` and
      # `CARGO_BIN_EXE_molten`). buildRustCrate globs `tests/*.rs` and `tests/*/main.rs`
      # regardless of `autotests = false`, so exclude those 8 entrypoints from the root test build.
      preBuild = (old.preBuild or "") + ''
        rm -f \
          tests/cliharness.rs \
          tests/content_replication/main.rs \
          tests/mantlecoordcli.rs \
          tests/outside_in/main.rs \
          tests/risingtidecli.rs \
          tests/worldpromotioncli.rs \
          tests/worldpromotiondenials.rs \
          tests/worldsnapshot.rs
      '';
    });

  moltenFabricCryptoIdentityTestBinaries =
    let
      withCargoFeatureEnv =
        drv:
        drv.overrideAttrs (old: {
          CARGO_CFG_FEATURE = pkgs.lib.concatStringsSep "," old.crateFeatures;
        });
      isNodeHost = dependency: dependency.crateName == "molten-node-host";
      nodeHostWithSeams = withCargoFeatureEnv (
        ws.workspaceMembers."molten-node-host".build.override (old: {
          features = (old.features or [ ]) ++ [ "test-seams" ];
        })
      );
      isPreservesShell = dependency: dependency.crateName == "molten-preserves-shell";
      preservesShellWithSeams = withCargoFeatureEnv (
        ws.workspaceMembers."molten-preserves-shell".build.override (old: {
          dependencies =
            assert pkgs.lib.assertMsg (builtins.any isNodeHost old.dependencies)
              "molten-preserves-shell must depend on molten-node-host";
            map (dependency: if isNodeHost dependency then nodeHostWithSeams else dependency) old.dependencies;
        })
      );
      isTransportFabric = dependency: dependency.crateName == "molten-transport-fabric";
      transportFabricWithSeams = withCargoFeatureEnv (
        ws.workspaceMembers."molten-transport-fabric".build.override (old: {
          dependencies =
            assert pkgs.lib.assertMsg (builtins.any isNodeHost old.dependencies)
              "molten-transport-fabric must depend on molten-node-host";
            assert pkgs.lib.assertMsg (builtins.any isPreservesShell old.dependencies)
              "molten-transport-fabric must depend on molten-preserves-shell";
            map (
              dependency:
              if isNodeHost dependency then
                nodeHostWithSeams
              else if isPreservesShell dependency then
                preservesShellWithSeams
              else
                dependency
            ) old.dependencies;
        })
      );
    in
    withCargoFeatureEnv (
      (ws.test.workspaceMembers."molten-fabric-crypto-identity".build).override (old: {
        buildTests = true;
        dependencies =
          assert pkgs.lib.assertMsg (builtins.any isNodeHost old.dependencies)
            "molten-fabric-crypto-identity tests must depend on molten-node-host";
          assert pkgs.lib.assertMsg (builtins.any isPreservesShell old.dependencies)
            "molten-fabric-crypto-identity tests must depend on molten-preserves-shell";
          assert pkgs.lib.assertMsg (builtins.any isTransportFabric old.dependencies)
            "molten-fabric-crypto-identity tests must depend on molten-transport-fabric";
          map (
            dependency:
            if isNodeHost dependency then
              nodeHostWithSeams
            else if isPreservesShell dependency then
              preservesShellWithSeams
            else if isTransportFabric dependency then
              transportFabricWithSeams
            else
              dependency
          ) old.dependencies;
      })
    );

  moltenTestBinaries = moltenRootTestBinaries ws;
in
{
  inherit moltenRootTestBinaries moltenTestBinaries moltenFabricCryptoIdentityTestBinaries;
}
