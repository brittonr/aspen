# Live Raft coordination for one member of a static three-voter `molten.live-cohort.v1` cohort, beside
# `nixosModules.molten`. Each authority start lowers and signs a fresh grant (24 h at most) in the state
# root; the daily timer restarts that unit. Nothing here admits production: without an operator-selected
# production-admission source every consumer keeps the bound denial.
{
  config,
  lib,
  pkgs,
  ...
}:

let
  cfg = config.services.molten-coordination;
  node = config.services.molten;
  state = node.stateDir;
  molten = "${cfg.package}/bin/molten";
  esc = lib.escapeShellArg;
  artifacts = "/run/molten-artifacts/molten-coordination-authority";
  admission = cfg.productionAdmission;
  admissionInputs = [
    admission.environment
    admission.policyFile
    admission.environmentFile
    admission.approvalFile
  ];
  admissionSelected = lib.all (value: value != null) admissionInputs;
  admissionDir = "${state}/production-admission";
  admissionSelection = "${state}/production-admission.json";
  selectionFile = pkgs.writeText "molten-production-admission-selection.json" (
    builtins.toJSON {
      schema = "molten.production-admission-selection.v1";
      inherit (admission) environment;
    }
  );
  # The root's grant-bound authority: `reliability provision` and `service init` refuse to replace it.
  grantBound =
    map (name: "${state}/identity/${name}") [
      "coordination-operator.json"
      "coordination-policy.json"
      "coordination-grant.json"
      "coordination-probe.json"
    ]
    ++ [ "${state}/coordination-bootstrap.preserves" ];
  installedTransportKey = "${state}/identity/transport-key.json";
  keysScript = pkgs.writeShellScript "molten-cohort-keys" ''
    set -euo pipefail
    install -d -m 0700 -o molten -g molten ${esc cfg.keysDir} ${esc "${cfg.keysDir}/public"}
    install -m 0400 -o molten -g molten ${esc cfg.operatorKeyFile} ${esc "${cfg.keysDir}/operator.key"}
    install -m 0400 -o molten -g molten ${esc cfg.probeKeyFile} ${esc "${cfg.keysDir}/probe.key"}
    install -m 0400 -o molten -g molten ${esc cfg.transportKeyFile} ${esc "${cfg.keysDir}/transport.key"}
    install -m 0444 -o molten -g molten ${esc "${cfg.publicKeysFile}"} ${esc "${cfg.keysDir}/public/keys.json"}
  '';

  admissionScript =
    if admissionSelected then
      ''
        install -d -m 0700 ${esc admissionDir}
        install -m 0600 ${esc "${admission.policyFile}"} ${esc "${admissionDir}/policy.preserves"}
        install -m 0600 ${esc "${admission.environmentFile}"} ${esc "${admissionDir}/environment.json"}
        install -m 0600 ${esc "${admission.approvalFile}"} ${esc "${admissionDir}/approval.json"}
        install -m 0600 ${selectionFile} ${esc admissionSelection}
      ''
    else
      ''
        # No selection: retire any earlier one so the service keeps the bound denial.
        rm -f ${esc admissionSelection}
        rm -f ${
          lib.concatMapStringsSep " " (name: esc "${admissionDir}/${name}") [
            "policy.preserves"
            "environment.json"
            "approval.json"
          ]
        }
        if [ -d ${esc admissionDir} ]; then rmdir ${esc admissionDir}; fi
      '';

  authorityScript = pkgs.writeShellScript "molten-coordination-authority" ''
    set -euo pipefail
    out=${esc artifacts}
    # Every start issues a fresh grant. The transport key and the Raft durable state are kept.
    rm -f ${lib.concatMapStringsSep " " esc grantBound}
    ${molten} reliability live-authority --cohort ${esc "${cfg.cohortFile}"} --keys ${esc cfg.keysDir} \
      --node ${esc cfg.member} --out "$out"
    ${molten} reliability provision --state-root ${esc state} --operator-key "$out/operator-key.json" \
      --policy "$out/policy.json" --grant "$out/grant.json" --probe-key "$out/probe-key.json"
    if [ ! -e ${esc installedTransportKey} ]; then
      ${molten} reliability transport-key --state-root ${esc state} --key "$out/transport-key.json"
    elif ! cmp -s ${esc installedTransportKey} "$out/transport-key.json"; then
      echo "installed transport key differs from this member's configured key; rotation needs operator removal" >&2
      exit 1
    fi
    rm -f "$out/operator-key.json" "$out/probe-key.json" "$out/transport-key.json"
    ${admissionScript}
    # Coordination admits the node daemon's current health receipt, which `node status` writes.
    ${molten} node status --state-root ${esc state}
    ${molten} reliability service init --state-root ${esc state}
  '';

  # Copied from nixosModules.molten so both units share one confinement profile.
  hardening = {
    User = "molten";
    Group = "molten";
    WorkingDirectory = state;
    Environment = [ "HOME=${state}" ];
    ReadWritePaths = [ state ];
    ProtectSystem = "strict";
    ProtectHome = true;
    PrivateTmp = true;
    NoNewPrivileges = true;
    RestrictAddressFamilies = [
      "AF_UNIX"
      "AF_INET"
      "AF_INET6"
    ];
  };
  file =
    description:
    lib.mkOption {
      type = lib.types.nullOr lib.types.path;
      default = null;
      inherit description;
    };
  # Secret seeds are runtime paths (for example clan-vars secrets), never Nix path literals that
  # would be copied into the world-readable store.
  secret =
    description:
    lib.mkOption {
      type = lib.types.nullOr (lib.types.strMatching "/.+");
      default = null;
      inherit description;
    };
  declared =
    type: default: description:
    lib.mkOption { inherit type default description; };
  authorityNeeds = [
    "molten.service"
    "molten-cohort-keys.service"
  ];
  serviceNeeds = [
    "molten.service"
    "molten-coordination-authority.service"
  ];
in
{
  options.services.molten-coordination = {
    enable = lib.mkEnableOption "Molten live Raft coordination service beside the node daemon";

    package = lib.mkOption {
      type = lib.types.nullOr lib.types.package;
      default = node.package;
      defaultText = lib.literalExpression "config.services.molten.package";
      description = "Molten runtime binding output. It must be the node daemon's package: source admission measures one executable.";
    };

    member = lib.mkOption {
      type = lib.types.strMatching "[a-z0-9][a-z0-9-]{0,62}";
      example = "britton-desktop";
      description = "This host's member name in the cohort and in the public-key manifest.";
    };

    cohortFile = file "The `molten.live-cohort.v1` document every member and the controller lower identically.";
    operatorKeyFile = secret "Coordination operator seed (JSON array of 32 bytes). Signs this member's policy and grant.";
    probeKeyFile = secret "This member's probe seed (JSON array of 32 bytes).";
    transportKeyFile = secret "This member's transport seed (JSON array of 32 bytes).";
    publicKeysFile = file "The cohort's `onixos.live-public-keys.v1` manifest.";

    keysDir = lib.mkOption {
      type = lib.types.str;
      default = "/run/molten-cohort/keys";
      description = "Runtime key directory `molten-cohort-keys` assembles for `reliability live-authority --keys`.";
    };

    productionAdmission = {
      environment = lib.mkOption {
        type = lib.types.nullOr lib.types.nonEmptyStr;
        default = null;
        example = "onix-home-lan-3vm-v1";
        description = "Declared environment the production-admission selection names. Unset keeps the bound denial.";
      };
      policyFile = file "Canonical packed Preserves policy from `molten consensus production-policy export`.";
      environmentFile = file "The environment declaration JSON whose BLAKE3 the policy binds as its failure model.";
      approvalFile = file "The operator-signed approval envelope.";
    };

    memoryMax = declared lib.types.str "4G" "Declared `MemoryMax=` of the coordination service.";
    tasksMax =
      declared lib.types.ints.positive 1024
        "Declared `TasksMax=` of the coordination service.";
    limitNOFILE =
      declared lib.types.ints.positive 8192
        "Declared `LimitNOFILE=` of the coordination service.";
    renewOnCalendar =
      declared lib.types.str "daily"
        "When to issue a fresh grant. Grants last at most 24 hours.";
  };

  config = lib.mkIf cfg.enable {
    assertions = [
      {
        assertion = node.enable;
        message = "services.molten-coordination needs services.molten: coordination admits the node daemon's startup and health receipts";
      }
      {
        assertion = cfg.package != null && cfg.package == node.package;
        message = "services.molten-coordination.package must be services.molten.package, the one source-admitted binding";
      }
      {
        assertion = lib.all (value: value != null) [
          cfg.cohortFile
          cfg.operatorKeyFile
          cfg.probeKeyFile
          cfg.transportKeyFile
          cfg.publicKeysFile
        ];
        message = "services.molten-coordination needs cohortFile, operatorKeyFile, probeKeyFile, transportKeyFile and publicKeysFile";
      }
      {
        assertion = lib.hasPrefix "/run/" cfg.keysDir;
        message = "services.molten-coordination.keysDir must be under /run so key copies never persist";
      }
      {
        assertion = admissionSelected || lib.all (value: value == null) admissionInputs;
        message = "services.molten-coordination.productionAdmission needs all of environment, policyFile, environmentFile and approvalFile, or none";
      }
    ];

    systemd.services.molten-cohort-keys = {
      description = "Assemble this member's Molten cohort keys";
      requiredBy = [ "molten-coordination-authority.service" ];
      before = [ "molten-coordination-authority.service" ];
      path = [ pkgs.coreutils ];
      serviceConfig = {
        Type = "oneshot";
        RemainAfterExit = true;
        UMask = "0077";
        ExecStart = keysScript;
      };
    };

    systemd.services.molten-coordination-authority = {
      description = "Issue this member's Molten coordination grant and initialize coordination";
      wantedBy = [ "multi-user.target" ];
      requires = authorityNeeds;
      after = authorityNeeds;
      path = [
        pkgs.coreutils
        pkgs.diffutils
      ];
      serviceConfig = hardening // {
        Type = "oneshot";
        RemainAfterExit = true;
        UMask = "0077";
        RuntimeDirectory = "molten-artifacts/molten-coordination-authority";
        RuntimeDirectoryMode = "0700";
        TimeoutStartSec = node.timeoutStartSeconds;
        ExecStart = authorityScript;
      };
    };

    systemd.services.molten-coordination = {
      description = "Molten live Raft coordination service";
      wantedBy = [ "multi-user.target" ];
      requires = serviceNeeds;
      after = serviceNeeds ++ [ "network-online.target" ];
      wants = [ "network-online.target" ];
      # Renewal restarts the authority unit; the running service then restarts on the fresh grant.
      partOf = [ "molten-coordination-authority.service" ];
      serviceConfig = hardening // {
        Type = "simple";
        ExecStart = "${molten} reliability service serve --state-root ${esc state}";
        ExecStop = "${molten} reliability service stop --state-root ${esc state}";
        Restart = "on-failure";
        RestartSec = node.restartSeconds;
        TimeoutStopSec = 30;
        KillMode = "control-group";
        MemoryMax = cfg.memoryMax;
        TasksMax = cfg.tasksMax;
        LimitNOFILE = cfg.limitNOFILE;
      };
    };

    systemd.services.molten-coordination-renew = {
      description = "Renew this member's Molten coordination grant";
      serviceConfig = {
        Type = "oneshot";
        ExecStart = "${config.systemd.package}/bin/systemctl restart molten-coordination-authority.service";
      };
    };

    systemd.timers.molten-coordination-renew = {
      description = "Renew the Molten coordination grant before it expires";
      wantedBy = [ "timers.target" ];
      timerConfig = {
        OnCalendar = cfg.renewOnCalendar;
        Persistent = true;
        AccuracySec = "1min";
      };
    };
  };
}
