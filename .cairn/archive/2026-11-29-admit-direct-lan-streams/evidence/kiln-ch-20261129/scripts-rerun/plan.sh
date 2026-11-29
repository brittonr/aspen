# plan.sh RUN SRC_PUB_FILE DST_PUB_FILE OUT_PREFIX  -> OUT_PREFIX{plan,expectation}.json (runbook step 1)
set -eu
RUN=$1; Q=/tmp/kbq-$RUN; export RUN Q
id() { printf "%s/%s" "$RUN" "$1" | b3sum --no-names; }
for file in plan expectation; do jq -n \
  --arg op "$(id operation)" --arg session "$(id session)" --arg exec "$(id execution)" \
  --arg vm "$(id vm)" --arg attempt "$(id attempt)" --arg checkpoint "$(id checkpoint)" \
  --argjson src "$(jq .id "$2")" --argjson dst "$(jq .id "$3")" \
  --arg ssock "$Q/sock/source.sock" --arg tsock "$Q/sock/target.sock" \
  "{schema:\"kiln.migration-bridge.v2\", operation:\$op, session:\$session, execution:\$exec, vm:\$vm,
    attempt:\$attempt, fence:1, checkpoint:\$checkpoint,
    source:{host:\"aspen1\",generation:1}, target:{host:\"aspen3\",generation:2},
    source_endpoint:{id:\$src}, target_endpoint:{id:\$dst},
    source_socket:\$ssock, target_socket:\$tsock, protocol_generation:1, memory_mode:\"precopy\",
    max_connections:1, max_stream_bytes:2147483648, deadline_ms:300000}" > "$4$file.json"; done
