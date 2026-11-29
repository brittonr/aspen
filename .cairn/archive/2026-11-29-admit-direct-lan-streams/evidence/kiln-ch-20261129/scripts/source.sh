set -u
RUN=$1; CASE=$2; P=${3:-}; Q=/tmp/kbq-$RUN; export RUN Q
. /tmp/kbq-scripts/common.sh
cd "$Q"; stamp source-start
"$CH" --api-socket path="$Q/${P}api.sock" --kernel "$GUEST/vmlinux" --initramfs "$GUEST/initrd" \
  --cmdline "console=ttyS0 reboot=k panic=-1 quiet rdinit=/init i8042.nokbd i8042.noaux 8250.nr_uarts=1 tsc=reliable" \
  --cpus boot=1 --memory size=768M --vsock cid=3,socket="$Q/${P}vsock.sock" \
  --serial file="$Q/${P}serial.log" --console off --seccomp true > "$Q/${P}vmm.log" 2>&1 &
SRC_VMM=$!; echo $SRC_VMM > "$Q/${P}src-vmm.pid"
sleep 10; T info > "$Q/${P}info-before.json"
T pause > "$Q/${P}pause.log" 2>&1; echo "pause exit=$?" >> "$Q/${P}pause.log"
T info > "$Q/${P}info-paused.json"
"$BRIDGE" source --plan "$Q/plan.json" --expectation "$Q/expectation.json" --key "$Q/keys/host.key" \
  --bind <private-ip>:0 --handoff "$Q/handoff.preserves" --state "$Q/state" \
  --evidence "$Q/evidence" --vmm-pid $SRC_VMM --vmm-binary "$CH" > "$Q/${P}bridge.log" 2>&1 &
SB=$!; echo $SB > "$Q/${P}source-bridge.pid"
if [ "$CASE" = replay ]; then i=0; while kill -0 $SB 2>/dev/null && [ $i -lt 50 ]; do sleep 0.1; i=$((i+1)); done; fi
while [ ! -S "$Q/sock/source.sock" ] && kill -0 $SB 2>/dev/null; do sleep 0.1; done
if [ -S "$Q/sock/source.sock" ] && kill -0 $SB 2>/dev/null; then
  stamp send-start
  [ "$CASE" = cancel ] && ( sleep 2; kill -TERM $SB; stamp cancel-sent ) &
  "$CHR" --api-socket "$Q/${P}api.sock" send-migration destination_url="unix:$Q/sock/source.sock",memory_mode=precopy \
    > "$Q/${P}send.log" 2>&1; echo "send-migration exit=$?" >> "$Q/${P}send.log"; stamp send-end
else
  echo "send-migration not started: source bridge exited before a live source.sock" > "$Q/${P}send.log"
fi
wait $SB; echo "bridge exit=$?" >> "$Q/${P}bridge.log"; stamp source-bridge-end
if kill -0 $SRC_VMM 2>/dev/null; then
  T info > "$Q/${P}info-after.json" 2> "$Q/${P}info-after.err"; echo "info exit=$?" >> "$Q/${P}info-after.err"
  stop_vmm $SRC_VMM src
else wait $SRC_VMM; echo "source VMM exited by itself, exit=$?" > "$Q/${P}info-after.txt"; fi
manifest; stamp source-done
