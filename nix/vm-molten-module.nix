{ pkgs, startupSourceBinding, moltenModule }:

pkgs.testers.runNixOSTest {
  name = "molten-module";
  # Source admission remeasures the runtime binding's declared runtime closure on each start.
  # This profile supplies 8 vCPUs/8 GiB; each startup wait stays 3600 seconds. The aggregate
  # driver bound covers the three extra starts of the reboot, SIGKILL and power-loss phases.
  globalTimeout = 14400;
  nodes.machine =
    { ... }:
    {
      imports = [ moltenModule ];
      # The test VM has no route to the operator binary cache. Disabling
      # substituters keeps the source-gate Nix evaluation offline and bounded
      # instead of retrying an unreachable cache for tens of minutes.
      nix.settings.substituters = [ ];
      nix.settings.connect-timeout = 1;
      virtualisation = {
        cores = 8;
        memorySize = 8192;
        # Admission still hashes every retained member; avoid host-store 9p I/O.
        useNixStoreImage = true;
        # Boot registration/signing needs Nix bookkeeping in a private upper layer.
        writableStore = true;
      };
      environment.systemPackages = [
        pkgs.nix
        pkgs.jq
        pkgs.util-linux
      ];
      services.molten = {
        enable = true;
        package = startupSourceBinding;
        nodeId = "node:module-vm";
        sourceTrustFile = "/var/lib/molten/fixture-trust.json";
        uncleanRestart = "classify";
      };
      systemd.services.molten-trust-fixture = {
        description = "Molten module VM fixture trust";
        wantedBy = [ "multi-user.target" ];
        before = [ "molten.service" ];
        requiredBy = [ "molten.service" ];
        path = [
          pkgs.nix
          pkgs.b3sum
          pkgs.coreutils
        ];
        serviceConfig = {
          Type = "oneshot";
          RemainAfterExit = true;
          StateDirectory = "molten-trust-fixture";
          StateDirectoryMode = "0700";
        };
        script = ''
          set -euo pipefail
          state=/var/lib/molten
          key=/var/lib/molten-trust-fixture/fixture-signing-key
          mkdir -p "$state"
          nix --extra-experimental-features 'nix-command blake3-hashes' \
            key generate-secret --key-name molten-module-fixture > "$key"
          chmod 600 "$key"
          public=$(nix --extra-experimental-features 'nix-command blake3-hashes' \
            key convert-secret-to-public < "$key")
          nix --extra-experimental-features 'nix-command blake3-hashes' \
            store sign --key-file "$key" ${startupSourceBinding}
          binding=$(b3sum ${startupSourceBinding}/binding.json | cut -d' ' -f1)
          policy=$(b3sum ${startupSourceBinding}/policy | cut -d' ' -f1)
          profile=$(b3sum ${startupSourceBinding}/profile | cut -d' ' -f1)
          printf '{"schema":"molten-node-source-trust-v1","nix":"%s","output":"%s","public_key":"%s","selection":{"binding_ref":"blake3:%s","policy_ref":"blake3:%s","profile_ref":"blake3:%s"}}\n' \
            "${pkgs.nix}/bin/nix" "${startupSourceBinding}" "$public" "$binding" "$policy" "$profile" \
            > "$state/fixture-trust.json"
          chown molten:molten "$state/fixture-trust.json"
          chmod 0644 "$state/fixture-trust.json"
        '';
      };
      system.stateVersion = "24.11";
    };
  testScript = ''
    def wait_for_started():
        try:
            machine.wait_for_unit("molten.service", timeout=3600)
        except Exception:
            for command in [
                "systemctl show molten.service --property=ActiveState,SubState,Result,MainPID,ControlPID",
                "journalctl --no-pager --lines=80 --unit=molten.service",
                "ps -eo pid,ppid,etimes,time,rss,comm,args",
                "cat /sys/fs/cgroup/system.slice/molten.service/cpu.stat /sys/fs/cgroup/system.slice/molten.service/memory.events",
            ]:
                try:
                    print(machine.execute(command, timeout=30)[1])
                except Exception as diagnostic_error:
                    print(f"startup diagnostic unavailable: {diagnostic_error}")
            raise

    start_all()
    machine.wait_for_unit("molten-trust-fixture.service", timeout=3600)
    wait_for_started()
    machine.succeed("test -s /var/lib/molten/evidence/startup.preserves")
    machine.succeed("test -s /var/lib/molten/evidence/node-config.preserves")
    machine.succeed("systemctl restart molten.service")
    wait_for_started()
    machine.succeed("test -s /var/lib/molten/evidence/startup.preserves")
    machine.succeed("systemctl stop molten.service")
    machine.succeed("test -s /var/lib/molten/evidence/shutdown.preserves")
    machine.succeed("test $(systemctl show molten.service --property=Result --value) = success")
    machine.fail("systemctl is-active --quiet molten.service")

    # A clean reboot during a ticking serve run stops through ExecStop, which waits for that run to
    # end at the stop marker before the node stop: the run records an orderly stop, the shutdown
    # receipt is written and the next boot starts.
    machine.succeed("systemctl start molten.service")
    wait_for_started()
    machine.wait_for_file("/var/lib/molten/control/service/service.lock.preserves", timeout=3600)
    machine.succeed("rm -f /var/lib/molten/evidence/shutdown.preserves /var/lib/molten/evidence/service.preserves")
    machine.shutdown()
    machine.start()
    wait_for_started()
    machine.succeed("test -s /var/lib/molten/evidence/shutdown.preserves")
    machine.succeed("grep -q '<stopped \"true\">' /var/lib/molten/evidence/service.preserves")
    machine.succeed("grep -q 'stop marker observed' /var/lib/molten/evidence/service.preserves")
    machine.succeed("grep -q '<decision \"pass\">' /var/lib/molten/evidence/service.preserves")
    machine.succeed("journalctl --boot --unit=molten.service --no-pager | grep -q 'unclean_classification=none'")

    def serve_pid():
        return machine.succeed(
            "cat /proc/$(systemctl show molten.service --property=MainPID --value)/task/*/children"
        ).split()[0]

    def classifications():
        return int(machine.succeed(
            "journalctl --boot --unit=molten.service --no-pager | grep -c 'unclean_classification=blake3:' || true"
        ).strip())

    # Idle write volume of the paced serve run over 60 s, from /proc/<pid>/io; the value is retained.
    machine.wait_for_file("/var/lib/molten/control/service/service.lock.preserves", timeout=3600)
    io_bytes = f"awk '/^write_bytes/ {{print $2}}' /proc/{serve_pid()}/io"
    written_before = int(machine.succeed(io_bytes))
    machine.sleep(60)
    written = int(machine.succeed(io_bytes)) - written_before
    print(f"idle molten serve run wrote {written} bytes in 60 s")
    assert written < 4 * 1024 * 1024, f"idle serve wrote {written} bytes in 60 s"

    # SIGKILL of the whole unit under classify: the serve run's lock survives, so ExecStop stamps
    # no clean shutdown; systemd restarts the unit and node run recovers the run with a receipt.
    machine.succeed("systemctl kill --signal=KILL molten.service")
    machine.wait_until_succeeds(
        "test $(systemctl show molten.service --property=NRestarts --value) -ge 1", timeout=3600
    )
    wait_for_started()
    assert classifications() == 1, "the killed unit restarted through a classification"
    machine.fail("test -e /var/lib/molten/unclean-run-classification-denial.preserves")

    # SIGKILL of the serve child alone: the loop exits 137 rather than by a signal, and the
    # surviving service lock still keeps ExecStop from stamping a clean shutdown.
    machine.wait_for_file("/var/lib/molten/control/service/service.lock.preserves", timeout=3600)
    machine.succeed(f"kill -KILL {serve_pid()}")
    machine.wait_until_succeeds(
        "test $(systemctl show molten.service --property=NRestarts --value) -ge 2", timeout=3600
    )
    wait_for_started()
    assert classifications() == 2, "the killed serve run restarted through a classification"
    machine.fail("test -e /var/lib/molten/unclean-run-classification-denial.preserves")

    # Power loss during an idle serve run: the next boot classifies the interrupted run. The
    # sync keeps this rail about recovery; a torn recent write is denied, as the unit tests show.
    machine.wait_for_file("/var/lib/molten/control/service/service.lock.preserves", timeout=3600)
    machine.succeed("sync")
    machine.crash()
    machine.start()
    wait_for_started()
    machine.succeed("journalctl --boot --unit=molten.service --no-pager | grep -q 'unclean_classification=blake3:'")
    machine.fail("test -e /var/lib/molten/unclean-run-classification-denial.preserves")
    machine.succeed("systemctl stop molten.service")
    machine.succeed("test $(systemctl show molten.service --property=Result --value) = success")

    machine.succeed("cp /var/lib/molten/fixture-trust.json /var/lib/molten/good-trust.json")

    # Each denial starts with no startup artifact: source admission must fail
    # before it could publish protected startup evidence.
    machine.succeed("rm -f /var/lib/molten/fixture-trust.json /var/lib/molten/evidence/startup.preserves")
    machine.succeed("systemctl reset-failed molten.service")
    machine.fail("systemctl start molten.service")
    machine.succeed("systemctl stop molten.service")
    machine.fail("test -e /var/lib/molten/evidence/startup.preserves")

    # A stale selection must fail against the selected package.
    machine.succeed("jq '.selection.binding_ref = \"blake3:0000000000000000000000000000000000000000000000000000\"' /var/lib/molten/good-trust.json > /var/lib/molten/fixture-trust.json")
    machine.succeed("systemctl reset-failed molten.service")
    machine.fail("systemctl start molten.service")
    machine.succeed("systemctl stop molten.service")
    machine.fail("test -e /var/lib/molten/evidence/startup.preserves")

    # A wrong signer cannot authenticate the admitted output.
    machine.succeed("nix --extra-experimental-features 'nix-command blake3-hashes' key generate-secret --key-name molten-module-wrong > /var/lib/molten-trust-fixture/wrong-key; chmod 0600 /var/lib/molten-trust-fixture/wrong-key")
    machine.succeed("public=$(nix --extra-experimental-features 'nix-command blake3-hashes' key convert-secret-to-public < /var/lib/molten-trust-fixture/wrong-key); jq --arg key \"$public\" '.public_key = $key' /var/lib/molten/good-trust.json > /var/lib/molten/fixture-trust.json")
    machine.succeed("systemctl reset-failed molten.service")
    machine.fail("systemctl start molten.service")
    machine.succeed("systemctl stop molten.service")
    machine.fail("test -e /var/lib/molten/evidence/startup.preserves")

    # The same public key does not authenticate an unselected output.
    machine.succeed("jq --arg output '${pkgs.coreutils}' '.output = $output' /var/lib/molten/good-trust.json > /var/lib/molten/fixture-trust.json")
    machine.succeed("systemctl reset-failed molten.service")
    machine.fail("systemctl start molten.service")
    machine.succeed("systemctl stop molten.service")
    machine.fail("test -e /var/lib/molten/evidence/startup.preserves")

    # A modified copy of the selected ELF must not execute against good trust.
    machine.succeed("cp /var/lib/molten/good-trust.json /var/lib/molten/fixture-trust.json")
    machine.succeed("cp ${startupSourceBinding}/bin/molten /var/lib/molten/altered-molten; printf x >> /var/lib/molten/altered-molten; chmod 0755 /var/lib/molten/altered-molten")
    machine.fail("/var/lib/molten/altered-molten node run --state-root /var/lib/molten --startup-out /var/lib/molten/evidence/startup.preserves > /var/lib/molten/altered-binary.log 2>&1")
    machine.fail("test -e /var/lib/molten/evidence/startup.preserves")

    # A private bind mount changes a retained artifact without modifying the
    # signed store output or leaking the mutation into the VM's mount namespace.
    machine.succeed("cp ${startupSourceBinding}/policy /var/lib/molten/altered-policy; printf x >> /var/lib/molten/altered-policy")
    machine.succeed("""
      set -euo pipefail
      unshare --mount --propagation private -- sh -eu -c '
        mount --bind /var/lib/molten/altered-policy ${startupSourceBinding}/policy
        mountpoint -q ${startupSourceBinding}/policy
        if ${startupSourceBinding}/bin/molten node run --state-root /var/lib/molten --startup-out /var/lib/molten/evidence/startup.preserves > /var/lib/molten/altered-policy.log 2>&1; then
          exit 1
        fi
      '
      test ! -e /var/lib/molten/evidence/startup.preserves
    """)
  '';
}
