# Evaluation check of `nixosModules.molten-coordination` beside `nixosModules.molten`: a complete
# NixOS configuration evaluates with every required input, each missing or unsafe input is refused,
# and the units carry the declared limits, the node unit's hardening and the daily renewal.
# Evaluation proves no boot, service or quorum; the VM check `nixos-vm-molten-coordination` does.
{
  pkgs,
  nixpkgs,
  system,
  moltenPkg,
  moltenModule,
  coordinationModule,
}:
let
  lib = pkgs.lib;
  coordination = {
    enable = true;
    member = "node-a";
    cohortFile = "/etc/molten/cohort.json";
    operatorKeyFile = "/run/secrets/operator.key";
    probeKeyFile = "/run/secrets/probe.key";
    transportKeyFile = "/run/secrets/transport.key";
    publicKeysFile = "/etc/molten/keys.json";
  };
  selected = {
    environment = "onix-home-lan-3vm-v1";
    policyFile = "/etc/molten/policy.preserves";
    environmentFile = "/etc/molten/environment.json";
  };
  configure =
    nodeSupplied: supplied:
    (nixpkgs.lib.nixosSystem {
      inherit system;
      modules = [
        moltenModule
        coordinationModule
        {
          boot.isContainer = true;
          services.molten = {
            enable = true;
            package = moltenPkg;
            nodeId = "node:node-a";
            sourceTrustFile = "/run/molten/source-gate-trust.json";
          }
          // nodeSupplied;
          services.molten-coordination = coordination // supplied;
          system.stateVersion = "24.11";
        }
      ];
    }).config;
  evaluates =
    nodeSupplied: supplied:
    (builtins.tryEval (configure nodeSupplied supplied).system.build.toplevel.drvPath).success;
  admitted = configure { } { };
  units = admitted.systemd.services;
  serve = units.molten-coordination;
  authority = units.molten-coordination-authority;
  timer = admitted.systemd.timers.molten-coordination-renew;
  copied = [
    "User"
    "Group"
    "WorkingDirectory"
    "ReadWritePaths"
    "ProtectSystem"
    "ProtectHome"
    "PrivateTmp"
    "NoNewPrivileges"
    "RestrictAddressFamilies"
  ];
  sameHardening =
    unit: lib.all (key: unit.serviceConfig.${key} == units.molten.serviceConfig.${key}) copied;
  selectedAuthority =
    (configure { } { productionAdmission = selected; }).systemd.services.molten-coordination-authority;
  stateArg = lib.escapeShellArg "/var/lib/molten";
in
assert evaluates { } { };
assert evaluates { } { productionAdmission = selected; };
assert evaluates { package = moltenPkg // { outputName = "out"; }; } { };
# Partial production-admission selections, a removed approval input, a missing input, a seed given as
# a Nix path literal (which would enter the store), persistent key copies, a second package, a build
# attestation selected as the node package, and a disabled node are refused.
assert !evaluates { } { productionAdmission.environment = selected.environment; };
assert !evaluates { } { productionAdmission = builtins.removeAttrs selected [ "environmentFile" ]; };
assert !evaluates { } { productionAdmission = selected // { approvalFile = "/etc/molten/approval.json"; }; };
assert !evaluates { } { cohortFile = null; };
assert !evaluates { } { operatorKeyFile = null; };
assert !evaluates { } { probeKeyFile = ./molten-coordination-module-eval.nix; };
assert !evaluates { } { keysDir = "/var/lib/molten-cohort/keys"; };
assert !evaluates { } { package = pkgs.hello; };
assert !evaluates { package = moltenPkg // { outputName = "attestation"; }; } { };
assert !evaluates { enable = false; } { };
assert !evaluates { } { member = "Node_A"; };
assert serve.serviceConfig.MemoryMax == "4G";
assert serve.serviceConfig.TasksMax == 1024;
assert serve.serviceConfig.LimitNOFILE == 8192;
assert
  serve.serviceConfig.ExecStart
  == "${moltenPkg}/bin/molten reliability service serve --state-root ${stateArg}";
assert
  serve.serviceConfig.ExecStop
  == "${moltenPkg}/bin/molten reliability service stop --state-root ${stateArg}";
assert sameHardening serve;
assert sameHardening authority;
assert lib.all (unit: lib.elem unit serve.requires) [
  "molten.service"
  "molten-coordination-authority.service"
];
assert serve.partOf == [ "molten-coordination-authority.service" ];
assert lib.all (unit: lib.elem unit authority.requires) [
  "molten.service"
  "molten-cohort-keys.service"
];
assert authority.serviceConfig.Type == "oneshot";
# The key assembler runs as root so clan-vars secrets can stay root-owned.
assert !(units.molten-cohort-keys.serviceConfig ? User);
assert timer.timerConfig.OnCalendar == "daily";
assert lib.elem "timers.target" timer.wantedBy;
# Selecting production admission changes only what the authority unit installs.
assert selectedAuthority.serviceConfig.ExecStart != authority.serviceConfig.ExecStart;
assert
  lib.removeAttrs selectedAuthority.serviceConfig [ "ExecStart" ]
  == lib.removeAttrs authority.serviceConfig [ "ExecStart" ];
pkgs.runCommand "molten-coordination-module-eval" { } ''
  touch "$out"
''
