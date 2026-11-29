#!/usr/bin/env bash
# Run the disposable OnixOS live-reliability campaign for Molten, then verify and import it.
#
#   scripts/live-reliability-campaign.sh --out DIR [--onixos-source PATH]
#
# OnixOS is private, so it is never an Aspen flake input and Aspen's public `nix flake check` never
# needs it. This script pins the exact OnixOS revision and NAR hash below and supplies the source to
# `legacyPackages.x86_64-linux.moltenLiveReliability`:
#   - without --onixos-source it fetches git+ssh://git@github.com/onixcomputer/OnixOS.git at the pin
#     (needs SSH access to the repository);
#   - with --onixos-source it takes a local OnixOS git checkout (read at the pinned commit) or a
#     source tree already in the Nix store, for builders without that access (`nix copy` the
#     fetched source there first).
# Either way the source's NAR hash must equal the pin before anything is built.
#
# Steps, all recorded under DIR: build the campaign (KVM: three Molten VMs plus a controller on one
# host), run OnixOS tools/live-reliability/verify.py on the retained live-reliability/ tree, then
# `molten reliability intake`, `check` and `import`. The campaign classification, checker verdict and
# import outcome are written to DIR/summary.json; a non-valid classification or a denied import is
# reported, never hidden. Evidence is single-host, disposable and experimental: no production trust,
# production admission, release eligibility or multi-host claim.
#
# MOLTEN_ROOT and MOLTEN_REVISION override the Aspen tree and its recorded revision for a synced copy
# without .git (the default is the enclosing checkout and its HEAD, marked -dirty when modified).
set -euo pipefail

ONIXOS_REPOSITORY="git+ssh://git@github.com/onixcomputer/OnixOS.git"
ONIXOS_REVISION="448841e14638b1f4e7c554c06a20dddca5c71032"
ONIXOS_NAR_HASH="sha256-jufDE/eqd58sluKN3HZhZ0186MJyV+Ph2+CCZu4vEkg="

usage() {
  echo "usage: $0 --out DIR [--onixos-source PATH]" >&2
  exit 2
}

out=""
onixos_source=""
while [ "$#" -gt 0 ]; do
  case "$1" in
    --out) out="${2:?}"; shift 2 ;;
    --onixos-source) onixos_source="${2:?}"; shift 2 ;;
    *) usage ;;
  esac
done
[ -n "$out" ] || usage

root="${MOLTEN_ROOT:-$(git rev-parse --show-toplevel)}"
mkdir -p "$out"
out="$(realpath "$out")"
[ -z "$(ls -A "$out")" ] || { echo "output directory $out is not empty" >&2; exit 2; }

# Resolve the OnixOS source and require the pinned NAR hash.
if [ -z "$onixos_source" ]; then
  reference="$ONIXOS_REPOSITORY?rev=$ONIXOS_REVISION"
elif [ -e "$onixos_source/.git" ]; then
  reference="git+file://$(realpath "$onixos_source")?rev=$ONIXOS_REVISION"
else
  reference="path:$(realpath "$onixos_source")"
fi
prefetched="$(nix flake prefetch --json "$reference")"
store_path="$(jq -er .storePath <<<"$prefetched")"
nar_hash="$(jq -er .hash <<<"$prefetched")"
if [ "$nar_hash" != "$ONIXOS_NAR_HASH" ]; then
  echo "OnixOS source $reference has NAR hash $nar_hash, not the pinned $ONIXOS_NAR_HASH" >&2
  exit 1
fi

molten_revision="${MOLTEN_REVISION:-$(git -C "$root" rev-parse HEAD)}"
if [ -z "${MOLTEN_REVISION:-}" ] && [ -n "$(git -C "$root" status --porcelain)" ]; then
  molten_revision="$molten_revision-dirty"
fi

# --impure only admits --expr; the Aspen tree and the OnixOS source are both NAR-hash locked paths.
expression="(builtins.getFlake \"path:$root\").legacyPackages.x86_64-linux.moltenLiveReliability {
  onixosSource = \"$store_path\";
  onixosRevision = \"$ONIXOS_REVISION\";
  onixosNarHash = \"$ONIXOS_NAR_HASH\";
  moltenRevision = \"$molten_revision\";
}"
nix build -L --impure --out-link "$out/result" --expr "$expression" 2>&1 | tee "$out/build.log"
evidence="$(realpath "$out/result")"
campaign="$evidence/live-reliability"
inputs="$evidence/import-inputs"
tool() { jq -er ".$1" "$evidence/tools.json"; }

classification="$(jq -er .classification "$campaign/campaign-receipt.json")"

set +e
"$(tool python)" "$(tool verify)" "$campaign" --checker "$(tool checker)" --b3sum "$(tool b3sum)" \
  > "$out/verify.log" 2>&1
verify_status=$?

"$(tool molten)" reliability intake --campaign "$campaign" --fault "$inputs/fault.json" \
  --checker "$inputs/checker.json" --identities "$inputs/identities.json" \
  --expected-out "$out/expected.json" --evidence-out "$out/observed.json" > "$out/intake.log" 2>&1
intake_status=$?

mkdir -p "$out/check-work" "$out/import-work"
"$(tool molten)" reliability check --checker "$inputs/checker.json" --history "$campaign/history.json" \
  --work-root "$out/check-work" --report "$out/check-report.json" > "$out/check.log" 2>&1
check_status=$?

import_status=125
if [ "$intake_status" -eq 0 ]; then
  "$(tool molten)" reliability import --expected "$out/expected.json" --evidence "$out/observed.json" \
    --checker "$inputs/checker.json" --work-root "$out/import-work" --ledger "$out/ledger" \
    --receipt "$out/receipt.preserves" > "$out/import.log" 2>&1
  import_status=$?
fi
set -e

verdict="$(jq -r '.verdict // "none"' "$out/check-report.json" 2>/dev/null || echo none)"
jq -n --arg classification "$classification" --arg verdict "$verdict" \
  --argjson verify "$verify_status" --argjson intake "$intake_status" --argjson check "$check_status" \
  --argjson import "$import_status" --slurpfile inputs "$evidence/campaign-inputs.json" \
  '{schema: "molten.live-reliability-campaign-summary.v1", campaign: $inputs[0],
    classification: $classification, checker_verdict: $verdict,
    exit: {verify: $verify, intake: $intake, check: $check, import: $import}}' > "$out/summary.json"
cat "$out/summary.json"
[ "$verify_status" -eq 0 ] && [ "$intake_status" -eq 0 ] && [ "$check_status" -eq 0 ] && [ "$import_status" -eq 0 ]
