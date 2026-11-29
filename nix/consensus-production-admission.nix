{ pkgs, src }:
{
  # r[verify molten.fabric_consistency.production_admission_decision]
  # The live Raft production-admission registration stays policy-gated and default-deny with no
  # declared environment, its contracts refuse admitting or malformed authoring, its evidence
  # classes match the Rust kernel's, and only the kernel parser and its tests name an approval.
  consensus-production-admission-policy =
    pkgs.runCommand "molten-consensus-production-admission-policy"
      {
        nativeBuildInputs = [
          pkgs.nickel
          pkgs.jq
          pkgs.ripgrep
          pkgs.diffutils
        ];
        inherit src;
      }
      ''
        set -euo pipefail
        cd "$src"
        dir=config/consensus-production-admission
        kernel=crates/molten-coordination-core/src/roster

        nickel format --check "$dir"/contracts.ncl "$dir"/registration.ncl "$dir"/fixtures/*.ncl
        nickel typecheck "$dir/registration.ncl"
        nickel export --format json "$dir/registration.ncl" > "$TMPDIR/registration.json"
        jq -e '.default_decision == "deny"' "$TMPDIR/registration.json"
        jq -e '.production_status == "policy-gated-denied-production"' "$TMPDIR/registration.json"
        jq -e '.environment_policies == []' "$TMPDIR/registration.json"

        nickel export --format json "$dir/fixtures/synthetic-environment.ncl" > "$TMPDIR/synthetic.json"
        jq -e '.registration.environment_policies | length == 1' "$TMPDIR/synthetic.json"

        sed -n '/^pub const PRODUCTION_EVIDENCE_CLASSES/,/^\];/p' "$kernel/engine/mod.rs" \
          | rg -o '"[a-z-]+",' \
          | tr -d '",' > "$TMPDIR/rust-classes.txt"
        jq -r '.evidence_classes[]' "$TMPDIR/registration.json" > "$TMPDIR/nickel-classes.txt"
        diff "$TMPDIR/rust-classes.txt" "$TMPDIR/nickel-classes.txt"
        rg -q 'PRODUCTION_STATUS_POLICY_GATED: &str = "policy-gated-denied-production"' "$kernel/mod.rs"

        for fixture in "$dir"/fixtures/negative-*.ncl; do
          if nickel export --format json "$fixture" > /dev/null 2> "$TMPDIR/negative.stderr"; then
            echo "negative production-admission fixture unexpectedly passed: $fixture" >&2
            exit 1
          fi
          if ! rg -q 'contract broken|missing definition' "$TMPDIR/negative.stderr"; then
            echo "negative production-admission fixture failed for a non-contract reason: $fixture" >&2
            cat "$TMPDIR/negative.stderr" >&2
            exit 1
          fi
        done

        rg -l 'consensus-engine-operator-approval-v1' src crates config > "$TMPDIR/approval-sites.txt" || true
        printf '%s\n' "$kernel/engine/production/warrant.rs" "$kernel/tests/config/warrants.rs" | sort > "$TMPDIR/allowed.txt"
        sort "$TMPDIR/approval-sites.txt" | diff "$TMPDIR/allowed.txt" -
        touch "$out"
      '';
}
