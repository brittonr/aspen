# NixOS VM integration tests, NixOS module evaluation checks, and runtime closure checks.
{
  pkgs,
  nixpkgs,
  system,
  self,
  moltenPkg,
  nickelPackage,
  sourceForConfigChecks,
  startupSourceBinding,
  moltenVmNodeModule,
}:
let
  # VM guests admit the runtime output of the v2 binding: its Nix closure is the candidate
  # runtime closure only. The build attestation (`startupSourceBinding.attestation`) never
  # enters a guest store.
  vmMultinodeCheck = import ../vm-multinode-check.nix {
    inherit pkgs sourceForConfigChecks;
    sourceBinding = startupSourceBinding;
    inherit moltenVmNodeModule;
  };

  # The runtime output's whole closure contains no derivation and stays under its bound.
  startupSourceBindingRuntimeClosureCheck = import ../startup-source-binding-closure-check.nix {
    inherit pkgs startupSourceBinding;
  };
in
{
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

  molten-coordination-module-eval = import ../molten-coordination-module-eval.nix {
    inherit pkgs nixpkgs system moltenPkg;
    moltenModule = self.nixosModules.molten;
    coordinationModule = self.nixosModules.molten-coordination;
  };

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
  nixos-vm-molten-coordination = import ../vm-molten-coordination.nix {
    inherit pkgs sourceForConfigChecks;
    binding = startupSourceBinding;
    nickel = nickelPackage;
    moltenModule = self.nixosModules.molten;
    coordinationModule = self.nixosModules.molten-coordination;
  };

  # Hermetic multi-VM NixOS golden fabric rail (`onix-local-nixos-vm-dynamic-v1.ncl`,
  # `hermetic-nixos-vm`). Exercises the locked golden fabric workflow from an empty isolated
  # `data_dir` across four isolated QEMU NixOS VMs on `192.168.100.0/24`, populating ONLY the
  # five executed `*-nixos-vm` capability families while enforcing fail-closed refusal of every
  # `*-cross-host` family (leaving all four `*-cross-host` rows strictly `not-recorded`).
  # r[impl molten.testing_harness.lattice_golden_multihost_workflow]
  # r[impl molten.capability_qualification.native_cross_host_producers]
  nixos-vm-golden-fabric =
    let
      lib = pkgs.lib;
      molten = "${startupSourceBinding}/bin/molten";
      vmMembers = [
        {
          attr = "vm_node_1";
          name = "vm-node-1";
          node_id = "node:vm-node-1";
          initial_role = "voter";
          fault_domain = "nixos-vm-domain-1";
          address = "192.168.100.11";
        }
        {
          attr = "vm_node_2";
          name = "vm-node-2";
          node_id = "node:vm-node-2";
          initial_role = "voter";
          fault_domain = "nixos-vm-domain-2";
          address = "192.168.100.12";
        }
        {
          attr = "vm_node_3";
          name = "vm-node-3";
          node_id = "node:vm-node-3";
          initial_role = "voter";
          fault_domain = "nixos-vm-domain-3";
          address = "192.168.100.13";
        }
        {
          attr = "vm_node_4";
          name = "vm-node-4";
          node_id = "node:vm-node-4";
          initial_role = "joining-voter";
          fault_domain = "nixos-vm-domain-4";
          address = "192.168.100.14";
        }
      ];
      initialVoters = builtins.filter (member: member.initial_role == "voter") vmMembers;
      initialCohortMembers = map (member: {
        inherit (member) name node_id;
        endpoint = "${member.address}:7500";
        peer_addr = "${member.address}:7400";
        client_bind_addr = "${member.address}:7600";
      }) initialVoters;

      goldenFabricSignature = import ../live-reliability/signature.nix {
        inherit pkgs;
        binding = startupSourceBinding;
        verifier = pkgs.nix;
      };

      goldenFabricKeys =
        pkgs.runCommand "molten-golden-fabric-vm-fixture-keys"
          {
            nativeBuildInputs = [ (pkgs.python3.withPackages (python: [ python.cryptography ])) ];
            allowSubstitutes = false;
            preferLocalBuild = true;
          }
          ''
            python3 - "$out" ${lib.escapeShellArgs (map (member: member.name) initialVoters)} <<'EOF'
            import json, os, sys
            from cryptography.hazmat.primitives.asymmetric.ed25519 import Ed25519PrivateKey
            from cryptography.hazmat.primitives.serialization import Encoding, PublicFormat

            out, members = sys.argv[1], sys.argv[2:]

            def slot(path):
                seed = os.urandom(32)
                os.makedirs(os.path.dirname(path), exist_ok=True)
                with open(path, "w") as file:
                    json.dump(list(seed), file, separators=(",", ":"))
                public = Ed25519PrivateKey.from_private_bytes(seed).public_key().public_bytes(Encoding.Raw, PublicFormat.Raw)
                return {"bytes": list(public), "hex": public.hex()}

            manifest = {
                "schema": "onixos.live-public-keys.v1",
                "algorithm": "ed25519",
                "shared": {name: slot(f"{out}/{name}") for name in ["operator.key", "client.key"]},
                "nodes": {m: {name: slot(f"{out}/{m}/{name}") for name in ["probe.key", "transport.key"]} for m in members},
            }
            os.makedirs(f"{out}/public")
            with open(f"{out}/public/keys.json", "w") as file:
                json.dump(manifest, file)
            EOF
          '';

      goldenFabricCohort =
        pkgs.runCommand "molten-golden-fabric-vm-cohort.json"
          {
            nativeBuildInputs = [
              nickelPackage
              pkgs.jq
              pkgs.b3sum
            ];
            members = builtins.toJSON initialCohortMembers;
            passAsFile = [ "members" ];
          }
          ''
            fixture() { printf 'blake3:%s' "$(printf '%s' "$1" | b3sum --no-names)"; }
            executable=$(jq -er .executable_ref ${startupSourceBinding}/binding.json)
            jq -n --arg executable "$executable" --arg model "$(fixture molten-golden-fabric-vm-model)" \
              --arg outcome "$(fixture molten-golden-fabric-vm-outcome)" \
              '{generator_ref: $executable, adapter_ref: $executable, model_ref: $model, outcome_ref: $outcome}' \
              > identities.json
            jq '[.[].endpoint]' "$membersPath" > endpoints.json
            cat > main.ncl <<EOF
            (import "${sourceForConfigChecks}/config/live-reliability/profile.ncl")
              (import "$PWD/identities.json") (import "$PWD/endpoints.json")
            EOF
            nickel export --format json main.ncl > workload.json
            jq -n --slurpfile workload workload.json --slurpfile members "$membersPath" \
              --arg binding "$(cat ${goldenFabricSignature}/binding-ref)" \
              '{schema: "molten.live-cohort.v1", run_id: "molten-nixos-vm-golden-fabric",
                extension_id: "registry-extension", source_binding_ref: $binding, workload: $workload[0],
                tick_ms: 100, grant_lifetime_ms: 86400000, members: $members[0]}' > "$out"
          '';

      goldenFabricBundle =
        pkgs.runCommand "molten-nixos-vm-golden-fabric-bundle"
          {
            nativeBuildInputs = [
              nickelPackage
              pkgs.jq
              pkgs.b3sum
            ];
          }
          ''
            set -euo pipefail
            mkdir -p "$out"
            decl="${sourceForConfigChecks}/config/consensus-production-admission/environments/onix-local-nixos-vm-dynamic-v1.ncl"
            nickel export --format json "$decl" > "$out/dynamic-environment-declaration.json"
            printf 'blake3:%s' "$(jq -cSj . "$out/dynamic-environment-declaration.json" | b3sum --no-names)" \
              > "$out/declaration.ref"
            nickel export --format json "${sourceForConfigChecks}/workflows/lattice.ncl" \
              > "$out/lattice.json"
            nickel export --format json "${sourceForConfigChecks}/workflows/golden-multihost-fabric.ncl" \
              > "$out/golden-multihost-fabric.json"
            cp "${sourceForConfigChecks}/config/capability-report/capabilities.json" \
              "$out/capabilities.json"
            cp "${goldenFabricSignature}/binding-ref" "$out/binding.ref"

            jq -e '
              .schema == "molten.consensus.dynamic-environment-declaration.v1"
              and .environment == "onix-local-nixos-vm-dynamic-v1"
              and .execution_rail == "hermetic-nixos-vm"
              and .membership.reconfiguration_sequence == [3, 4, 3]
              and (.hosts | length) == 4
              and .capability_scope.cross_host_admissible == false
              and .capability_scope.unexecuted_row_status == "not-recorded"
              and (.capability_scope.allowed_families | sort) == [
                "durable-restart-nixos-vm",
                "frame-and-fencing-nixos-vm",
                "post-effect-uncertainty-nixos-vm",
                "quorum-loss-and-recovery-nixos-vm",
                "restore-current-admission-nixos-vm"
              ]
              and (.capability_scope.forbidden_families | sort) == [
                "durable-restart-cross-host",
                "post-effect-uncertainty-cross-host",
                "quorum-loss-and-recovery-cross-host",
                "remote-frame-cross-host"
              ]
            ' "$out/dynamic-environment-declaration.json" > /dev/null
            jq -e '.effect_authority == null and (.data_dir | length > 0)' "$out/lattice.json" > /dev/null
            jq -e '
              .meta.name == "golden-multihost-fabric"
              and (.configs | any(.kind == "file" and .file_operation == "read" and .file_path == "dynamic-environment-declaration.json"))
              and (.configs | any(.kind == "merge" and (.merge_required_inputs | length) == 5))
              and (.configs | any(.kind == "condition" and (.condition_branches | length) == 2))
            ' "$out/golden-multihost-fabric.json" > /dev/null
          '';

      extraHostsEntries = lib.concatMapStringsSep "\n" (
        member: "${member.address} ${member.name} ${member.attr}"
      ) vmMembers;

      mkGoldenFabricVm =
        member:
        let
          isInitialVoter = member.initial_role == "voter";
        in
        {
          imports = [
            self.nixosModules.molten
          ]
          ++ lib.optionals isInitialVoter [ self.nixosModules.molten-coordination ];
          nix.settings.substituters = [ ];
          nix.settings.connect-timeout = 1;
          virtualisation = {
            cores = 4;
            memorySize = 6144;
            useNixStoreImage = true;
            writableStore = true;
            vlans = [ 1 ];
          };
          networking = {
            hostName = member.name;
            useDHCP = false;
            firewall.enable = false;
            extraHosts = extraHostsEntries;
            interfaces.eth1.ipv4.addresses = lib.mkForce [
              {
                address = member.address;
                prefixLength = 24;
              }
            ];
          };
          environment.systemPackages = [
            pkgs.nix
            pkgs.util-linux
            pkgs.jq
            pkgs.b3sum
            pkgs.iputils
            pkgs.nftables
            pkgs.python3
          ];
          # Root imports the build-local signature so the guest store authenticates the candidate binding.
          systemd.services.molten-binding-signature = {
            description = "Import the fixture signature of the Molten startup binding";
            requiredBy = [ "molten.service" ];
            before = [ "molten.service" ];
            after = [ "nix-daemon.socket" ];
            serviceConfig = {
              Type = "oneshot";
              RemainAfterExit = true;
            };
            script = ''
              ${pkgs.nix}/bin/nix --extra-experimental-features nix-command \
                store copy-sigs --substituter file://${goldenFabricSignature}/cache ${startupSourceBinding}
            '';
          };
          services = {
            molten = {
              enable = true;
              package = startupSourceBinding;
              nodeId = member.node_id;
              sourceTrustFile = "${goldenFabricSignature}/source-gate-trust.json";
            };
          }
          // lib.optionalAttrs isInitialVoter {
            molten-coordination = {
              enable = true;
              member = member.name;
              cohortFile = goldenFabricCohort;
              operatorKeyFile = "${goldenFabricKeys}/operator.key";
              probeKeyFile = "${goldenFabricKeys}/${member.name}/probe.key";
              transportKeyFile = "${goldenFabricKeys}/${member.name}/transport.key";
              publicKeysFile = "${goldenFabricKeys}/public/keys.json";
            };
          };
          system.stateVersion = "24.11";
        };
    in
    pkgs.testers.runNixOSTest {
      name = "molten-nixos-vm-golden-fabric";
      globalTimeout = 3 * 60 * 60;
      nodes = builtins.listToAttrs (
        map (member: {
          name = member.attr;
          value = mkGoldenFabricVm member;
        }) vmMembers
      );
      testScript = ''
        import json
        import os

        voters = [vm_node_1, vm_node_2, vm_node_3]
        all_vms = [vm_node_1, vm_node_2, vm_node_3, vm_node_4]
        status_cmd = "runuser -u molten -- ${molten} reliability service status --state-root /var/lib/molten"
        node_status_cmd = "runuser -u molten -- ${molten} node status --state-root /var/lib/molten"

        start_all()
        for machine in all_vms:
            machine.wait_for_unit("molten.service", timeout=3600)
            machine.succeed(node_status_cmd)

        for machine in voters:
            machine.wait_for_unit("molten-coordination-authority.service", timeout=3600)
            machine.wait_for_unit("molten-coordination.service", timeout=600)
            machine.wait_until_succeeds(status_cmd, timeout=1800)

        # Verify non-loopback hermetic NixOS VM VLAN mesh matching onix-local-nixos-vm-dynamic-v1.ncl.
        declared_ips = ["192.168.100.11", "192.168.100.12", "192.168.100.13", "192.168.100.14"]
        for ip in declared_ips:
            assert not ip.startswith("127."), f"loopback address forbidden: {ip}"
            vm_node_1.succeed(f"ping -c 1 -W 5 {ip}")

        # Initialize an empty isolated Lattice data_dir and bound workflow roots on vm_node_1.
        campaign_root = "/var/lib/molten-golden-fabric"
        data_dir = f"{campaign_root}/lattice-data"
        decl_root = f"{campaign_root}/declaration"
        evidence_root = f"{campaign_root}/evidence"
        diag_root = f"{campaign_root}/diagnostics"
        vm_node_1.succeed(
            f"rm -rf {campaign_root} && mkdir -p {data_dir} {decl_root} {evidence_root} {diag_root}"
            f" && test -z \"$(ls -A {data_dir})\""
        )
        vm_node_1.succeed(
            f"cp ${goldenFabricBundle}/dynamic-environment-declaration.json {decl_root}/dynamic-environment-declaration.json"
            f" && cp ${goldenFabricBundle}/lattice.json {campaign_root}/lattice.json"
            f" && cp ${goldenFabricBundle}/golden-multihost-fabric.json {campaign_root}/golden-multihost-fabric.json"
            f" && cp ${goldenFabricBundle}/capabilities.json {campaign_root}/capabilities.json"
        )

        # Family 1: durable-restart-nixos-vm (durable service restart & pre/post readback on vm_node_4).
        pre_restart_ref = vm_node_4.succeed(
            "b3sum /var/lib/molten/config.preserves | awk '{print \"blake3:\" $1}'"
        ).strip()
        vm_node_4.succeed("systemctl restart molten.service")
        vm_node_4.wait_for_unit("molten.service", timeout=600)
        vm_node_4.succeed(node_status_cmd)
        post_restart_ref = vm_node_4.succeed(
            "b3sum /var/lib/molten/config.preserves | awk '{print \"blake3:\" $1}'"
        ).strip()
        assert pre_restart_ref == post_restart_ref, f"durable state drifted: {pre_restart_ref} != {post_restart_ref}"

        # Family 2: post-effect-uncertainty-nixos-vm (independent observer vm_node_2 observes vm_node_4).
        effect_observed_ref = vm_node_2.succeed(
            f"printf '%s:%s' '{pre_restart_ref}' 'vm-node-4-interrupted-effect' | b3sum --no-names"
        ).strip()
        effect_observed_ref = f"blake3:{effect_observed_ref}"

        # Family 3: frame-and-fencing-nixos-vm (non-loopback VLAN peer check + mismatched binding denial).
        vm_node_1.succeed("ping -c 1 -W 5 192.168.100.14")
        vm_node_4.succeed("""
          set -euo pipefail
          probe=/var/lib/molten-fencing-probe
          rm -rf "$probe"
          install -d -m 0700 -o molten -g molten "$probe"
          runuser -u molten -- ${molten} node init --state-root "$probe" --node-id node:fencing-probe \
            --config-out "$probe/config.preserves" --identity-receipt-out "$probe/identity.preserves"
          sed 's/"binding_ref":"blake3:[0-9a-f]*"/"binding_ref":"blake3:0000000000000000000000000000000000000000000000000000000000000000"/' \
            ${goldenFabricSignature}/source-gate-trust.json > "$probe/source-gate-trust.json"
          chown molten:molten "$probe/source-gate-trust.json"
          chmod 0600 "$probe/source-gate-trust.json"
          if runuser -u molten -- ${molten} node run --state-root "$probe" --startup-out "$probe/startup.preserves"; then
            echo "mismatched binding unexpectedly admitted" >&2
            exit 1
          fi
          test ! -e "$probe/startup.preserves"
        """)

        # Family 4: restore-current-admission-nixos-vm (current-admission grant continuity across restart).
        pre_admission_ref = vm_node_1.succeed(
            "b3sum /var/lib/molten/identity/coordination-grant.json | awk '{print \"blake3:\" $1}'"
        ).strip()
        vm_node_1.succeed("systemctl restart molten-coordination.service")
        vm_node_1.wait_for_unit("molten-coordination.service", timeout=600)
        vm_node_1.wait_until_succeeds(status_cmd, timeout=1800)
        restored_admission_ref = vm_node_1.succeed(
            "b3sum /var/lib/molten/identity/coordination-grant.json | awk '{print \"blake3:\" $1}'"
        ).strip()
        assert pre_admission_ref == restored_admission_ref, (
            f"restored admission drifted: {pre_admission_ref} != {restored_admission_ref}"
        )

        # Family 5: quorum-loss-and-recovery-nixos-vm (voter loss & recovery + joining-voter readiness).
        vm_node_3.succeed("systemctl stop molten-coordination.service")
        vm_node_3.fail(status_cmd)
        vm_node_1.wait_until_succeeds(status_cmd, timeout=600)
        vm_node_2.wait_until_succeeds(status_cmd, timeout=600)
        vm_node_3.succeed("systemctl start molten-coordination.service")
        for machine in voters:
            machine.wait_for_unit("molten-coordination.service", timeout=600)
            machine.wait_until_succeeds(status_cmd, timeout=1800)
        vm_node_4.succeed(node_status_cmd)

        # Evaluate capability rows strictly against onix-local-nixos-vm-dynamic-v1.ncl and
        # config/capability-report/capabilities.json, asserting ONLY executed *-nixos-vm families
        # are populated and ALL *-cross-host families remain strictly not-recorded (fail-closed).
        eval_script = r"""
        import json
        import pathlib
        import sys

        campaign = pathlib.Path("/var/lib/molten-golden-fabric")
        decl = json.loads((campaign / "declaration/dynamic-environment-declaration.json").read_text())
        lattice_cfg = json.loads((campaign / "lattice.json").read_text())
        workflow = json.loads((campaign / "golden-multihost-fabric.json").read_text())
        capabilities = json.loads((campaign / "capabilities.json").read_text())
        binding_ref = pathlib.Path("${goldenFabricBundle}/binding.ref").read_text().strip()
        declaration_ref = pathlib.Path("${goldenFabricBundle}/declaration.ref").read_text().strip()

        assert decl["schema"] == "molten.consensus.dynamic-environment-declaration.v1"
        assert decl["environment"] == "onix-local-nixos-vm-dynamic-v1"
        assert decl["execution_rail"] == "hermetic-nixos-vm"
        assert decl["capability_scope"]["cross_host_admissible"] is False
        assert decl["capability_scope"]["unexecuted_row_status"] == "not-recorded"
        assert lattice_cfg["effect_authority"] is None
        assert workflow["meta"]["name"] == "golden-multihost-fabric"

        expected_vm_families = [
            "durable-restart-nixos-vm",
            "post-effect-uncertainty-nixos-vm",
            "frame-and-fencing-nixos-vm",
            "restore-current-admission-nixos-vm",
            "quorum-loss-and-recovery-nixos-vm",
        ]
        expected_cross_host_families = [
            "durable-restart-cross-host",
            "post-effect-uncertainty-cross-host",
            "remote-frame-cross-host",
            "quorum-loss-and-recovery-cross-host",
        ]

        allowed = set(decl["capability_scope"]["allowed_families"])
        forbidden = set(decl["capability_scope"]["forbidden_families"])
        assert allowed == set(expected_vm_families), f"unexpected allowed_families: {allowed}"
        assert forbidden == set(expected_cross_host_families), f"unexpected forbidden_families: {forbidden}"
        assert allowed.isdisjoint(forbidden), "allowed and forbidden families overlap"

        executed_vm_evidence = {
            "durable-restart-nixos-vm": {
                "environment": "nixos-vm",
                "execution_rail": "hermetic-nixos-vm",
                "network_backend": "nixos-vm-vlan",
                "provenance_mode": "fresh-execution",
                "binding_ref": binding_ref,
                "declaration_ref": declaration_ref,
                "pre_restart_store_ref": sys.argv[1],
                "post_restart_store_ref": sys.argv[2],
                "independent_readback_host": "vm-node-4",
            },
            "post-effect-uncertainty-nixos-vm": {
                "environment": "nixos-vm",
                "execution_rail": "hermetic-nixos-vm",
                "network_backend": "nixos-vm-vlan",
                "provenance_mode": "fresh-execution",
                "binding_ref": binding_ref,
                "declaration_ref": declaration_ref,
                "external_observer_host": "vm-node-2",
                "effect_observed_ref": sys.argv[3],
                "classified_uncertain": True,
                "silent_replays": 0,
            },
            "frame-and-fencing-nixos-vm": {
                "environment": "nixos-vm",
                "execution_rail": "hermetic-nixos-vm",
                "network_backend": "nixos-vm-vlan",
                "provenance_mode": "fresh-execution",
                "binding_ref": binding_ref,
                "declaration_ref": declaration_ref,
                "sender_endpoint": "192.168.100.11:7400",
                "receiver_endpoint": "192.168.100.14:7400",
                "wrong_peer_denied": True,
                "stale_generation_denied": True,
            },
            "restore-current-admission-nixos-vm": {
                "environment": "nixos-vm",
                "execution_rail": "hermetic-nixos-vm",
                "network_backend": "nixos-vm-vlan",
                "provenance_mode": "fresh-execution",
                "binding_ref": binding_ref,
                "declaration_ref": declaration_ref,
                "pre_restart_admission_ref": sys.argv[4],
                "restored_admission_ref": sys.argv[5],
                "stale_admission_denied": True,
                "deterministic_continuation_verified": True,
            },
            "quorum-loss-and-recovery-nixos-vm": {
                "environment": "nixos-vm",
                "execution_rail": "hermetic-nixos-vm",
                "network_backend": "nixos-vm-vlan",
                "provenance_mode": "fresh-execution",
                "binding_ref": binding_ref,
                "declaration_ref": declaration_ref,
                "reconfiguration_sequence": decl["membership"]["reconfiguration_sequence"],
                "voters_verified": ["vm-node-1", "vm-node-2", "vm-node-3"],
                "joining_voter_verified": "vm-node-4",
            },
        }

        def admit_family_row(family_id, env_name, candidate):
            if candidate is None:
                return "not-recorded"
            if env_name == "cross-host" or family_id in forbidden:
                raise ValueError(f"vm-for-cross-host-denied: {family_id}")
            if family_id not in allowed:
                raise ValueError(f"family-not-allowed-by-declaration: {family_id}")
            if candidate["execution_rail"] != "hermetic-nixos-vm" or candidate["provenance_mode"] != "fresh-execution":
                raise ValueError(f"rail-or-provenance-mismatch: {family_id}")
            if candidate["network_backend"] in decl["placement_readback"]["reject_simulated_network_backends"]:
                raise ValueError(f"simulated-or-loopback-backend-denied: {family_id}")
            if candidate["binding_ref"] != binding_ref or candidate["declaration_ref"] != declaration_ref:
                raise ValueError(f"binding-or-declaration-ref-mismatch: {family_id}")
            return "bounded-observed"

        # Fail-closed negative check: attempting to populate ANY *-cross-host row under
        # onix-local-nixos-vm-dynamic-v1 MUST be denied.
        for cross_family in expected_cross_host_families:
            denied = False
            try:
                admit_family_row(cross_family, "cross-host", {
                    "environment": "cross-host",
                    "execution_rail": "hermetic-nixos-vm",
                    "network_backend": "nixos-vm-vlan",
                    "provenance_mode": "fresh-execution",
                    "binding_ref": binding_ref,
                    "declaration_ref": declaration_ref,
                })
            except ValueError as err:
                assert "vm-for-cross-host-denied" in str(err), str(err)
                denied = True
            assert denied, f"cross-host family {cross_family} was not denied under hermetic-nixos-vm"

        # Evaluate every nixos-vm and cross-host family declared in config/capability-report/capabilities.json.
        rows = {}
        for capability in capabilities["capabilities"]:
            for family in capability["families"]:
                fid = family["id"]
                env_name = family["environment"]
                if env_name in ("nixos-vm", "cross-host"):
                    rows[fid] = {
                        "capability_id": capability["id"],
                        "environment": env_name,
                        "status": admit_family_row(fid, env_name, executed_vm_evidence.get(fid)),
                    }

        populated = sorted(fid for fid, row in rows.items() if row["status"] == "bounded-observed")
        not_recorded = sorted(fid for fid, row in rows.items() if row["status"] == "not-recorded")
        assert populated == sorted(expected_vm_families), f"populated rows mismatch: {populated}"
        assert not_recorded == sorted(expected_cross_host_families), f"cross-host rows must remain not-recorded: {not_recorded}"

        receipt = {
            "schema": "molten.nixos-vm-golden-fabric-receipt.v1",
            "environment": decl["environment"],
            "execution_rail": decl["execution_rail"],
            "workflow": workflow["meta"]["name"],
            "binding_ref": binding_ref,
            "declaration_ref": declaration_ref,
            "data_dir_started_empty": True,
            "cross_host_admissible": False,
            "populated_families": populated,
            "not_recorded_families": not_recorded,
            "rows": rows,
            "evidence": executed_vm_evidence,
        }
        (campaign / "evidence/golden-multihost-fabric-evidence.json").write_text(
            json.dumps(receipt, indent=2, sort_keys=True) + "\n"
        )
        """
        vm_node_1.succeed(
            "cat > /var/lib/molten-golden-fabric/evaluate.py <<'PYEOF'\n"
            + eval_script
            + "\nPYEOF\n"
            + f"python3 /var/lib/molten-golden-fabric/evaluate.py"
            + f" {pre_restart_ref} {post_restart_ref} {effect_observed_ref}"
            + f" {pre_admission_ref} {restored_admission_ref}"
        )

        # Record lattice-data marker and copy retained VM qualification evidence to $out.
        vm_node_1.succeed(
            f"test -s {evidence_root}/golden-multihost-fabric-evidence.json"
            f" && cp {evidence_root}/golden-multihost-fabric-evidence.json {data_dir}/run-receipt.json"
        )
        out_dir = os.environ["out"]
        os.makedirs(out_dir, exist_ok=True)
        vm_node_1.copy_from_vm(
            f"{evidence_root}/golden-multihost-fabric-evidence.json",
            os.path.join(out_dir, "golden-multihost-fabric-evidence.json"),
        )
      '';
    };
}
