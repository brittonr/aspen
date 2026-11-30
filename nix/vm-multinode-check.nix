{ pkgs, sourceBinding, sourceForConfigChecks, moltenVmNodeModule }:

# Real two-node execution: both VMs run independently signed Aspen nodes through source-gated
# startup, health, and a control loop. node_b serves a live Iroh listener; node_a, a separately
# admitted node, verifies, gates and applies node_b's workflow bundle with a live send that node_b's
# listener actually receives. The check passes only when `molten test nixos-vm shard-run` derives a
# pass from the canonical receipts (identity-bound node receipts, the A-to-B send and receive
# receipts, child receipts) and `aggregate` admits that shard; no log or stdout text gates it.
# `sourceBinding` is the v2 runtime binding: admission measures its runtime closure and records the
# attestation's `provenance_ref`; the VM-local signer proves the startup mechanism, not operator
# independence.
let
  vmNode = name: {
    imports = [ (moltenVmNodeModule sourceBinding name) ];
    virtualisation = {
      cores = 8;
      memorySize = 8192;
      useNixStoreImage = true;
      writableStore = true;
    };
  };
  molten = "${sourceBinding}/bin/molten";
in
pkgs.testers.runNixOSTest {
  name = "molten-nixos-vm-multinode";
  globalTimeout = 3 * 60 * 60;
  nodes = {
    node_a = vmNode "node-a";
    node_b = vmNode "node-b";
  };
  testScript = ''
    import os

    start_all()
    receipts = ["identity", "startup", "health", "control-loop", "heartbeat"]
    for machine in [node_a, node_b]:
        machine.wait_until_succeeds("systemctl is-active --quiet molten-node.service", timeout=3600)
        for receipt in receipts:
            machine.succeed(f"test -s /var/lib/molten/vm-evidence/{receipt}.preserves")

    # A trust selection that names another binding is denied before any startup receipt exists.
    node_b.succeed("""
      set -euo pipefail
      root=/var/lib/molten-cross/mismatch
      rm -rf "$root"
      ${molten} node init --state-root "$root" --node-id node:mismatch \
        --config-out /tmp/mismatch-config.preserves --identity-receipt-out /tmp/mismatch-identity.preserves
      sed 's/"binding_ref":"blake3:[0-9a-f]*"/"binding_ref":"blake3:0000000000000000000000000000000000000000000000000000000000000000"/' \
        /var/lib/molten/source-gate-trust.json > "$root/source-gate-trust.json"
      if ${molten} node run --state-root "$root" --startup-out /tmp/mismatch-startup.preserves; then
        echo "a mismatched binding selection started a node" >&2
        exit 1
      fi
      test ! -e /tmp/mismatch-startup.preserves
    """)

    def copy(source, target, path, target_path=None):
        content = source.succeed(f"cat {path}")
        target.succeed(f"mkdir -p $(dirname {target_path or path})")
        target.succeed(f"cat > {target_path or path} <<'EOF'\n" + content + "\nEOF")

    live = "/var/lib/molten/vm-evidence/live-control"
    node_b.succeed(f"""
      set -euo pipefail
      root=/var/lib/molten-cross/node-b
      rm -rf "$root" {live}
      mkdir -p {live}
      ${molten} node init --state-root "$root" --node-id node:node-b \
        --config-out {live}/node-config.preserves --identity-receipt-out {live}/identity.preserves
      cp /var/lib/molten/source-gate-trust.json "$root/source-gate-trust.json"
      ${molten} node run --state-root "$root" --startup-out {live}/startup.preserves
    """)
    # The live listener runs as a transient unit (so the driver's shell does not wait on it) and
    # stays up until it receives node_a's send.
    node_b.succeed(
        f"systemd-run --unit molten-live-listener --working-directory='${sourceForConfigChecks}' "
        f"${molten} node serve --state-root /var/lib/molten-cross/node-b "
        # Gossip neighbor events precede the send; the listener stops at the first receive receipt.
        f"--live-iroh --live-bind 192.168.1.2:47000 --live-max-events 16 --live-event-timeout-ms 1800000 "
        f"--max-requests-per-tick 1 "
        f"--service-receipt-out {live}/live-service.preserves --live-ticket-out {live}/ticket.preserves "
        f"--receipt-out {live}/listener.preserves"
    )
    node_b.wait_for_file(f"{live}/ticket.preserves", timeout=600)
    node_b.succeed(f"""
      molten() {{ ${molten} "$@"; }}
      set -euo pipefail
      cd '${sourceForConfigChecks}'
      root=/var/lib/molten-cross/node-b
      molten node live-peer-admit --state-root "$root" --peer node:node-a \
        --receipt-out {live}/peer-admission.preserves {live}/ticket.preserves
      molten node authority-grant-fixture --state-root "$root" --peer node:node-a --node node:node-b \
        --operation status --target-scope '*' --resource-scope '*' --out {live}/authority-grant.preserves
      peer_summary=$(molten test nixos-vm show {live}/peer-admission.preserves)
      peer_ref=''${{peer_summary#* ref=}}
      authority_summary=$(molten test nixos-vm show {live}/authority-grant.preserves)
      authority_ref=''${{authority_summary#* ref=}}
      printf '%s\\n' "''${{peer_ref%% *}}" > {live}/peer.ref
      printf '%s\\n' "''${{authority_ref%% *}}" > {live}/authority.ref
      molten node control-request --operation status --authority "''${{authority_ref%% *}}" \
        --policy "''${{peer_ref%% *}}" --resource "''${{authority_ref%% *}}" --out {live}/request.preserves
      molten node live-workflow-bundle-export --ticket {live}/ticket.preserves \
        --peer-admission {live}/peer-admission.preserves --authority-grant {live}/authority-grant.preserves \
        --out {live}/bundle.preserves --receipt-out {live}/bundle-export.preserves
    """)
    for artifact in ["bundle.preserves", "request.preserves", "peer.ref", "authority.ref"]:
        copy(node_b, node_a, f"{live}/{artifact}")

    # node_a verifies, gates and applies the bundle with a live send to node_b's listener.
    node_a.succeed(f"""
      molten() {{ ${molten} "$@"; }}
      set -euo pipefail
      cd '${sourceForConfigChecks}'
      root=/var/lib/molten-cross/node-a
      peer_ref=$(cat {live}/peer.ref)
      authority_ref=$(cat {live}/authority.ref)
      rm -rf "$root"
      molten node init --state-root "$root" --node-id node:node-a \
        --config-out {live}/sender-node-config.preserves --identity-receipt-out {live}/sender-identity.preserves
      cp /var/lib/molten/source-gate-trust.json "$root/source-gate-trust.json"
      molten node run --state-root "$root" --startup-out {live}/sender-startup.preserves
      molten node live-workflow-bundle-verify {live}/bundle.preserves --expected-node node:node-b \
        --expected-peer node:node-a --operation status --receipt-out {live}/verify.preserves
      molten node live-workflow-bundle-gate {live}/bundle.preserves --verify-receipt {live}/verify.preserves \
        --require-verify-receipt --expected-node node:node-b --expected-peer node:node-a --operation status \
        --receipt-out {live}/gate.preserves
      molten node live-workflow-bundle-apply --state-root "$root" {live}/bundle.preserves \
        --gate-receipt {live}/gate.preserves --require-gate-receipt --request {live}/request.preserves --send \
        --from-peer node:node-a --sequence 1 --peer-bootstrap "$peer_ref" --authority "$authority_ref" \
        --policy "$peer_ref" --resource "$authority_ref" --expected-node node:node-b \
        --expected-peer node:node-a --operation status \
        --live-bind 192.168.1.1:47001 \
        --send-receipt-out {live}/send.preserves --receipt-out {live}/apply.preserves
    """)
    # node_b's listener exits after receiving the send and records its receive receipt.
    node_b.wait_for_file(f"{live}/listener.preserves", timeout=1800)
    node_b.succeed(f"""
      set -euo pipefail
      root=/var/lib/molten-cross/node-b
      ${molten} node run-loop --state-root "$root" --max-requests 1 \
        --receipt-out {live}/live-control-loop.preserves --heartbeat-out {live}/live-heartbeat.preserves
      cp "$root"/control/iroh-ingress/receipts/*.live-receive.receipt.preserves {live}/receive.preserves
    """)
    copy(node_b, node_a, f"{live}/receive.preserves")

    # Each node binds its own identity and service lifecycle receipts into node evidence.
    for machine, name in [(node_a, "node_a"), (node_b, "node_b")]:
        machine.succeed(f"""
          ${molten} test nixos-vm node-evidence --node {name} --state-root /var/lib/molten \
            --identity /var/lib/molten/vm-evidence/identity.preserves \
            --startup /var/lib/molten/vm-evidence/startup.preserves \
            --health /var/lib/molten/vm-evidence/health.preserves \
            --control-loop /var/lib/molten/vm-evidence/control-loop.preserves \
            --heartbeat /var/lib/molten/vm-evidence/heartbeat.preserves \
            --log /var/lib/molten/vm-evidence/run.txt --log /var/lib/molten/vm-evidence/run-loop.txt \
            --out /var/lib/molten/vm-evidence/node-evidence.preserves
        """)
    for receipt in receipts + ["node-evidence", "run"]:
        suffix = "txt" if receipt == "run" else "preserves"
        copy(node_b, node_a, f"/var/lib/molten/vm-evidence/{receipt}.{suffix}",
             f"/var/lib/molten/vm-evidence/node-b/{receipt}.{suffix}")

    node_a.succeed(f"""
      molten() {{ ${molten} "$@"; }}
      set -euo pipefail
      evidence=/var/lib/molten/vm-evidence
      b="$evidence/node-b"
      molten test nixos-vm topology --node node_a --node node_b \
        --package-ref 'store:${sourceBinding}' --package-path '${sourceBinding}' \
        --network nixos-test-private --nix-input 'source:${sourceForConfigChecks}' \
        --caveat 'vm evidence is platform integration evidence only' --out "$evidence/topology.preserves"
      child_args=()
      child_files=()
      for child in verify gate apply; do
        summary=$(molten test nixos-vm show {live}/$child.preserves)
        child_ref=''${{summary#* ref=}}
        child_args+=(--child-ref "''${{child_ref%% *}}")
        child_files+=(--child-artifact {live}/$child.preserves)
      done
      molten test nixos-vm run-receipt --topology "$evidence/topology.preserves" \
        --node-evidence "$evidence/node-evidence.preserves" --node-evidence "$b/node-evidence.preserves" \
        --scenario two-node-admitted-live-send "''${{child_args[@]}}" \
        --log "$evidence/run.txt" --log "$b/run.txt" \
        --caveat 'vm observations are diagnostic unless separately replayed' \
        --out "$evidence/vm-test-run.preserves"
      node_receipts=()
      for receipt in identity startup health control-loop heartbeat; do
        node_receipts+=(--node-receipt "$evidence/$receipt.preserves" --node-receipt "$b/$receipt.preserves")
      done
      # Decision and scope derive from canonical receipts; shard-run exits non-zero on deny.
      molten test nixos-vm shard-run --shard-id nixos-vm-multinode \
        --topology "$evidence/topology.preserves" \
        --node-evidence "$evidence/node-evidence.preserves" --node-evidence "$b/node-evidence.preserves" \
        "''${{node_receipts[@]}}" --transport-receipt {live}/send.preserves \
        --transport-receipt {live}/receive.preserves \
        --test-run "$evidence/vm-test-run.preserves" "''${{child_files[@]}}" \
        --expected-node node_a --expected-node node_b \
        --log "$evidence/run.txt" --log "$b/run.txt" \
        --caveat 'two admitted VMs under the runtime-only guest profile; VM-local signer is not operator independence' \
        --out "$evidence/shard.preserves"
      topology_summary=$(molten test nixos-vm show "$evidence/topology.preserves")
      topology_ref=''${{topology_summary#* ref=}}
      run_summary=$(molten test nixos-vm show "$evidence/vm-test-run.preserves")
      run_ref=''${{run_summary#* ref=}}
      molten test nixos-vm aggregate --topology-ref "''${{topology_ref%% *}}" \
        --package-ref 'store:${sourceBinding}' --manifest-ref "''${{run_ref%% *}}" \
        --required-shard-id nixos-vm-multinode --shard "$evidence/shard.preserves" \
        --caveat 'aggregate admits the derived executable shard only' \
        --out "$evidence/aggregate.preserves"
      mkdir -p /tmp/molten-vm-output
      cp -R "$evidence" /tmp/molten-vm-output/
    """)
    out_dir = os.environ["out"]
    os.makedirs(out_dir, exist_ok=True)
    node_a.copy_from_vm("/tmp/molten-vm-output/vm-evidence", os.path.join(out_dir, "vm-evidence"))
  '';
}
