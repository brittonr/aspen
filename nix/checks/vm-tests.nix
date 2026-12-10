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
}
