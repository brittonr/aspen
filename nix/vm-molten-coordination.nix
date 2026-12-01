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
# grant, loses and regains quorum twice (the leader survives the first loss, a follower the
# second), and checks the declared limits and copied hardening. Last, as the unprivileged `molten`
# user, it shows that the source gate's signature check runs in the Nix client against the
# selected key, and that startup refuses a signature named like the selected key but made by a
# different secret key.
# Fixture only, per operator decision 4 for disposable campaigns: `binding` is the v2 runtime
# binding, signature.nix signs it with a build-local key, and the cohort keys below are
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
    import base64
    import json
    import time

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

    # The leader every member reports to an unchallenged probe of its public endpoint. The answer
    # is advisory; it only picks which members this test stops.
    admission = json.loads(node_a.succeed("cat /var/lib/molten/identity/coordination-grant.json"))
    admission = admission["grant"]["configuration"]["admission"]
    by_node = {"node:node-a": node_a, "node:node-b": node_b, "node:node-c": node_c}

    def reported_leader(endpoint):
        request = {
            "schema": "onixos.live-client.v1", "phase": "probe", "run_id": admission["run_id"],
            "endpoint": endpoint, "operation": None, "deadline_ms": 5000, "profile": admission["profile"],
        }
        # The host reads newline-terminated request frames.
        encoded = base64.b64encode((json.dumps(request) + "\n").encode()).decode()
        host, port = endpoint.rsplit(":", 1)
        code, answer = node_a.execute(
            f"echo {encoded} | base64 -d > /tmp/probe.json && timeout 10 bash -c"
            f" 'exec 3<>/dev/tcp/{host}/{port} && cat /tmp/probe.json >&3 && head -n1 <&3'"
        )
        return json.loads(answer).get("leader_id") if code == 0 and answer.strip() else None

    def agreed_leader():
        for _ in range(120):
            leaders = {reported_leader(endpoint) for endpoint in admission["peers"].values()}
            if len(leaders) == 1 and leaders <= by_node.keys():
                return by_node[leaders.pop()]
            time.sleep(1)
        raise AssertionError("the members never agreed on a leader")

    # Losing two of three voters loses quorum; restarting them regains it.
    def lose_and_regain(down, survivor):
        for machine in down:
            machine.succeed("systemctl stop molten-coordination.service")
            machine.fail(status)
        survivor.wait_until_fails(status, timeout=600)
        for machine in down:
            machine.succeed("systemctl start molten-coordination.service")
        quorum(machines)

    # r[verify molten.consensus.raft_pending_read_reprobe]
    # The leader survives: its readiness read during the outage reached no quorum, and once the
    # followers rejoin its term it must become ready again.
    leader = agreed_leader()
    lose_and_regain([machine for machine in machines if machine is not leader], leader)
    # A follower survives: the other follower stops first, then the leader, so the survivor never
    # has the second vote it would need to lead.
    leader = agreed_leader()
    followers = [machine for machine in machines if machine is not leader]
    lose_and_regain([followers[0], leader], followers[1])

    # r[verify molten.startup_binding.authentication]
    # The source gate checks the output signature in the client, against the selected key. The
    # daemon ignores the unprivileged molten user's `trusted-public-keys` and its own configuration
    # does not trust the fixture key, so only the client-side check can admit the binding.
    nix = "${pkgs.nix}/bin/nix --extra-experimental-features nix-command"
    selected = node_a.succeed("cat ${signature}/public-key").strip()
    key_name = selected.split(":", 1)[0]
    node_a.fail(f"{nix} config show trusted-public-keys | grep -F {key_name}")
    # A different secret key under the selected key's name.
    node_a.succeed(f"{nix} key generate-secret --key-name {key_name} > /root/other-source-key.sec")
    other = node_a.succeed(f"{nix} key convert-secret-to-public < /root/other-source-key.sec").strip()
    assert other.startswith(f"{key_name}:") and other != selected, other

    def store_verify(key):
        return (
            f"runuser -u molten -- env -i {nix} --store daemon --offline --option trusted-public-keys {key}"
            ' --option extra-trusted-public-keys "" --option secret-key-files "" --option substituters ""'
            " store verify --sigs-needed 1 ${binding} 2>&1"
        )

    admitted = node_a.succeed(store_verify(selected))
    assert "ignoring the client-specified setting 'trusted-public-keys'" in admitted, admitted
    refused = node_a.fail(store_verify(other))
    assert "is untrusted" in refused, refused

    # The node gate as the molten user: selecting the other key leaves the binding with only a
    # signature named like the selected key but made by a different secret key, and startup refuses it.
    probe = "/var/lib/molten-source-probe"
    node_a.succeed(f"install -d -m 0700 -o molten -g molten {probe} {probe}/state {probe}/evidence")
    node_a.succeed(
        f"runuser -u molten -- ${molten} node init --state-root {probe}/state --node-id node:source-probe"
        f" --config-out {probe}/evidence/config.preserves --identity-receipt-out {probe}/evidence/identity.preserves"
    )
    trust = f"{probe}/state/source-gate-trust.json"
    node_a.succeed(
        f"sed 's|\"public_key\":\"[^\"]*\"|\"public_key\":\"{other}\"|' ${signature}/source-gate-trust.json > {trust}"
        f" && grep -qF '\"public_key\":\"{other}\"' {trust} && chown molten:molten {trust} && chmod 0600 {trust}"
    )
    run = f"runuser -u molten -- ${molten} node run --state-root {probe}/state 2>&1"
    denied = node_a.fail(run)
    assert "source verifier denied" in denied, denied
    node_a.succeed(f"install -m 0600 -o molten -g molten ${signature}/source-gate-trust.json {trust}")
    node_a.succeed(run)
  '';
}
