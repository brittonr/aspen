set -u
RUN=$1; CASE=$2; P=${3:-}; Q=/tmp/kbq-$RUN; export RUN Q
. /tmp/kbq-scripts/common.sh
cd "$Q"; stamp target-start
SECCOMP=true; [ "$CASE" = backpressure-seccomp-log ] && SECCOMP=log
echo "destination VMM --seccomp $SECCOMP" > "$Q/${P}dest-seccomp.txt"
"$CH" --api-socket path="$Q/${P}api.sock" --seccomp $SECCOMP > "$Q/${P}vmm.log" 2>&1 &
DEST_VMM=$!; echo $DEST_VMM > "$Q/${P}dest-vmm.pid"
i=0; while [ ! -S "$Q/${P}api.sock" ] && [ $i -lt 100 ]; do sleep 0.1; i=$((i+1)); done
"$CHR" --api-socket "$Q/${P}api.sock" receive-migration receiver_url="unix:$Q/sock/target.sock" > "$Q/${P}receive.log" 2>&1 &
RECV=$!
i=0; while [ ! -S "$Q/sock/target.sock" ] && [ $i -lt 100 ]; do sleep 0.1; i=$((i+1)); done
VMMPID=$DEST_VMM
if [ "$CASE" = wrong-vmm ]; then sleep 600 & VMMPID=$!; echo $VMMPID > "$Q/wrong-vmm.pid"; fi
echo "target bridge --vmm-pid $VMMPID (dest VMM $DEST_VMM)" > "$Q/${P}target-cmd.txt"
"$BRIDGE" target --plan "$Q/plan.json" --expectation "$Q/expectation.json" --key "$Q/keys/host.key" \
  --bind <private-ip>:$PORT --handoff "$Q/${P}handoff.preserves" --state "$Q/state" \
  --evidence "$Q/${P}evidence" --vmm-pid $VMMPID --vmm-binary "$CH" > "$Q/${P}bridge.log" 2>&1 &
TB=$!; echo $TB > "$Q/${P}target-bridge.pid"
until grep -q '^READY' "$Q/${P}bridge.log" || ! kill -0 $TB 2>/dev/null; do sleep 0.1; done
grep -q '^READY' "$Q/${P}bridge.log" && stamp target-ready
wait $TB; echo "bridge exit=$?" >> "$Q/${P}bridge.log"; stamp target-bridge-end
i=0; while kill -0 $RECV 2>/dev/null && [ $i -lt 300 ]; do sleep 0.1; i=$((i+1)); done
if kill -0 $RECV 2>/dev/null; then echo "receive-migration still running 30 s after bridge exit" >> "$Q/${P}receive.log"
else wait $RECV; echo "receive-migration exit=$?" >> "$Q/${P}receive.log"; fi
# Observe only: the destination is never resumed.
T info > "$Q/${P}info-after.json" 2> "$Q/${P}info-after.err"; echo "info exit=$?" >> "$Q/${P}info-after.err"
stop_vmm $DEST_VMM dest
kill -0 $RECV 2>/dev/null && { kill $RECV; echo "receive-migration killed after VMM shutdown" >> "$Q/${P}receive.log"; }
[ "$CASE" = wrong-vmm ] && kill $VMMPID
manifest; stamp target-done
