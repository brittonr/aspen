{ config, lib, pkgs, ... }:

let
  cfg = config.services.molten;
  observerSelected = cfg.linuxObservationSelection != null;
  state = cfg.stateDir;
  evidence = "${state}/evidence";
  startScript = pkgs.writeShellScript "molten-start" ''
    set -euo pipefail
    install -d -m 0700 ${lib.escapeShellArg state}
    install -d -m 0700 ${lib.escapeShellArg evidence}
    if [ ! -f ${lib.escapeShellArg "${state}/config.preserves"} ]; then
      ${lib.escapeShellArg cfg.package}/bin/molten node init \
        --state-root ${lib.escapeShellArg state} \
        --node-id ${lib.escapeShellArg cfg.nodeId} \
        --config-out ${lib.escapeShellArg "${evidence}/node-config.preserves"} \
        --identity-receipt-out ${lib.escapeShellArg "${evidence}/identity.preserves"}
    fi
    install -m 0600 ${lib.escapeShellArg cfg.sourceTrustFile} ${lib.escapeShellArg "${state}/source-gate-trust.json"}
    ${lib.escapeShellArg cfg.package}/bin/molten node run \
      --state-root ${lib.escapeShellArg state} \
      --unclean-restart ${cfg.uncleanRestart} \
      --startup-out ${lib.escapeShellArg "${evidence}/startup.preserves"}
  '';
  # Relative to the state root, as `node serve --stop-marker` requires.
  stopMarker = "stop";
  serveCommand = lib.concatStringsSep " " (
    [
      "${lib.escapeShellArg cfg.package}/bin/molten node serve"
      "--state-root ${lib.escapeShellArg state}"
      "--max-ticks ${toString cfg.maxTicks}"
      "--tick-interval-ms ${toString cfg.tickIntervalMs}"
      "--stop-marker ${stopMarker}"
      "--max-requests-per-tick ${toString cfg.maxRequestsPerTick}"
      "--receipt-out ${lib.escapeShellArg "${evidence}/service.preserves"}"
    ]
    ++ lib.optional observerSelected "--linux-observation-selection=${lib.escapeShellArg cfg.linuxObservationSelection}"
  );
  # One bounded serve run. A run that fails while the stop marker exists lost the shutdown race
  # (for example its source verifier lost nix-daemon): the loop then ends cleanly, not as a failure.
  serveOnce = ''
    status=0
    ${serveCommand} || status=$?
    if [ "$status" -ne 0 ]; then
      if [ -e ${lib.escapeShellArg "${state}/${stopMarker}"} ]; then
        exit 0
      fi
      exit "$status"
    fi
  '';
  loopScript = pkgs.writeShellScript "molten-bounded-loop" ''
    set -euo pipefail
    rm -f ${lib.escapeShellArg "${state}/${stopMarker}"}
    trap 'touch ${lib.escapeShellArg "${state}/${stopMarker}"}; exit 0' TERM INT
    ${
      if observerSelected then
        serveOnce
      else
        ''
          while [ ! -e ${lib.escapeShellArg "${state}/${stopMarker}"} ]; do
            ${serveOnce}
          done
        ''
    }
  '';
  stopScript = pkgs.writeShellScript "molten-stop" ''
    set -euo pipefail
    touch ${lib.escapeShellArg "${state}/${stopMarker}"}
    # Wait up to 20 s for the loop to end its serve run at the stop marker, so the shutdown below
    # never runs during a tick. MAINPID is unset when the main process has already exited.
    main_pid="''${MAINPID:-}"
    waited=0
    while [ -n "$main_pid" ] && [ "$waited" -lt 200 ] && kill -0 "$main_pid" 2>/dev/null; do
      sleep 0.1
      waited=$((waited + 1))
    done
    ${lib.optionalString (cfg.uncleanRestart == "classify") ''
      # A serve run that ended at the stop marker removed its service lock and let the loop exit.
      # A loop still running, or a lock left behind (the serve was killed, crashed, panicked or
      # failed mid-run, whatever exit status the loop then reported), means the run did not stop
      # in order: do not stamp a clean shutdown over it; the next start classifies it instead.
      if { [ -n "$main_pid" ] && kill -0 "$main_pid" 2>/dev/null; } \
        || [ -e ${lib.escapeShellArg "${state}/control/service/service.lock.preserves"} ]; then
        echo "molten: serve run did not end at the stop marker; the next start classifies the run" >&2
        exit 0
      fi
    ''}
    ${lib.escapeShellArg cfg.package}/bin/molten node stop \
      --state-root ${lib.escapeShellArg state} \
      --shutdown-out ${lib.escapeShellArg "${evidence}/shutdown.preserves"} \
      --receipt-out ${lib.escapeShellArg "${evidence}/shutdown-control.preserves"}
  '';
in
{
  options.services.molten = {
    enable = lib.mkEnableOption "Molten node service";

    package = lib.mkOption {
      type = lib.types.nullOr lib.types.package;
      default = null;
      example = lib.literalExpression "inputs.molten.packages.${pkgs.system}.default";
      description = ''
        Molten package to run. With source admission this is the signed runtime binding
        (`packages.<system>.molten-startup-source-binding`), never its build attestation, which
        stays on the build or approval host. The flake does not assume a nixpkgs package name.
      '';
    };

    nodeId = lib.mkOption {
      type = lib.types.str;
      example = "node:example";
      description = "Node identity used for the first init only.";
    };

    stateDir = lib.mkOption {
      type = lib.types.str;
      default = "/var/lib/molten";
      description = "Absolute state directory owned by the molten service user.";
    };

    sourceTrustFile = lib.mkOption {
      type = lib.types.nullOr lib.types.str;
      default = null;
      example = "/run/secrets/molten-source-gate-trust.json";
      description = ''
        Operator-selected `source-gate-trust.json`. The file is copied into the
        state root at service start. Do not place secret material here; the
        startup source binding is authenticated evidence, not authority.
      '';
    };

    # r[impl linux_ebpf_observability.boundary]
    linuxObservationSelection = lib.mkOption {
      type = lib.types.nullOr lib.types.nonEmptyStr;
      default = null;
      example = "observer-selection.json";
      description = ''
        Select an independently signed observation relative to the state root.
        This runs one bounded serve per explicit start. Each restart needs a
        fresh grant; the unit is not automatically started or restarted.
      '';
    };

    maxTicks = lib.mkOption {
      type = lib.types.ints.positive;
      default = 3600;
      description = "Bounded ticks per control-service run before the supervised loop restarts it.";
    };

    # r[impl molten.node.nixos_service_lifecycle]
    tickIntervalMs = lib.mkOption {
      type = lib.types.ints.between 1 60000;
      default = 5000;
      description = ''
        Wait between idle control-service ticks, in milliseconds. A tick that delivered ingress or
        processed a request does not wait, and pending work or the stop marker ends a wait within
        100 ms. With the default `maxTicks`, one serve run (and its source admission) lasts about
        five hours when idle.
      '';
    };

    uncleanRestart = lib.mkOption {
      type = lib.types.enum [
        "deny"
        "classify"
      ];
      default = "deny";
      description = ''
        How `node run` treats a previous run that has a startup but no clean shutdown receipt
        (power loss, SIGKILL). `deny` refuses the start and leaves recovery to an operator.
        `classify` writes a receipted `node-unclean-run-classification-v1` from state-root evidence
        and starts only when no control request is pending, no job is open and every started
        adapter has a stateless or durable-local crash class; otherwise it denies with a receipt.
        Under `classify` the stop script runs `node stop` only when the loop has exited and the
        serve run removed its service lock; otherwise the run is left for the next start to
        classify. Classification never writes a shutdown receipt.
      '';
    };

    maxRequestsPerTick = lib.mkOption {
      type = lib.types.ints.positive;
      default = 16;
      description = "Bounded control requests processed in one tick.";
    };

    restartSeconds = lib.mkOption {
      type = lib.types.ints.positive;
      default = 5;
      description = "Delay before restarting a failed bounded-loop run.";
    };

    timeoutStartSeconds = lib.mkOption {
      type = lib.types.ints.positive;
      default = 3600;
      description = "Startup budget for source-closure measurement and node startup.";
    };
  };

  config = lib.mkIf cfg.enable {
    assertions = [
      {
        assertion = cfg.package != null;
        message = "services.molten.package must be set to the exact Molten package for the selected profile";
      }
      {
        assertion = cfg.package == null || (cfg.package.outputName or "out") != "attestation";
        message = "services.molten.package must be the runtime binding; the build attestation is never deployed";
      }
      {
        assertion = cfg.sourceTrustFile != null;
        message = "services.molten.sourceTrustFile must select the operator-approved source-gate trust document";
      }
      {
        assertion = lib.hasPrefix "/" cfg.stateDir;
        message = "services.molten.stateDir must be absolute";
      }
    ];

    users.groups.molten = { };
    users.users.molten = {
      isSystemUser = true;
      group = "molten";
      home = cfg.stateDir;
    };

    systemd.services.molten = {
      description = "Molten node (bounded service loop)";
      wantedBy = lib.optional (!observerSelected) "multi-user.target";
      # Source admission uses the nix daemon on every start and serve run; ordering after it keeps it
      # running until the node has stopped. No Requires: without it the source gate fails closed.
      after = [
        "network-online.target"
        "nix-daemon.socket"
        "nix-daemon.service"
      ];
      wants = [ "network-online.target" ];
      restartIfChanged = lib.mkIf observerSelected false;
      path = [ pkgs.coreutils ];
      serviceConfig = {
        Type = "simple";
        User = "molten";
        Group = "molten";
        WorkingDirectory = cfg.stateDir;
        Environment = [ "HOME=${cfg.stateDir}" ];
        ExecStartPre = startScript;
        ExecStart = loopScript;
        ExecStop = stopScript;
        Restart = if observerSelected then "no" else "on-failure";
        RestartSec = cfg.restartSeconds;
        TimeoutStartSec = cfg.timeoutStartSeconds;
        TimeoutStopSec = 30;
        KillMode = "control-group";
        ReadWritePaths = [ cfg.stateDir ];
        ProtectSystem = "strict";
        ProtectHome = true;
        PrivateTmp = true;
        NoNewPrivileges = true;
        RestrictAddressFamilies = [ "AF_UNIX" "AF_INET" "AF_INET6" ];
      } // lib.optionalAttrs (cfg.stateDir == "/var/lib/molten") {
        StateDirectory = "molten";
        StateDirectoryMode = "0700";
      };
    };
  };
}
