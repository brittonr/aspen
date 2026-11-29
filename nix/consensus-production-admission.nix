{ pkgs, src }:
{
  # r[verify molten.fabric_consistency.production_admission_decision]
  # The live Raft production-admission registration stays policy-gated and default-deny, and every
  # environment policy it lists names a declared environment whose canonical declaration hashes to
  # the policy's `failure_model_ref`. Its contracts refuse admitting or malformed authoring, its
  # evidence classes match the Rust kernel's, the pinned approval operator is the one the shell
  # compiles in, and only the kernel parser and the kernel and shell test builders name an approval.
  consensus-production-admission-policy =
    pkgs.runCommand "molten-consensus-production-admission-policy"
      {
        nativeBuildInputs = [
          pkgs.nickel
          pkgs.jq
          pkgs.ripgrep
          pkgs.diffutils
          pkgs.b3sum
        ];
        inherit src;
      }
      ''
        set -euo pipefail
        cd "$src"
        dir=config/consensus-production-admission
        kernel=crates/molten-coordination-core/src/roster
        declarations="$TMPDIR/declarations"
        mkdir -p "$declarations"

        nickel format --check "$dir"/*.ncl "$dir"/environments/*.ncl "$dir"/fixtures/*.ncl
        nickel typecheck "$dir/registration.ncl"
        nickel export --format json "$dir/registration.ncl" > "$TMPDIR/registration.json"
        jq -e '.default_decision == "deny"' "$TMPDIR/registration.json"
        jq -e '.production_status == "policy-gated-denied-production"' "$TMPDIR/registration.json"

        # Each declaration file is named after its environment; its failure-model ref is the
        # `blake3:` of its canonical (sorted-key, compact) JSON, as the shell loader computes it.
        for declaration in "$dir"/environments/*.ncl; do
          environment=$(basename "$declaration" .ncl)
          nickel export --format json "$declaration" > "$declarations/$environment.json"
          jq -e --arg environment "$environment" '.environment == $environment' "$declarations/$environment.json"
          printf 'blake3:%s' "$(jq -cSj . "$declarations/$environment.json" | b3sum --no-names)" \
            > "$declarations/$environment.ref"
        done
        jq -e '.approval_window_seconds == 2592000' "$declarations/onix-home-lan-3vm-v1.json"

        # Every listed policy must name a declared environment, bind that declaration's ref, and
        # bound its approval window by the declaration's.
        admits_only_declared() {
          jq -c '.environment_policies[]' "$1" | while read -r policy; do
            environment=$(jq -r '.environment' <<< "$policy")
            [ -f "$declarations/$environment.json" ] || return 1
            [ "$(jq -r '.failure_model_ref' <<< "$policy")" = "$(cat "$declarations/$environment.ref")" ] || return 1
            window=$(jq -r '.approval_window_seconds' "$declarations/$environment.json")
            jq -e --argjson window "$window" '.approval_window_seconds <= $window' <<< "$policy" > /dev/null || return 1
          done
        }
        admits_only_declared "$TMPDIR/registration.json"

        nickel export --format json "$dir/fixtures/synthetic-environment.ncl" > "$TMPDIR/synthetic.json"
        jq -e '.registration.environment_policies | length == 1' "$TMPDIR/synthetic.json"
        declared_ref=$(cat "$declarations/onix-home-lan-3vm-v1.ref")
        jq --arg ref "$declared_ref" \
          '.registration | .environment_policies[0] += {environment: "onix-home-lan-3vm-v1", failure_model_ref: $ref, approval_window_seconds: 2592000}' \
          "$TMPDIR/synthetic.json" > "$TMPDIR/declared.json"
        admits_only_declared "$TMPDIR/declared.json"
        jq '.environment_policies[0].failure_model_ref = "blake3:1111111111111111111111111111111111111111111111111111111111111111"' \
          "$TMPDIR/declared.json" > "$TMPDIR/wrong-ref.json"
        jq '.environment_policies[0].environment = "undeclared-lan"' "$TMPDIR/declared.json" > "$TMPDIR/undeclared.json"
        jq '.environment_policies[0].approval_window_seconds = 2592001' "$TMPDIR/declared.json" > "$TMPDIR/long-window.json"
        for negative in wrong-ref undeclared long-window; do
          if admits_only_declared "$TMPDIR/$negative.json"; then
            echo "policy for an undeclared or mismatched environment was accepted: $negative" >&2
            exit 1
          fi
        done

        sed -n '/^pub const PRODUCTION_EVIDENCE_CLASSES/,/^\];/p' "$kernel/engine/mod.rs" \
          | rg -o '"[a-z-]+",' \
          | tr -d '",' > "$TMPDIR/rust-classes.txt"
        jq -r '.evidence_classes[]' "$TMPDIR/registration.json" > "$TMPDIR/nickel-classes.txt"
        diff "$TMPDIR/rust-classes.txt" "$TMPDIR/nickel-classes.txt"
        rg -q 'PRODUCTION_STATUS_POLICY_GATED: &str = "policy-gated-denied-production"' "$kernel/mod.rs"

        # The shell compiles operators.ncl in and reads the single `public_key_hex = "..."` line;
        # that line must be the value Nickel evaluates.
        nickel export --format json "$dir/operators.ncl" > "$TMPDIR/operators.json"
        jq -e '.production_approval_operator.algorithm == "ed25519"' "$TMPDIR/operators.json"
        jq -r '.production_approval_operator.public_key_hex' "$TMPDIR/operators.json" > "$TMPDIR/evaluated-key.txt"
        rg -o '^\s*public_key_hex = "([0-9a-f]{64})",$' -r '$1' "$dir/operators.ncl" > "$TMPDIR/compiled-key.txt"
        diff "$TMPDIR/evaluated-key.txt" "$TMPDIR/compiled-key.txt"
        jq -r '.production_approval_operator.operator_id' "$TMPDIR/operators.json" > "$TMPDIR/evaluated-operator.txt"
        rg -o '^\s*operator_id = "([A-Za-z0-9_.:-]+)",$' -r '$1' "$dir/operators.ncl" > "$TMPDIR/compiled-operator.txt"
        diff "$TMPDIR/evaluated-operator.txt" "$TMPDIR/compiled-operator.txt"
        rg -q 'consensus-production-admission/operators.ncl' src/fabric_consistency/raft/source/signer.rs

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
        printf '%s\n' \
          "$kernel/engine/production/warrant.rs" \
          "$kernel/tests/config/warrants.rs" \
          src/fabric_consistency/raft/source/tests/fixtures.rs \
          | sort > "$TMPDIR/allowed.txt"
        sort "$TMPDIR/approval-sites.txt" | diff "$TMPDIR/allowed.txt" -
        touch "$out"
      '';
}
