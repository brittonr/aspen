{
  pkgs,
  binding,
  sourceForConfigChecks,
  nickel,
  moltenModule,
  coordinationModule,
}:

# Three VMs boot `nixosModules.molten` and `nixosModules.molten-coordination` from one test cohort
# and reach a quorum-ready `reliability service status` on every member. The test also renews a
# grant, loses and regains quorum, and checks the declared limits and copied hardening.
# Fixture only, per operator decision 4 for disposable campaigns: `binding` is the runtime-only
# guest profile, signature.nix signs it with a build-local key, and the cohort keys below are
# generated in the build. None of this is operator trust, production admission or release evidence.
let
  lib = pkgs.lib;
  molten = "${binding}/bin/molten";
  names = [
    "node-a"
    "node-b"
    "node-c"
  ];
  # The test driver numbers node_a, node_b and node_c as 192.168.1.1-3 on the shared VLAN.
  address = index: "192.168.1.${toString (index + 1)}";
  members = lib.imap0 (index: name: {
    inherit name;
    node_id = "node:${name}";
    endpoint = "${address index}:7500";
    peer_addr = "${address index}:7400";
    client_bind_addr = "${address index}:7600";
  }) names;

  signature = import ./live-reliability/signature.nix {
    inherit pkgs binding;
    verifier = pkgs.nix;
  };

  keys =
    pkgs.runCommand "molten-coordination-vm-fixture-keys"
      {
        nativeBuildInputs = [ (pkgs.python3.withPackages (python: [ python.cryptography ])) ];
        allowSubstitutes = false;
        preferLocalBuild = true;
      }
      ''
        python3 - "$out" ${lib.escapeShellArgs names} <<'EOF'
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

  cohort =
    pkgs.runCommand "molten-coordination-vm-cohort.json"
      {
        nativeBuildInputs = [
          nickel
          pkgs.jq
          pkgs.b3sum
        ];
        members = builtins.toJSON members;
        passAsFile = [ "members" ];
      }
      ''
        fixture() { printf 'blake3:%s' "$(printf '%s' "$1" | b3sum --no-names)"; }
        executable=$(jq -er .executable_ref ${binding}/binding.json)
        jq -n --arg executable "$executable" --arg model "$(fixture molten-coordination-vm-model)" \
          --arg outcome "$(fixture molten-coordination-vm-outcome)" \
          '{generator_ref: $executable, adapter_ref: $executable, model_ref: $model, outcome_ref: $outcome}' \
          > identities.json
        jq '[.[].endpoint]' "$membersPath" > endpoints.json
        cat > main.ncl <<EOF
        (import "${sourceForConfigChecks}/config/live-reliability/profile.ncl")
          (import "$PWD/identities.json") (import "$PWD/endpoints.json")
        EOF
        nickel export --format json main.ncl > workload.json
        jq -n --slurpfile workload workload.json --slurpfile members "$membersPath" \
          --arg binding "$(cat ${signature}/binding-ref)" \
          '{schema: "molten.live-cohort.v1", run_id: "molten-coordination-module-vm",
            extension_id: "registry-extension", source_binding_ref: $binding, workload: $workload[0],
            tick_ms: 100, grant_lifetime_ms: 86400000, members: $members[0]}' > "$out"
      '';

  vmNode = name: {
    imports = [
      moltenModule
      coordinationModule
    ];
    nix.settings.substituters = [ ];
    nix.settings.connect-timeout = 1;
    virtualisation = {
      cores = 4;
      memorySize = 6144;
      useNixStoreImage = true;
      writableStore = true;
    };
    networking.firewall.enable = false;
    environment.systemPackages = [
      pkgs.nix
      pkgs.util-linux
    ];
    # Root imports the build-local signature so the guest store authenticates the binding output.
    systemd.services.molten-binding-signature = {
      description = "Import the fixture signature of the Molten binding";
      requiredBy = [ "molten.service" ];
      before = [ "molten.service" ];
      after = [ "nix-daemon.socket" ];
      serviceConfig = {
        Type = "oneshot";
        RemainAfterExit = true;
      };
      script = ''
        ${pkgs.nix}/bin/nix --extra-experimental-features nix-command \
          store copy-sigs --substituter file://${signature}/cache ${binding}
      '';
    };
    services.molten = {
      enable = true;
      package = binding;
      nodeId = "node:${name}";
      sourceTrustFile = "${signature}/source-gate-trust.json";
    };
    services.molten-coordination = {
      enable = true;
      member = name;
      cohortFile = cohort;
      operatorKeyFile = "${keys}/operator.key";
      probeKeyFile = "${keys}/${name}/probe.key";
      transportKeyFile = "${keys}/${name}/transport.key";
      publicKeysFile = "${keys}/public/keys.json";
    };
    system.stateVersion = "24.11";
  };
in
pkgs.testers.runNixOSTest {
  name = "molten-coordination-module";
  globalTimeout = 3 * 60 * 60;
  nodes = {
    node_a = vmNode "node-a";
    node_b = vmNode "node-b";
    node_c = vmNode "node-c";
  };
  testScript = ''
    machines = [node_a, node_b, node_c]
    status = "runuser -u molten -- ${molten} reliability service status --state-root /var/lib/molten"
    grant = "sha256sum /var/lib/molten/identity/coordination-grant.json"

    def show(machine, unit, prop):
        return machine.succeed(f"systemctl show -p {prop} --value {unit}").strip()

    def quorum(nodes):
        for machine in nodes:
            machine.wait_for_unit("molten-coordination.service", timeout=600)
            machine.wait_until_succeeds(status, timeout=1800)

    start_all()
    for machine in machines:
        machine.wait_for_unit("molten-coordination-authority.service", timeout=3600)
    quorum(machines)

    for machine in machines:
        assert show(machine, "molten-coordination", "MemoryMax") == "4294967296"
        assert show(machine, "molten-coordination", "TasksMax") == "1024"
        assert show(machine, "molten-coordination", "LimitNOFILE") == "8192"
        for prop in ["User", "ProtectSystem", "ProtectHome", "PrivateTmp", "NoNewPrivileges"]:
            assert show(machine, "molten-coordination", prop) == show(machine, "molten", prop), prop
        # systemd normalizes `daily` to midnight every day.
        calendar = show(machine, "molten-coordination-renew.timer", "TimersCalendar")
        assert "OnCalendar=*-*-* 00:00:00" in calendar, calendar
        machine.succeed("systemctl is-active molten-coordination-renew.timer")
        # No selection: the service keeps the bound production denial.
        machine.succeed("test ! -e /var/lib/molten/production-admission.json")
        # Seed copies are retired from the artifact directory once provisioned.
        for secret in ["operator-key", "probe-key", "transport-key"]:
            machine.succeed(f"test ! -e /run/molten-artifacts/molten-coordination-authority/{secret}.json")
        machine.succeed("test -s /run/molten-artifacts/molten-coordination-authority/readiness-admission.json")

    # Renewal issues a fresh grant and the member rejoins its quorum on it.
    before = node_a.succeed(grant)
    node_a.succeed("systemctl start molten-coordination-renew.service")
    node_a.wait_for_unit("molten-coordination-authority.service", timeout=1800)
    assert node_a.succeed(grant) != before, "renewal kept the previous grant"
    quorum(machines)

    # Losing two of three voters loses quorum; restarting them regains it.
    for machine in [node_b, node_c]:
        machine.succeed("systemctl stop molten-coordination.service")
        machine.fail(status)
    node_a.wait_until_fails(status, timeout=600)
    for machine in [node_b, node_c]:
        machine.succeed("systemctl start molten-coordination.service")
    quorum(machines)
  '';
}
