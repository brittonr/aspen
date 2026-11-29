# sourced by per-host scripts; env.sh supplies BRIDGE GUEST CH CHR CPUID PORT KILN_REV MOLTEN BRIDGE_OUT
. /tmp/kbq-scripts/env.sh
umask 077
T() { timeout 30 "$CHR" --api-socket "$Q/${P}api.sock" "$@"; }
stamp() { date -u +%Y-%m-%dT%H:%M:%S.%3NZ > "$Q/${P}$1"; }
manifest() {
  { echo "run=$RUN case=$CASE kiln=$KILN_REV molten=$MOLTEN"; hostname; uname -a; grep -m1 'model name' /proc/cpuinfo
    grep -m1 microcode /proc/cpuinfo; echo "cpuid-cpu0-1-r-b3=$(taskset -c 0 "$CPUID" -1 -r | b3sum --no-names)"; ip -4 -br addr
    echo "bridge-out=$BRIDGE_OUT"; echo "bridge-closure-b3=$(nix path-info -r "$BRIDGE_OUT" | sort | b3sum --no-names)"
    b3sum "$CH" "$CHR" "$GUEST/vmlinux" "$(readlink -f "$GUEST/initrd")"; "$CH" --version; date -u; } > "$Q/${P}manifest.txt" 2>&1
}
stop_vmm() { # pid label
  T shutdown-vmm > "$Q/${P}shutdown-$2.log" 2>&1; echo "shutdown-vmm exit=$?" >> "$Q/${P}shutdown-$2.log"
  i=0; while kill -0 "$1" 2>/dev/null && [ $i -lt 100 ]; do sleep 0.1; i=$((i+1)); done
  if kill -0 "$1" 2>/dev/null; then echo "VMM $1 alive 10 s after shutdown-vmm; SIGKILL" >> "$Q/${P}shutdown-$2.log"; kill -CONT "$1"; kill -KILL "$1"; fi
  wait "$1" 2>/dev/null; echo "vmm wait exit=$?" >> "$Q/${P}shutdown-$2.log"
}
