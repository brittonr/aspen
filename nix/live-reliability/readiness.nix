# Node-local readiness for the OnixOS runner (`readinessCommand`): waits for Molten's own
# endpoint-complete `reliability verify-readiness` over the current startup and health receipts, then
# prints the grant-derived readiness admission, the node-persisted challenge and the verified output.
# The runner retains stdout verbatim as readiness/<node>.json. The runner reads the admission only
# here, once, before the workload, so the observation states that one admission as both the setup
# and the post-recovery admission.
{
  pkgs,
  lib,
  binding,
  sourceBindingRef,
}:
pkgs.writeShellScript "molten-live-readiness" ''
  set -euo pipefail
  export PATH=${
    lib.makeBinPath [
      pkgs.jq
      pkgs.util-linux
      pkgs.coreutils
    ]
  }
  node=/etc/live-reliability/node.json
  root=/var/lib/molten
  verified=""
  for _ in $(seq 1 90); do
    if verified=$(runuser -u molten -- ${binding}/bin/molten reliability verify-readiness \
      --state-root "$root" --node-id "$(jq -er .node_id "$node")" \
      --source-binding-ref ${sourceBindingRef} \
      --startup-receipt "$root/startup-receipt.preserves" \
      --health-receipt "$root/health-receipt.preserves" \
      --endpoint-proof /etc/molten-live/endpoint-proof.json 2> /run/molten-live-readiness.err); then
      break
    fi
    verified=""
    sleep 2
  done
  if [ -z "$verified" ]; then
    cat /run/molten-live-readiness.err >&2
    exit 1
  fi
  jq -n --slurpfile node "$node" \
    --slurpfile admission /run/molten-artifacts/molten-coordination-authority/readiness-admission.json \
    --slurpfile challenge "$root/onixos-readiness-challenge.json" \
    --argjson verified "$verified" \
    '{schema: "molten.live-readiness-observation.v2", node: $node[0].name, node_id: $node[0].node_id,
      endpoint: $node[0].endpoint, setup_admission: $admission[0], admission: $admission[0],
      challenge: $challenge[0], verified: $verified}'
''
