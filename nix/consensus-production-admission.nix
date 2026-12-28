{
  pkgs,
  src,
  startupBindingSource,
}:
{
  # r[verify molten.fabric_consistency.production_admission_decision]
  # r[verify molten.fabric_consistency.production_admission_source_binding]
  # The live Raft production-admission registration stays policy-gated and default-deny, and every
  # environment policy it lists names a declared environment whose canonical declaration hashes to
  # the policy's `failure_model_ref`, and a `blake3:` startup source binding. Its contracts refuse
  # admitting or malformed authoring (a missing or malformed source binding included), its policy
  # schema and evidence classes match the Rust kernel's, and the startup binding's source excludes
  # exactly the registration, so authoring a policy cannot change the binding it names.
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

        nickel format --check "$dir"/*.ncl "$dir"/environments/*.ncl "$dir"/fixtures/*.ncl "$dir"/fixtures/dynamic/*.ncl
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

        # Every listed policy must name a declared environment, bind that declaration's ref, and
        # name a `blake3:` startup source binding.
        admits_only_declared() {
          jq -c '.environment_policies[]' "$1" | while read -r policy; do
            environment=$(jq -r '.environment' <<< "$policy")
            [ -f "$declarations/$environment.json" ] || return 1
            [ "$(jq -r '.failure_model_ref' <<< "$policy")" = "$(cat "$declarations/$environment.ref")" ] || return 1
            jq -e '.source_binding_ref | test("^blake3:[0-9a-f]{64}$")' <<< "$policy" > /dev/null || return 1
          done
        }
        admits_only_declared "$TMPDIR/registration.json"

        # A matching policy: the synthetic contract-positive policy, moved onto the declared
        # environment, is accepted with its source binding.
        nickel export --format json "$dir/fixtures/synthetic-environment.ncl" > "$TMPDIR/synthetic.json"
        jq -e '.registration.environment_policies | length == 1' "$TMPDIR/synthetic.json"
        jq -e '.policy.source_binding_ref | test("^blake3:[0-9a-f]{64}$")' "$TMPDIR/synthetic.json"
        declared_ref=$(cat "$declarations/onix-home-lan-3vm-v1.ref")
        jq --arg ref "$declared_ref" \
          '.registration | .environment_policies[0] += {environment: "onix-home-lan-3vm-v1", failure_model_ref: $ref}' \
          "$TMPDIR/synthetic.json" > "$TMPDIR/declared.json"
        admits_only_declared "$TMPDIR/declared.json"
        jq '.environment_policies[0].failure_model_ref = "blake3:1111111111111111111111111111111111111111111111111111111111111111"' \
          "$TMPDIR/declared.json" > "$TMPDIR/wrong-ref.json"
        jq '.environment_policies[0].environment = "undeclared-lan"' "$TMPDIR/declared.json" > "$TMPDIR/undeclared.json"
        jq '.environment_policies[0].source_binding_ref = "result/binding.json"' "$TMPDIR/declared.json" > "$TMPDIR/path-binding.json"
        jq 'del(.environment_policies[0].source_binding_ref)' "$TMPDIR/declared.json" > "$TMPDIR/unbound.json"
        for negative in wrong-ref undeclared path-binding unbound; do
          if admits_only_declared "$TMPDIR/$negative.json"; then
            echo "policy for an undeclared, mismatched or unbound environment was accepted: $negative" >&2
            exit 1
          fi
        done

        sed -n '/^pub const PRODUCTION_EVIDENCE_CLASSES/,/^\];/p' "$kernel/backend/mod.rs" \
          | rg -o '"[a-z-]+",' \
          | tr -d '",' > "$TMPDIR/rust-classes.txt"
        jq -r '.evidence_classes[]' "$TMPDIR/registration.json" > "$TMPDIR/nickel-classes.txt"
        diff "$TMPDIR/rust-classes.txt" "$TMPDIR/nickel-classes.txt"
        rg -q 'PRODUCTION_STATUS_POLICY_GATED: &str = "policy-gated-denied-production"' "$kernel/mod.rs"
        jq -r '.policy.schema' "$TMPDIR/synthetic.json" > "$TMPDIR/nickel-schema.txt"
        rg -o 'CONSENSUS_ENGINE_PRODUCTION_POLICY_SCHEMA: &str = "([a-z0-9.-]+)"' -r '$1' "$kernel/backend/mod.rs" \
          > "$TMPDIR/rust-schema.txt"
        diff "$TMPDIR/rust-schema.txt" "$TMPDIR/nickel-schema.txt"

        nickel export --format json "$dir/dynamic-declaration.ncl" > /dev/null
        for fixture in "$dir"/fixtures/dynamic/positive-*.ncl; do
          nickel export --format json "$fixture" > /dev/null
        done
        for fixture in "$dir"/fixtures/negative-*.ncl "$dir"/fixtures/dynamic/negative-*.ncl; do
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
        for fixture in missing-source-binding malformed-source-binding; do
          [ -f "$dir/fixtures/negative-$fixture.ncl" ]
        done

        # The startup binding's source is this tree without the registration, and only without it.
        [ ! -e ${startupBindingSource}/$dir/registration.ncl ]
        (cd ${startupBindingSource} && find . -type f | sort) > "$TMPDIR/binding-files.txt"
        (find . -type f | sort) > "$TMPDIR/source-files.txt"
        diff "$TMPDIR/source-files.txt" "$TMPDIR/binding-files.txt" | rg '^[<>]' > "$TMPDIR/excluded.txt" || true
        printf '< ./%s\n' "$dir/registration.ncl" | diff - "$TMPDIR/excluded.txt"
        touch "$out"
      '';
}
