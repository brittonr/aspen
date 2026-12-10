# Hermetic Octet (workspace + 19 focused consumer cohorts + nominal domains) and strict Cairn checks.
{
  pkgs,
  system,
  sourceForConfigChecks,
  workspacePackageNames,
  workspaceOctetFindings,
  octet-toolchain,
  octetToolchainAdmitted,
  cairnValidator,
  artifactSource,
  executableExtentSource,
  choregraphSource,
  kamaciteSource,
  worldSnapshotSources,
  basalt-src,
}:
let
  mkFocusedOctetCheck =
    {
      workspace,
      package,
      cargoLock,
    }:
    assert octetToolchainAdmitted;
    (octet-toolchain.lib.mkConsumerCheck {
      inherit system cargoLock;
      src = workspace;
      packages = [ package ];
      cargoExtraArgs = "--all-targets --all-features";
    }).overrideAttrs
      (_previous: {
        DYLINT_RUSTFLAGS = "--deny warnings";
      });

  executableExtentOctetWorkspace = pkgs.runCommand "molten-executable-extent-octet-workspace" { } ''
    mkdir -p \
      "$out/src" \
      "$out/product/molten-core/src"
    cp ${../../checks/executable-extent-octet/Cargo.toml} "$out/Cargo.toml"
    cp ${../../checks/executable-extent-octet/Cargo.lock} "$out/Cargo.lock"
    cp ${../../checks/executable-extent-octet/dylint.toml} "$out/dylint.toml"
    cp ${../../checks/executable-extent-octet/src/lib.rs} "$out/src/lib.rs"
    substituteInPlace "$out/Cargo.toml" \
      --replace-fail 'vendor/executable-extent' '${executableExtentSource}' \
      --replace-fail 'vendor/artifact' '${artifactSource}'
    cp ${../../checks/executable-extent-octet/molten-core.Cargo.toml} \
      "$out/product/molten-core/Cargo.toml"
    cp ${../../checks/executable-extent-octet/molten-core.lib.rs} \
      "$out/product/molten-core/src/lib.rs"
    cp -R ${../../src/executable_extent} "$out/product/executable_extent"
    cp -R ${../../crates/molten-core/src/executable_extent} \
      "$out/product/molten-core/src/executable_extent"
  '';
  fabricExecutionOctetWorkspace = pkgs.runCommand "molten-fabric-execution-octet-workspace" { } ''
    mkdir -p "$out/src"
    cp ${../../checks/fabric-execution-octet/Cargo.toml} "$out/Cargo.toml"
    cp ${../../checks/fabric-execution-octet/Cargo.lock} "$out/Cargo.lock"
    cp ${../../checks/fabric-execution-octet/dylint.toml} "$out/dylint.toml"
    cp ${../../checks/fabric-execution-octet/src/lib.rs} "$out/src/lib.rs"
    cp ${../../checks/fabric-execution-octet/src/fabric.rs} "$out/src/fabric.rs"
    cp -R ${../../crates/molten-core/src/fabric_execution} "$out/src/fabric_execution"
  '';
  nativeSystemExtensionOctetWorkspace =
    pkgs.runCommand "molten-native-system-extension-octet-workspace" { }
      ''
        mkdir -p "$out/src/system_extension"
        cp ${../../checks/native-system-extension-octet/Cargo.toml} "$out/Cargo.toml"
        cp ${../../checks/native-system-extension-octet/Cargo.lock} "$out/Cargo.lock"
        cp ${../../checks/native-system-extension-octet/dylint.toml} "$out/dylint.toml"
        cp ${../../checks/native-system-extension-octet/src/lib.rs} "$out/src/lib.rs"
        cp ${../../checks/native-system-extension-octet/src/system_extension/mod.rs} \
          "$out/src/system_extension/mod.rs"
        mkdir -p "$out/src/system_extension/generation"
        cp ${../../crates/molten-core/src/system_extension/generation/mod.rs} \
          "$out/src/system_extension/generation/mod.rs"
        cp -R ${../../crates/molten-core/src/system_extension/native_host} \
          "$out/src/system_extension/native_host"
        chmod -R u+w "$out/src/system_extension/native_host"
        cp ${../../src/system_extension/native_host/materialization.rs} \
          "$out/src/system_extension/native_host/materialization.rs"
        printf '\nmod materialization;\npub use materialization::*;\n' \
          >> "$out/src/system_extension/native_host/mod.rs"
      '';
  worldCommitOctetWorkspace = pkgs.runCommand "molten-world-commit-octet-workspace" { } ''
    mkdir -p "$out/src"
    cp ${../../checks/world-commit-octet/Cargo.toml} "$out/Cargo.toml"
    cp ${../../checks/world-commit-octet/Cargo.lock} "$out/Cargo.lock"
    cp ${../../checks/world-commit-octet/dylint.toml} "$out/dylint.toml"
    cp ${../../checks/world-commit-octet/src/lib.rs} "$out/src/lib.rs"
    cp -R ${../../crates/molten-core/src/worldcommit} "$out/src/world_commit"
  '';
  worldHeadOctetWorkspace = pkgs.runCommand "molten-world-head-octet-workspace" { } ''
    mkdir -p \
      "$out/src" \
      "$out/vendor/choregraph-history"
    cp ${../../checks/world-head-octet/Cargo.toml} "$out/Cargo.toml"
    cp ${../../checks/world-head-octet/Cargo.lock} "$out/Cargo.lock"
    cp ${../../checks/world-head-octet/dylint.toml} "$out/dylint.toml"
    cp ${../../checks/world-head-octet/src/lib.rs} "$out/src/lib.rs"
    cp ${../../checks/world-head-octet/choregraph-history.Cargo.toml} \
      "$out/vendor/choregraph-history/Cargo.toml"
    cp -R ${choregraphSource}/crates/choregraph-history/src \
      "$out/vendor/choregraph-history/src"
    cp -R ${../../crates/molten-core/src/worldcommit} "$out/src/world_commit"
    cp -R ${../../crates/molten-core/src/world_head} "$out/src/world_head"
  '';
  worldMergeOctetWorkspace = pkgs.runCommand "molten-world-merge-octet-workspace" { } ''
    mkdir -p "$out/src" "$out/vendor/kamacite"
    cp ${../../checks/world-merge-octet/Cargo.toml} "$out/Cargo.toml"
    cp ${../../checks/world-merge-octet/Cargo.lock} "$out/Cargo.lock"
    cp ${../../checks/world-merge-octet/dylint.toml} "$out/dylint.toml"
    cp ${../../checks/world-merge-octet/src/lib.rs} "$out/src/lib.rs"
    cp -R ${kamaciteSource}/. "$out/vendor/kamacite/"
    chmod -R u+w "$out/vendor/kamacite"
    cp ${../../checks/world-merge-octet/kamacite-core.Cargo.toml} \
      "$out/vendor/kamacite/crates/kamacite-core/Cargo.toml"
    cp -R ${../../crates/molten-core/src/worldcommit} "$out/src/world_commit"
    cp -R ${../../crates/molten-core/src/world_head} "$out/src/world_head"
    cp -R ${../../crates/molten-core/src/world_merge} "$out/src/world_merge"
  '';
  worldDistributionOctetWorkspace = pkgs.runCommand "molten-world-distribution-octet-workspace" { } ''
    mkdir -p "$out/src"
    cp ${../../checks/world-distribution-octet/Cargo.toml} "$out/Cargo.toml"
    cp ${../../checks/world-distribution-octet/Cargo.lock} "$out/Cargo.lock"
    cp ${../../checks/world-distribution-octet/dylint.toml} "$out/dylint.toml"
    cp ${../../checks/world-distribution-octet/src/lib.rs} "$out/src/lib.rs"
    cp -R ${../../crates/molten-core/src/content_replication} "$out/src/content_replication"
    cp -R ${../../crates/molten-core/src/dag_sync} "$out/src/dag_sync"
    cp -R ${../../crates/molten-core/src/worldcommit} "$out/src/world_commit"
    cp -R ${../../crates/molten-core/src/world_distribution} "$out/src/world_distribution"
    cp -R ${../../crates/molten-core/src/world_head} "$out/src/world_head"
  '';
  worldPromotionOctetWorkspace = pkgs.runCommand "molten-world-promotion-octet-workspace" { } ''
    mkdir -p "$out/src"
    cp ${../../checks/world-promotion-octet/Cargo.toml} "$out/Cargo.toml"
    cp ${../../checks/world-promotion-octet/Cargo.lock} "$out/Cargo.lock"
    cp ${../../checks/world-promotion-octet/dylint.toml} "$out/dylint.toml"
    cp ${../../checks/world-promotion-octet/src/lib.rs} "$out/src/lib.rs"
    cp -R ${../../crates/molten-core/src/worldcommit} "$out/src/world_commit"
    cp -R ${../../crates/molten-core/src/world_head} "$out/src/world_head"
    cp -R ${../../crates/molten-core/src/world_promotion} "$out/src/world_promotion"
    cp -R ${../../crates/molten-core/src/world_replay} "$out/src/world_replay"
  '';
  worldSnapshotOctetWorkspace = pkgs.runCommand "molten-world-snapshot-octet-workspace" { } ''
    mkdir -p \
      "$out/src" \
      "$out/vendor/molten-core/src" \
      "$out/vendor/chaoscontrol-snapshot-descriptor/src" \
      "$out/vendor/vm-cohort-core/src"
    cp ${../../checks/world-snapshot-octet/Cargo.toml} "$out/Cargo.toml"
    cp ${../../checks/world-snapshot-octet/Cargo.lock} "$out/Cargo.lock"
    cp ${../../checks/world-snapshot-octet/dylint.toml} "$out/dylint.toml"
    cp ${../../checks/world-snapshot-octet/src/lib.rs} "$out/src/lib.rs"
    substituteInPlace "$out/Cargo.toml" \
      --replace-fail '@CHAOSCONTROL_SRC@/crates/chaoscontrol-snapshot-descriptor' \
        'vendor/chaoscontrol-snapshot-descriptor' \
      --replace-fail '@VM_COHORT_SRC@/crates/vm-cohort-core' \
        'vendor/vm-cohort-core'
    cp ${../../checks/world-snapshot-octet/molten-core.Cargo.toml} \
      "$out/vendor/molten-core/Cargo.toml"
    cp ${../../checks/world-snapshot-octet/molten-core.lib.rs} \
      "$out/vendor/molten-core/src/lib.rs"
    cp -R ${../../crates/molten-core/src/worldcommit} \
      "$out/vendor/molten-core/src/worldcommit"
    cp -R ${../../crates/molten-core/src/world_snapshot} \
      "$out/vendor/molten-core/src/world_snapshot"
    cp ${../../checks/world-snapshot-octet/chaoscontrol-snapshot-descriptor.Cargo.toml} \
      "$out/vendor/chaoscontrol-snapshot-descriptor/Cargo.toml"
    cp -R ${worldSnapshotSources.chaoscontrol}/crates/chaoscontrol-snapshot-descriptor/src/. \
      "$out/vendor/chaoscontrol-snapshot-descriptor/src/"
    cp ${worldSnapshotSources.vmCohort}/crates/vm-cohort-core/Cargo.toml \
      "$out/vendor/vm-cohort-core/Cargo.toml"
    cp -R ${worldSnapshotSources.vmCohort}/crates/vm-cohort-core/src/. \
      "$out/vendor/vm-cohort-core/src/"
    cp ${../../src/world_snapshot/chaoscontrol.rs} "$out/src/chaoscontrol.rs"
    cp -R ${../../src/world_snapshot/chaoscontrol} "$out/src/chaoscontrol"
    cp -R ${../../src/world_snapshot/vm} "$out/src/vm"
  '';
  worldBenchmarkOctetWorkspace = pkgs.runCommand "molten-world-benchmark-octet-workspace" { } ''
    mkdir -p "$out/src"
    cp ${../../checks/world-benchmark-octet/Cargo.toml} "$out/Cargo.toml"
    cp ${../../checks/world-benchmark-octet/Cargo.lock} "$out/Cargo.lock"
    cp ${../../checks/world-benchmark-octet/dylint.toml} "$out/dylint.toml"
    cp ${../../checks/world-benchmark-octet/src/lib.rs} "$out/src/lib.rs"
    cp -R ${../../crates/molten-core/src/world_benchmark} "$out/src/world_benchmark"
  '';
  worldAuthorityOctetWorkspace = pkgs.runCommand "molten-world-authority-octet-workspace" { } ''
    mkdir -p "$out/src" "$out/vendor/basalt"
    cp ${../../checks/world-authority-octet/Cargo.toml} "$out/Cargo.toml"
    cp ${../../checks/world-authority-octet/Cargo.lock} "$out/Cargo.lock"
    cp ${../../checks/world-authority-octet/dylint.toml} "$out/dylint.toml"
    cp ${../../checks/world-authority-octet/src/lib.rs} "$out/src/lib.rs"
    cp -R ${../../crates/molten-core/src/world_branch_authority} \
      "$out/src/world_branch_authority"
    cp -R ${basalt-src}/. "$out/vendor/basalt/"
  '';
  worldReplayOctetWorkspace = pkgs.runCommand "molten-world-replay-octet-workspace" { } ''
    mkdir -p "$out/src"
    cp ${../../checks/world-replay-octet/Cargo.toml} "$out/Cargo.toml"
    cp ${../../checks/world-replay-octet/Cargo.lock} "$out/Cargo.lock"
    cp ${../../checks/world-replay-octet/dylint.toml} "$out/dylint.toml"
    cp ${../../checks/world-replay-octet/src/lib.rs} "$out/src/lib.rs"
    cp -R ${../../crates/molten-core/src/worldcommit} "$out/src/world_commit"
    cp -R ${../../crates/molten-core/src/world_replay} "$out/src/world_replay"
  '';
  worldOperatorOctetWorkspace = pkgs.runCommand "molten-world-operator-octet-workspace" { } ''
    mkdir -p "$out/src"
    cp ${../../checks/world-operator-octet/Cargo.toml} "$out/Cargo.toml"
    cp ${../../checks/world-operator-octet/Cargo.lock} "$out/Cargo.lock"
    cp ${../../checks/world-operator-octet/dylint.toml} "$out/dylint.toml"
    cp ${../../checks/world-operator-octet/src/lib.rs} "$out/src/lib.rs"
    cp -R ${../../crates/molten-core/src/world_operator} "$out/src/world_operator"
  '';
  worldFaultsOctetWorkspace = pkgs.runCommand "molten-world-faults-octet-workspace" { } ''
    mkdir -p "$out/src"
    cp ${../../checks/world-faults-octet/Cargo.toml} "$out/Cargo.toml"
    cp ${../../checks/world-faults-octet/Cargo.lock} "$out/Cargo.lock"
    cp ${../../checks/world-faults-octet/dylint.toml} "$out/dylint.toml"
    cp ${../../checks/world-faults-octet/src/lib.rs} "$out/src/lib.rs"
    cp -R ${../../crates/molten-core/src/world_faults} "$out/src/world_faults"
    cp -R ${../../crates/molten-core/src/committed_stream} "$out/src/committed_stream"
    chmod u+w "$out/src/committed_stream/tests/mod.rs"
    cp ${../../checks/world-faults-octet/empty-tests.rs} "$out/src/committed_stream/tests/mod.rs"
    chmod u+w "$out/src/world_faults/tests/mod.rs"
    cp ${../../checks/world-faults-octet/empty-tests.rs} "$out/src/world_faults/tests/mod.rs"
  '';
  worldStateOracleOctetWorkspace = pkgs.runCommand "molten-world-state-oracle-octet-workspace" { } ''
    mkdir -p "$out/src"
    cp ${../../checks/world-state-oracle-octet/Cargo.toml} "$out/Cargo.toml"
    cp ${../../checks/world-state-oracle-octet/Cargo.lock} "$out/Cargo.lock"
    cp ${../../checks/world-state-oracle-octet/dylint.toml} "$out/dylint.toml"
    cp ${../../checks/world-state-oracle-octet/src/lib.rs} "$out/src/lib.rs"
    cp -R ${../../crates/molten-core/src/world_state_oracle} "$out/src/world_state_oracle"
  '';
  prollyMapOctetWorkspace = pkgs.runCommand "molten-prolly-map-octet-workspace" { } ''
    mkdir -p "$out/src"
    cp ${../../checks/prolly-map-octet/Cargo.toml} "$out/Cargo.toml"
    cp ${../../checks/prolly-map-octet/Cargo.lock} "$out/Cargo.lock"
    cp ${../../checks/prolly-map-octet/dylint.toml} "$out/dylint.toml"
    cp ${../../checks/prolly-map-octet/src/lib.rs} "$out/src/lib.rs"
    cp -R ${../../crates/molten-core/src/prolly_map} "$out/src/prolly_map"
    chmod -R u+w "$out/src/prolly_map"
    rm -rf "$out/src/prolly_map/tests"
    mkdir -p "$out/src/prolly_map/tests"
    cp ${../../checks/prolly-map-octet/empty-tests.rs} "$out/src/prolly_map/tests/mod.rs"
  '';
  coordinationDeliveryOctetWorkspace =
    pkgs.runCommand "molten-coordination-delivery-octet-workspace" { }
      ''
        mkdir -p "$out/src"
        cp ${../../checks/coordination-delivery-octet/Cargo.toml} "$out/Cargo.toml"
        cp ${../../checks/coordination-delivery-octet/Cargo.lock} "$out/Cargo.lock"
        cp ${../../checks/coordination-delivery-octet/dylint.toml} "$out/dylint.toml"
        cp ${../../checks/coordination-delivery-octet/src/lib.rs} "$out/src/lib.rs"
        mkdir -p "$out/src/fabric"
        cp ${../../checks/coordination-delivery-octet/src/fabric/mod.rs} \
          "$out/src/fabric/mod.rs"
        cp ${../../checks/coordination-delivery-octet/src/fabric/time.rs} \
          "$out/src/fabric/time.rs"
        cp -R ${../../crates/molten-core/src/coordination_delivery} "$out/src/coordination_delivery"
        chmod -R u+w "$out/src/coordination_delivery"
        rm -rf "$out/src/coordination_delivery/tests.rs"
        cp ${../../checks/coordination-delivery-octet/empty-tests.rs} \
          "$out/src/coordination_delivery/tests.rs"
      '';
  nodeIngressOctetWorkspace = pkgs.runCommand "molten-node-ingress-octet-workspace" { } ''
    mkdir -p "$out/src"
    cp ${../../checks/node-ingress-octet/Cargo.toml} "$out/Cargo.toml"
    cp ${../../checks/node-ingress-octet/Cargo.lock} "$out/Cargo.lock"
    cp ${../../checks/node-ingress-octet/dylint.toml} "$out/dylint.toml"
    cp ${../../checks/node-ingress-octet/src/lib.rs} "$out/src/lib.rs"
    cp -R ${../../crates/molten-core/src/node_ingress} "$out/src/node_ingress"
  '';
  addressableActorOctetWorkspace = pkgs.runCommand "molten-addressable-actor-octet-workspace" { } ''
    mkdir -p "$out/src"
    cp ${../../checks/addressable-actor-octet/Cargo.toml} "$out/Cargo.toml"
    cp ${../../checks/addressable-actor-octet/Cargo.lock} "$out/Cargo.lock"
    cp ${../../checks/addressable-actor-octet/dylint.toml} "$out/dylint.toml"
    cp ${../../checks/addressable-actor-octet/src/lib.rs} "$out/src/lib.rs"
    cp ${../../checks/addressable-actor-octet/src/fabric.rs} "$out/src/fabric.rs"
    mkdir -p "$out/src/system_extension"
    cp ${../../checks/addressable-actor-octet/src/system_extension/mod.rs} \
      "$out/src/system_extension/mod.rs"
    mkdir -p "$out/src/system_extension/generation"
    cp ${../../crates/molten-core/src/system_extension/generation/mod.rs} \
      "$out/src/system_extension/generation/mod.rs"
    cp -R ${../../crates/molten-core/src/addressable_actor} "$out/src/addressable_actor"
    chmod -R u+w "$out/src/addressable_actor"
    rm -rf "$out/src/addressable_actor/tests"
    cp ${../../checks/addressable-actor-octet/empty-tests.rs} \
      "$out/src/addressable_actor/tests.rs"
  '';
in
{
  executable-extent-octet-deny-all = mkFocusedOctetCheck {
    workspace = executableExtentOctetWorkspace;
    package = "molten-executable-extent-octet";
    cargoLock = ../../checks/executable-extent-octet/Cargo.lock;
  };
  fabric-execution-octet-deny-all = mkFocusedOctetCheck {
    workspace = fabricExecutionOctetWorkspace;
    package = "molten-fabric-execution-octet";
    cargoLock = ../../checks/fabric-execution-octet/Cargo.lock;
  };
  native-system-extension-octet-deny-all = mkFocusedOctetCheck {
    workspace = nativeSystemExtensionOctetWorkspace;
    package = "molten-native-system-extension-octet";
    cargoLock = ../../checks/native-system-extension-octet/Cargo.lock;
  };
  world-commit-octet-deny-all = mkFocusedOctetCheck {
    workspace = worldCommitOctetWorkspace;
    package = "molten-world-commit-octet";
    cargoLock = ../../checks/world-commit-octet/Cargo.lock;
  };
  world-head-octet-deny-all = mkFocusedOctetCheck {
    workspace = worldHeadOctetWorkspace;
    package = "molten-world-head-octet";
    cargoLock = ../../checks/world-head-octet/Cargo.lock;
  };
  world-merge-octet-deny-all = mkFocusedOctetCheck {
    workspace = worldMergeOctetWorkspace;
    package = "molten-world-merge-octet";
    cargoLock = ../../checks/world-merge-octet/Cargo.lock;
  };
  world-distribution-octet-deny-all = mkFocusedOctetCheck {
    workspace = worldDistributionOctetWorkspace;
    package = "molten-world-distribution-octet";
    cargoLock = ../../checks/world-distribution-octet/Cargo.lock;
  };
  world-snapshot-octet-deny-all = mkFocusedOctetCheck {
    workspace = worldSnapshotOctetWorkspace;
    package = "molten-world-snapshot-octet";
    cargoLock = ../../checks/world-snapshot-octet/Cargo.lock;
  };
  world-benchmark-octet-deny-all = mkFocusedOctetCheck {
    workspace = worldBenchmarkOctetWorkspace;
    package = "molten-world-benchmark-octet";
    cargoLock = ../../checks/world-benchmark-octet/Cargo.lock;
  };
  world-authority-octet-deny-all = mkFocusedOctetCheck {
    workspace = worldAuthorityOctetWorkspace;
    package = "molten-world-authority-octet";
    cargoLock = ../../checks/world-authority-octet/Cargo.lock;
  };
  world-replay-octet-deny-all = mkFocusedOctetCheck {
    workspace = worldReplayOctetWorkspace;
    package = "molten-world-replay-octet";
    cargoLock = ../../checks/world-replay-octet/Cargo.lock;
  };
  # r[verify molten.world_operator.verification]
  world-operator-octet-deny-all = mkFocusedOctetCheck {
    workspace = worldOperatorOctetWorkspace;
    package = "molten-world-operator-octet";
    cargoLock = ../../checks/world-operator-octet/Cargo.lock;
  };
  # r[verify molten.world_state_oracle.verification]
  world-state-oracle-octet-deny-all = mkFocusedOctetCheck {
    workspace = worldStateOracleOctetWorkspace;
    package = "molten-world-state-oracle-octet";
    cargoLock = ../../checks/world-state-oracle-octet/Cargo.lock;
  };
  # r[verify molten.prolly_map.verification]
  prolly-map-octet-deny-all = mkFocusedOctetCheck {
    workspace = prollyMapOctetWorkspace;
    package = "molten-prolly-map-octet";
    cargoLock = ../../checks/prolly-map-octet/Cargo.lock;
  };
  # r[verify molten.coordination_delivery.final_validation]
  coordination-delivery-octet-deny-all = mkFocusedOctetCheck {
    workspace = coordinationDeliveryOctetWorkspace;
    package = "molten-coordination-delivery-octet";
    cargoLock = ../../checks/coordination-delivery-octet/Cargo.lock;
  };
  node-ingress-octet-deny-all = mkFocusedOctetCheck {
    workspace = nodeIngressOctetWorkspace;
    package = "molten-node-ingress-octet";
    cargoLock = ../../checks/node-ingress-octet/Cargo.lock;
  };
  # r[verify molten.addressable_actor.verification]
  addressable-actor-octet-deny-all = mkFocusedOctetCheck {
    workspace = addressableActorOctetWorkspace;
    package = "molten-addressable-actor-octet";
    cargoLock = ../../checks/addressable-actor-octet/Cargo.lock;
  };
  # r[verify molten.world_faults.verification]
  world-faults-octet-deny-all = mkFocusedOctetCheck {
    workspace = worldFaultsOctetWorkspace;
    package = "molten-world-faults-octet";
    cargoLock = ../../checks/world-faults-octet/Cargo.lock;
  };
  world-promotion-octet-deny-all = mkFocusedOctetCheck {
    workspace = worldPromotionOctetWorkspace;
    package = "molten-world-promotion-octet";
    cargoLock = ../../checks/world-promotion-octet/Cargo.lock;
  };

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
          mkdir -p "$fixture/crates/molten-core/src"
          cp "$src/$core" "$fixture/$core"
          cp "$src/crates/molten-core/src/nominal/"*.rs "$fixture/crates/molten-core/src/"
          cp "$src/dylint.toml" "$fixture/dylint.toml"
          chmod -R u+w "$fixture"
          printf '%s\n' '[package]' 'name = "molten-nominal-check"' \
            'version = "0.0.0"' 'edition = "2024"' '[features]' \
            'default = ["std"]' 'std = []' '[lib]' \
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
            rustc --edition=2024 --cfg 'feature="std"' --crate-type=lib --crate-name nominal_check \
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
}
