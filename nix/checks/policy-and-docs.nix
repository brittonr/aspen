# Nickel policy/profile checks, schema inventories, dependency-identity checks,
# release policy/candidate/pilot gates, traceability/drift gates, and doc/repo hygiene checks.
{
  pkgs,
  rustToolchain,
  rustLibDir,
  nickelPackage,
  moltenPkg,
  releasePolicyPkg,
  moltenTestBinaries,
  sourceForConfigChecks,
  cairn-validator,
  octet-toolchain,
  valence-src,
  basalt-src,
  artifactSource,
  boundedExecRepository,
  boundedExecRevision,
  hardenedWasmtimeSource,
  mantleWasmVerifierSource,
  choregraphSource,
  worldSnapshotSources,
  executableExtentSource,
  mantleExecutableExtentFixtureBindings,
  schemaMigrationSource,
  transactionalReconciliationSource,
  transactionalReconciliationRid,
}:
let
  vendoredSourcesCheck =
    pkgs.runCommand "molten-vendored-sources"
      {
        src = ../..;
        nativeBuildInputs = [
          pkgs.b3sum
          pkgs.git
          pkgs.python3
          nickelPackage
        ];
      }
      ''
        set -eu
        cd "$src"
        python3 scripts/test_vendored_sources.py
        python3 scripts/vendored-sources.py check --root .
        touch "$out"
      '';
in
{
  vendored-sources = vendoredSourcesCheck;

  executable-extent-consumer =
    assert executableExtentSource != null;
    assert mantleExecutableExtentFixtureBindings != [ ];
    pkgs.runCommand "molten-executable-extent-consumer"
      {
        src = ../..;
        nativeBuildInputs = [
          pkgs.jq
          pkgs.nickel
          pkgs.ripgrep
        ];
      }
      ''
        set -eu
        cd "$src"

        # The producer fixtures' exact Mantle blob identities are verified here.
        test -e ${vendoredSourcesCheck}

        # Product source identities are admitted from parsed manifests and lockfiles above.
        # The focused Octet snapshot retains its own vendored source carrier.
        if rg -n '/home/|\.\./\.\./executable-extent' \
          checks/executable-extent-octet; then
          echo 'focused Octet source contains an ambient sibling path' >&2
          exit 1
        fi
        if rg -n 'executable-extent-(core|conformance|linux)[[:space:]]*=[[:space:]]*\{[[:space:]]*path' \
          Cargo.toml crates/molten-core/Cargo.toml; then
          echo 'executable-extent sibling path is not admitted' >&2
          exit 1
        fi

        nickel format --check \
          schemas/executable-extent/consumer-receipt-contract.ncl \
          schemas/executable-extent/fixtures/*.ncl
        nickel typecheck schemas/executable-extent/fixtures/consumer-receipt.valid.ncl
        nickel export --format json \
          schemas/executable-extent/fixtures/consumer-receipt.valid.ncl \
          > "$TMPDIR/consumer-receipt.json"
        jq -S . \
          tests/fixtures/executable-extent/molten-executable-extent-consumer-receipt.valid.json \
          > "$TMPDIR/checked-consumer-receipt.json"
        jq -S . "$TMPDIR/consumer-receipt.json" \
          > "$TMPDIR/exported-consumer-receipt.json"
        diff -u \
          "$TMPDIR/checked-consumer-receipt.json" \
          "$TMPDIR/exported-consumer-receipt.json"
        for fixture in schemas/executable-extent/fixtures/*.invalid.ncl; do
          if nickel export --format json "$fixture" \
            > "$TMPDIR/invalid.json" 2> "$TMPDIR/invalid.stderr"; then
            echo "invalid executable-extent fixture passed: $fixture" >&2
            exit 1
          fi
        done
        jq -e '.additionalProperties == false' \
          schemas/executable-extent/molten-executable-extent-consumer-receipt-v1.schema.json \
          > /dev/null
        touch "$out"
      '';

  wasm-component-profile =
    pkgs.runCommand "molten-wasm-component-profile"
      {
        nativeBuildInputs = [
          pkgs.nickel
          pkgs.diffutils
          pkgs.b3sum
        ];
        src = sourceForConfigChecks;
      }
      ''
        set -euo pipefail
        cd "$src"
        profile=docs/wasm-component-runtime/profile.ncl
        generated=config/wasm-component-runtime/generated/profile.json
        nickel export "$profile" --format json > "$TMPDIR/profile.json"
        diff -u "$generated" "$TMPDIR/profile.json"
        time_sliced_profile=docs/wasm-component-runtime/time-sliced-profile.ncl
        time_sliced_generated=config/wasm-component-runtime/generated/time-sliced-profile.json
        nickel export "$time_sliced_profile" --format json > "$TMPDIR/time-sliced-profile.json"
        diff -u "$time_sliced_generated" "$TMPDIR/time-sliced-profile.json"
        effect_profile=docs/wasm-component-runtime/effect-profile.ncl
        effect_profile_generated=config/wasm-component-runtime/generated/effect-profile.json
        nickel export "$effect_profile" --format json > "$TMPDIR/effect-profile.json"
        diff -u "$effect_profile_generated" "$TMPDIR/effect-profile.json"
        nickel export --stdin-format json --format json < "$TMPDIR/effect-profile.json" \
          > "$TMPDIR/effect-profile-readback.json"
        diff -u "$effect_profile_generated" "$TMPDIR/effect-profile-readback.json"
        effect_contract=docs/wasm-component-runtime/effect-contract.ncl
        effect_generated=config/wasm-component-runtime/generated/effect-contract.json
        nickel export "$effect_contract" --format json > "$TMPDIR/effect-contract.json"
        diff -u "$effect_generated" "$TMPDIR/effect-contract.json"
        nickel export --stdin-format json --format json < "$TMPDIR/effect-contract.json" \
          > "$TMPDIR/effect-contract-readback.json"
        diff -u "$effect_generated" "$TMPDIR/effect-contract-readback.json"
        host_policy=docs/wasm-component-runtime/host-policy.ncl
        host_policy_generated=config/wasm-component-runtime/generated/host-policy.json
        nickel export "$host_policy" --format json > "$TMPDIR/host-policy.json"
        diff -u "$host_policy_generated" "$TMPDIR/host-policy.json"
        expected_wit_hash=83be349bb27975ada30dbe60817c5404df7862babdf02ae229b399886e76d5e8
        printf '%s  %s\n' "$expected_wit_hash" wit/molten-component-runtime/runtime.wit \
          | b3sum --check
        expected_effect_wit_hash=9478f7ddd9380bcbe898f2101d615674067e0f167ddc6f0fc345553751b5eaa2
        test "$(nickel export "$effect_contract" --field wit.source_ref --format text)" \
          = "blake3:$expected_effect_wit_hash"
        printf '%s  %s\n' "$expected_effect_wit_hash" wit/molten-component-effects/runtime.wit \
          | b3sum --check
        for fixture in \
          docs/wasm-component-runtime/fixtures/negative/stale-cohort.ncl \
          docs/wasm-component-runtime/fixtures/negative/incomplete-cohort.ncl \
          docs/wasm-component-runtime/fixtures/negative/ambient-wasi.ncl \
          docs/wasm-component-runtime/fixtures/negative/nondeterministic-growth.ncl \
          docs/wasm-component-runtime/fixtures/negative/effect-contract-wasi-import.ncl \
          docs/wasm-component-runtime/fixtures/negative/effect-contract-extra-operation.ncl \
          docs/wasm-component-runtime/fixtures/negative/effect-contract-execution-admitted.ncl \
          docs/wasm-component-runtime/fixtures/negative/effect-contract-max-depth.ncl \
          docs/wasm-component-runtime/fixtures/negative/effect-profile-wrong-world.ncl \
          docs/wasm-component-runtime/fixtures/negative/effect-profile-missing-import.ncl \
          docs/wasm-component-runtime/fixtures/negative/effect-contract-max-nodes.ncl
        do
          if nickel export "$fixture" --format json > "$TMPDIR/negative.json" 2> "$TMPDIR/negative.err"; then
            echo "negative Wasm component profile fixture unexpectedly exported: $fixture" >&2
            exit 1
          fi
        done
        touch "$out"
      '';

  wasm-component-performance-profile =
    pkgs.runCommand "molten-wasm-component-performance-profile"
      {
        nativeBuildInputs = [
          pkgs.nickel
          pkgs.diffutils
          pkgs.gnugrep
        ];
        src = sourceForConfigChecks;
      }
      ''
        set -euo pipefail
        cd "$src"
        profile=docs/wasm-component-performance/profile.ncl
        generated=config/wasm-component-performance/generated/profile.json
        nickel export "$profile" --format json > "$TMPDIR/profile.json"
        diff -u "$generated" "$TMPDIR/profile.json"
        grep -q 'c18bbe75803a6a610f7ff3b15549c927c6e02667' "$generated"
        for fixture in docs/wasm-component-performance/fixtures/negative/*.ncl
        do
          if nickel export "$fixture" --format json > "$TMPDIR/negative.json" 2> "$TMPDIR/negative.err"; then
            echo "negative Wasm performance profile fixture unexpectedly exported: $fixture" >&2
            exit 1
          fi
        done
        if grep -R -E 'Command::new\([^)]*(wizer|precompile)' src/wasm/performance; then
          echo "Wasm performance shell must not invoke Wizer or precompile tools" >&2
          exit 1
        fi
        touch "$out"
      '';

  fabric-execution-profile =
    pkgs.runCommand "molten-fabric-execution-profile"
      {
        nativeBuildInputs = [
          pkgs.diffutils
          pkgs.nickel
          pkgs.ripgrep
        ];
        src = sourceForConfigChecks;
      }
      ''
        set -euo pipefail
        cd "$src"
        profile=docs/fabric-execution/profile.ncl
        generated=docs/fabric-execution/generated/profile.json
        nickel format --check \
          docs/fabric-execution/contracts.ncl \
          "$profile" \
          docs/fabric-execution/fixtures/valid.ncl \
          docs/fabric-execution/fixtures/negative/*.ncl
        nickel export "$profile" --format json > "$TMPDIR/profile.json"
        diff -u "$generated" "$TMPDIR/profile.json"
        nickel export docs/fabric-execution/fixtures/valid.ncl --format json \
          > "$TMPDIR/valid.json"
        for fixture in docs/fabric-execution/fixtures/negative/*.ncl
        do
          if nickel export "$fixture" --format json > "$TMPDIR/negative.json" 2> "$TMPDIR/negative.err"; then
            echo "negative execution profile fixture unexpectedly exported: $fixture" >&2
            exit 1
          fi
        done
        rg -Fq '${boundedExecRepository}' Cargo.toml flake.nix
        rg -Fq '${boundedExecRevision}' Cargo.toml Cargo.lock flake.nix flake.lock
        if rg -n 'bounded-exec[[:space:]]*=[[:space:]]*\{[^}]*path[[:space:]]*=' Cargo.toml; then
          echo 'mutable Bounded Exec path dependency is not admitted' >&2
          exit 1
        fi
        if rg -n 'std::process::Command|Command::new' crates/molten-fabric-execution/src; then
          echo 'execution adapter bypasses the pinned Bounded Exec mechanism' >&2
          exit 1
        fi
        test "$(rg -l 'pub trait ExecutionFabricPort' crates/molten-fabric-execution/src | wc -l)" -eq 1
        rg -Fq 'pub trait ExecutionFabricPort' crates/molten-fabric-execution/src/ports.rs
        touch "$out"
      '';

  native-system-extension-host-profile =
    pkgs.runCommand "molten-native-system-extension-host-profile"
      {
        nativeBuildInputs = [
          pkgs.diffutils
          pkgs.nickel
          pkgs.ripgrep
        ];
        src = sourceForConfigChecks;
      }
      ''
        set -euo pipefail
        cd "$src"
        profile=docs/native-system-extension-host/profile.ncl
        generated=docs/native-system-extension-host/generated/profile.json
        nickel format --check \
          docs/native-system-extension-host/contracts.ncl \
          "$profile" \
          docs/native-system-extension-host/fixtures/valid.ncl \
          docs/native-system-extension-host/fixtures/negative/*.ncl
        nickel export "$profile" --format json > "$TMPDIR/profile.json"
        diff -u "$generated" "$TMPDIR/profile.json"
        nickel export docs/native-system-extension-host/fixtures/valid.ncl --format json \
          > "$TMPDIR/valid.json"
        for fixture in docs/native-system-extension-host/fixtures/negative/*.ncl
        do
          if nickel export "$fixture" --format json > "$TMPDIR/negative.json" 2> "$TMPDIR/negative.err"; then
            echo "negative native-host profile fixture unexpectedly exported: $fixture" >&2
            exit 1
          fi
        done
        if rg -n 'std::process::Command|Command::new' src/system_extension/native_host; then
          echo 'native host bypasses the bounded execution fabric port' >&2
          exit 1
        fi
        if rg -n -i 'kiln|mantle|cairn' \
          --glob '!**/tests.rs' \
          --glob '!tests/**' \
          crates/molten-core/src/system_extension/native_host \
          src/system_extension/native_host \
          src/node/nativesystemextension.rs; then
          echo 'native host contains a workload-specific branch' >&2
          exit 1
        fi
        if rg -n 'std::(fs|net|process|env)' \
          crates/molten-core/src/system_extension/native_host; then
          echo 'native host functional core contains ambient value I/O' >&2
          exit 1
        fi
        require_literal() {
          literal="$1"
          shift
          if ! rg -Fq -- "$literal" "$@"; then
            echo "native host profile source requirement missing: '$literal' in $*" >&2
            exit 1
          fi
        }
        # Type paths may be imported or qualified; import-qualification codemods must not break the scan.
        type_path='(?:[A-Za-z_][A-Za-z0-9_]*::)*'
        test "$(rg -l 'pub trait NativeCallbackValuePort' src/system_extension/native_host | wc -l)" -eq 1
        require_literal 'NativeCallbackValuePort' src/system_extension/native_host/materialization.rs
        require_literal '.materialize(' src/system_extension/native_host/executor.rs src/system_extension/native_host/parts/executor
        require_literal '.publish(' src/system_extension/native_host/executor.rs src/system_extension/native_host/parts/executor
        # r[verify molten.system_extension.native_host.effect_completion_value]
        if ! rg -Pq "\bmaterialized_output\s*:\s*Option\s*<\s*$type_path""NativeCallbackValue\s*>" \
          src/system_extension/canonical.rs src/system_extension/parts/canonical; then
          echo 'canonical effect completion no longer carries an optional materialized NativeCallbackValue' >&2
          exit 1
        fi
        require_literal 'molten.system-extension.effect-completion.v2' crates/molten-core/src/system_extension/mod.rs
        require_literal 'admit_materialized_effect_output' src/system_extension/native_host/service.rs src/system_extension/native_host/parts/service
        require_literal 'ExecutionFabricPort' src/system_extension/native_host/executor.rs src/system_extension/native_host/parts/executor
        require_literal 'NativeHostJournal' src/system_extension/native_host/journal.rs src/system_extension/native_host/parts/journal
        require_literal 'molten-native-extension-fixture' Cargo.toml
        touch "$out"
      '';

  fabric-membership-placement-profile =
    pkgs.runCommand "molten-fabric-membership-placement-profile"
      {
        nativeBuildInputs = [
          pkgs.nickel
          pkgs.diffutils
        ];
        src = sourceForConfigChecks;
      }
      ''
        set -euo pipefail
        cd "$src"
        profile=docs/fabric-membership-placement/profile.ncl
        generated=docs/fabric-membership-placement/generated/profile.json
        nickel export "$profile" --format json > "$TMPDIR/profile.json"
        diff -u "$generated" "$TMPDIR/profile.json"
        for fixture in docs/fabric-membership-placement/fixtures/negative/*.ncl
        do
          if nickel export "$fixture" --format json > "$TMPDIR/negative.json" 2> "$TMPDIR/negative.err"; then
            echo "negative membership profile fixture unexpectedly exported: $fixture" >&2
            exit 1
          fi
        done
        touch "$out"
      '';

  fabric-cryptographic-identity-profile =
    pkgs.runCommand "molten-fabric-cryptographic-identity-profile"
      {
        nativeBuildInputs = [
          pkgs.nickel
          pkgs.diffutils
        ];
        src = sourceForConfigChecks;
      }
      ''
        set -euo pipefail
        cd "$src"
        profile=docs/fabric-cryptographic-identity/profile.ncl
        generated=docs/fabric-cryptographic-identity/generated/profile.json
        nickel export "$profile" --format json > "$TMPDIR/profile.json"
        diff -u "$generated" "$TMPDIR/profile.json"
        nickel export docs/fabric-cryptographic-identity/fixtures/positive/tpm2-sealed.ncl \
          --format json > "$TMPDIR/tpm2-sealed.json"
        for fixture in docs/fabric-cryptographic-identity/fixtures/negative/*.ncl
        do
          if nickel export "$fixture" --format json > "$TMPDIR/negative.json" 2> "$TMPDIR/negative.err"; then
            echo "negative cryptographic identity profile fixture unexpectedly exported: $fixture" >&2
            exit 1
          fi
        done
        touch "$out"
      '';

  fabric-observability-profile =
    pkgs.runCommand "molten-fabric-observability-profile"
      {
        nativeBuildInputs = [
          pkgs.nickel
          pkgs.diffutils
        ];
        src = sourceForConfigChecks;
      }
      ''
        set -euo pipefail
        cd "$src"
        profile=docs/fabric-observability/profile.ncl
        generated=docs/fabric-observability/generated/profile.json
        nickel export "$profile" --format json > "$TMPDIR/profile.json"
        diff -u "$generated" "$TMPDIR/profile.json"
        for fixture in docs/fabric-observability/fixtures/negative/*.ncl
        do
          if nickel export "$fixture" --format json > "$TMPDIR/negative.json" 2> "$TMPDIR/negative.err"; then
            echo "negative observability profile fixture unexpectedly exported: $fixture" >&2
            exit 1
          fi
        done
        touch "$out"
      '';

  live-reliability-profiles =
    pkgs.runCommand "molten-live-reliability-profiles"
      {
        nativeBuildInputs = [ nickelPackage ];
        src = sourceForConfigChecks;
      }
      ''
        set -euo pipefail
        fixture="$src/config/live-reliability/fixtures/fault-authoring.ncl"
        mkdir -p "$out"
        nickel export "$fixture" --field accepted --color never > "$out/profiles.json"
        # Real-host campaign selections (molten reliability campaign --config) over guests.
        nickel export "$src/config/live-reliability/fixtures/cohort-campaign.ncl" --color never \
          > "$out/cohort-campaigns.json"
        # Only the snapshot catch-up selection declares the catch-up heal deadline.
        cohort="$src/config/live-reliability/fixtures/cohort-campaign.ncl"
        selected() { nickel export "$cohort" --field "$1.scenario.fault.$2" --color never; }
        test "$(selected snapshot_catch_up heal_deadline_ms)" = 3600000
        test "$(selected snapshot_catch_up fault.snapshot_catch_up)" = true
        test "$(selected process_restart heal_deadline_ms)" = 120000
        # The disk loss keeps the generic heal bound and targets the deployment's named member.
        test "$(selected disk_loss heal_deadline_ms)" = 120000
        test "$(selected disk_loss fault.endpoint)" = '"172.16.1.10:7500"'
        for name in restart_over_heal partition_over_heal restart_outside_cohort \
          partition_overlap partition_incomplete short_recovery unsupported supplied_effect \
          majority_stop_all majority_stop_minority majority_stop_outside_cohort \
          majority_stop_over_heal vm_reboot_over_heal vm_power_loss_over_heal \
          restart_catch_up_heal restart_catch_up_mark catch_up_over_heal catch_up_unmarked \
          catch_up_long_recovery catch_up_outside_cohort catch_up_over_down catch_up_long_down \
          disk_loss_over_heal disk_loss_outside_cohort disk_loss_reboot_heal \
          disk_loss_several_members disk_loss_catch_up_mark
        do
          if nickel export "$fixture" --field "denied.$name" --color never > /dev/null 2> "$TMPDIR/negative.err"; then
            echo "negative live reliability profile unexpectedly exported: $name" >&2
            exit 1
          fi
          grep -F 'contract broken' "$TMPDIR/negative.err"
          printf '%s denied\n' "$name" >> "$out/denials.txt"
        done
      '';

  spacewasm-operator-profile =
    pkgs.runCommand "molten-spacewasm-operator-profile"
      {
        nativeBuildInputs = [ nickelPackage ];
        src = sourceForConfigChecks;
      }
      ''
        set -euo pipefail
        fixture="$src/config/spacewasm/fixtures/operator-authoring.ncl"
        mkdir -p "$out"
        nickel export "$fixture" --field accepted --color never > "$out/configurations.json"
        for name in missing_cohort missing_probe malformed_verifier_digest ambient_verifier \
          wrong_octet_identity traversal unexpected_field wrong_engine promote wrong_host_fixture
        do
          if nickel export "$fixture" --field "denied.$name" --color never > /dev/null 2> "$TMPDIR/negative.err"; then
            echo "negative SpaceWasm operator profile unexpectedly exported: $name" >&2
            exit 1
          fi
          case "$name" in
            missing_cohort) grep -F 'missing definition for `cohort_identity`' "$TMPDIR/negative.err" ;;
            missing_probe) grep -F 'missing definition for `probe_blake3`' "$TMPDIR/negative.err" ;;
            *) grep -F 'contract broken' "$TMPDIR/negative.err" ;;
          esac
          printf '%s denied\n' "$name" >> "$out/denials.txt"
        done
      '';

  world-benchmark-profile =
    pkgs.runCommand "molten-world-benchmark-profile"
      {
        nativeBuildInputs = [
          pkgs.nickel
          pkgs.diffutils
        ];
        src = sourceForConfigChecks;
      }
      ''
        set -euo pipefail
        cd "$src"
        for profile in config/world-benchmark/profiles/*.ncl
        do
          name="$(basename "$profile" .ncl)"
          nickel export "$profile" --format json > "$TMPDIR/$name.json"
          diff -u "config/world-benchmark/generated/$name.json" "$TMPDIR/$name.json"
        done
        for fixture in config/world-benchmark/fixtures/negative/*.ncl
        do
          if nickel export "$fixture" --format json > "$TMPDIR/negative.json" 2> "$TMPDIR/negative.err"; then
            echo "negative world benchmark fixture unexpectedly exported: $fixture" >&2
            exit 1
          fi
        done
        test -f ${worldSnapshotSources.chaoscontrol}/crates/chaoscontrol-snapshot-descriptor/src/lib.rs
        touch "$out"
      '';

  world-faults-profile =
    pkgs.runCommand "molten-world-faults-profile"
      {
        nativeBuildInputs = [
          pkgs.diffutils
          pkgs.nickel
        ];
        src = sourceForConfigChecks;
      }
      ''
        set -euo pipefail
        cd "$src"
        nickel format --check \
          config/world-faults/contracts.ncl \
          config/world-faults/profiles/local-deterministic.ncl \
          config/world-faults/fixtures/positive/*.ncl \
          config/world-faults/fixtures/negative/*.ncl
        nickel export config/world-faults/profiles/local-deterministic.ncl \
          --format json --output "$TMPDIR/local-deterministic.json"
        cmp config/world-faults/generated/local-deterministic.json \
          "$TMPDIR/local-deterministic.json"
        for fixture in config/world-faults/fixtures/positive/*.ncl
        do
          nickel export "$fixture" --format json --output "$TMPDIR/positive.json"
        done
        for fixture in config/world-faults/fixtures/negative/*.ncl
        do
          if nickel export "$fixture" --format json \
            > "$TMPDIR/negative.json" 2> "$TMPDIR/negative.err"; then
            echo "negative world fault fixture unexpectedly exported: $fixture" >&2
            exit 1
          fi
        done
        touch "$out"
      '';

  world-state-oracle-profile =
    pkgs.runCommand "molten-world-state-oracle-profile"
      {
        nativeBuildInputs = [
          pkgs.diffutils
          pkgs.nickel
        ];
        src = sourceForConfigChecks;
      }
      ''
        set -euo pipefail
        cd "$src"
        nickel format --check \
          config/world-state-oracle/*.ncl \
          config/world-state-oracle/fixtures/negative/*.ncl
        nickel export config/world-state-oracle/ledger.ncl \
          --format json --output "$TMPDIR/ledger.json"
        cmp config/world-state-oracle/generated/ledger.json \
          "$TMPDIR/ledger.json"
        nickel export config/world-state-oracle/source.ncl \
          --format json --output "$TMPDIR/source.json"
        cmp config/world-state-oracle/generated/source.json \
          "$TMPDIR/source.json"
        for fixture in config/world-state-oracle/fixtures/negative/*.ncl
        do
          if nickel export "$fixture" --format json \
            > "$TMPDIR/negative.json" 2> "$TMPDIR/negative.err"; then
            echo "negative world state oracle fixture unexpectedly exported: $fixture" >&2
            exit 1
          fi
        done
        touch "$out"
      '';

  # r[verify aspen.marble_store.boundary]
  marble-store-config =
    pkgs.runCommand "molten-marble-store-config"
      {
        nativeBuildInputs = [
          pkgs.diffutils
          pkgs.nickel
          pkgs.ripgrep
        ];
        src = sourceForConfigChecks;
      }
      ''
        set -euo pipefail
        cd "$src"
        nickel format --check \
          config/marble-store/*.ncl \
          config/marble-store/fixtures/negative/*.ncl
        nickel export config/marble-store/selection.ncl \
          --format json --output "$TMPDIR/selection.json"
        cmp config/marble-store/generated/selection.json "$TMPDIR/selection.json"
        nickel export config/marble-store/decision.ncl \
          --format json --output "$TMPDIR/decision.json"
        cmp config/marble-store/generated/decision.json "$TMPDIR/decision.json"
        for fixture in config/marble-store/fixtures/negative/*.ncl
        do
          if nickel export "$fixture" --format json \
            > "$TMPDIR/negative.json" 2> "$TMPDIR/negative.err"; then
            echo "negative marble store fixture unexpectedly exported: $fixture" >&2
            exit 1
          fi
        done
        if rg -n 'std::fs|std::path|std::env|std::time|std::thread|\b(marble|art)::|std::process|println!|eprintln!' \
          crates/molten-core/src/marble_store; then
          echo "effect or storage-crate type leaked into the marble store core" >&2
          exit 1
        fi
        touch "$out"
      '';

  # r[verify molten.fabric_simulation.protocol_oracle_validation]
  protocol-oracle-profile =
    pkgs.runCommand "molten-protocol-oracle-profile"
      {
        nativeBuildInputs = [
          pkgs.diffutils
          pkgs.nickel
        ];
        src = sourceForConfigChecks;
      }
      ''
        set -euo pipefail
        cd "$src"
        nickel format --check \
          config/protocol-oracle/*.ncl \
          config/protocol-oracle/fixtures/positive/*.ncl \
          config/protocol-oracle/fixtures/negative/*.ncl
        nickel export config/protocol-oracle/profile.ncl \
          --format json --output "$TMPDIR/profile.json"
        cmp config/protocol-oracle/generated/profile.json "$TMPDIR/profile.json"
        nickel export config/protocol-oracle/consumer-contract.ncl \
          --format json --output "$TMPDIR/consumer-contract.json"
        cmp config/protocol-oracle/generated/consumer-contract.json "$TMPDIR/consumer-contract.json"
        for fixture in config/protocol-oracle/fixtures/positive/*.ncl
        do
          nickel export "$fixture" --format json > "$TMPDIR/positive.json"
        done
        for fixture in config/protocol-oracle/fixtures/negative/*.ncl
        do
          if nickel export "$fixture" --format json \
            > "$TMPDIR/negative.json" 2> "$TMPDIR/negative.err"; then
            echo "negative protocol oracle fixture unexpectedly exported: $fixture" >&2
            exit 1
          fi
        done
        touch "$out"
      '';

  prolly-map-profile =
    pkgs.runCommand "molten-prolly-map-profile"
      {
        nativeBuildInputs = [
          pkgs.diffutils
          pkgs.nickel
          pkgs.ripgrep
        ];
        src = sourceForConfigChecks;
      }
      ''
        set -euo pipefail
        cd "$src"
        nickel format --check \
          config/prolly-map/*.ncl \
          config/prolly-map/fixtures/negative/*.ncl
        nickel export config/prolly-map/profile.ncl \
          --format json --output "$TMPDIR/profile.json"
        cmp config/prolly-map/generated/profile.json "$TMPDIR/profile.json"
        nickel export config/prolly-map/benchmark.ncl \
          --format json --output "$TMPDIR/benchmark.json"
        cmp config/prolly-map/generated/benchmark.json "$TMPDIR/benchmark.json"
        nickel export config/prolly-map/proof-obligations.ncl \
          --format json --output "$TMPDIR/proof-obligations.json"
        cmp config/prolly-map/generated/proof-obligations.json \
          "$TMPDIR/proof-obligations.json"
        for fixture in config/prolly-map/fixtures/negative/*.ncl
        do
          if nickel export "$fixture" --format json \
            > "$TMPDIR/negative.json" 2> "$TMPDIR/negative.err"; then
            echo "negative Prolly map fixture unexpectedly exported: $fixture" >&2
            exit 1
          fi
        done
        if rg -n 'std::fs|std::path|std::env|std::time|redb::|cap_std::|std::process|println!|eprintln!' \
          crates/molten-core/src/prolly_map; then
          echo "effect or infrastructure type leaked into the Prolly map core" >&2
          exit 1
        fi
        touch "$out"
      '';

  coordination-delivery-profile =
    pkgs.runCommand "molten-coordination-delivery-profile"
      {
        nativeBuildInputs = [
          pkgs.diffutils
          pkgs.nickel
          pkgs.ripgrep
        ];
        src = sourceForConfigChecks;
      }
      ''
        set -euo pipefail
        cd "$src"
        nickel format --check \
          config/coordination-delivery/*.ncl \
          config/coordination-delivery/fixtures/negative/*.ncl
        nickel export config/coordination-delivery/profile.ncl \
          --format json --output "$TMPDIR/profile.json"
        cmp config/coordination-delivery/generated/profile.json \
          "$TMPDIR/profile.json"
        for fixture in config/coordination-delivery/fixtures/negative/*.ncl
        do
          if nickel export "$fixture" --format json \
            > "$TMPDIR/negative.json" 2> "$TMPDIR/negative.err"; then
            echo "negative coordination delivery fixture unexpectedly exported: $fixture" >&2
            exit 1
          fi
        done
        if rg -n 'std::fs|std::path|std::env|std::time|redb::|cap_std::|std::process|println!|eprintln!' \
          crates/molten-core/src/coordination_delivery; then
          echo "effect or infrastructure type leaked into the coordination delivery core" >&2
          exit 1
        fi
        rg -Fq 'pub trait DeliveryCommitPort' \
          crates/molten-coordination-delivery/src/ports.rs
        rg -Fq 'pub trait DeliveryTimerPort' \
          crates/molten-coordination-delivery/src/ports.rs
        rg -Fq 'pub trait DeliveryStatusPort' \
          crates/molten-coordination-delivery/src/ports.rs
        touch "$out"
      '';

  addressable-actor-profile =
    pkgs.runCommand "molten-addressable-actor-profile"
      {
        nativeBuildInputs = [
          pkgs.diffutils
          pkgs.nickel
          pkgs.ripgrep
        ];
        src = sourceForConfigChecks;
      }
      ''
        set -euo pipefail
        cd "$src"
        nickel format --check \
          config/addressable-actor/*.ncl \
          config/addressable-actor/fixtures/negative/*.ncl
        nickel export config/addressable-actor/profile.ncl \
          --format json --output "$TMPDIR/profile.json"
        cmp config/addressable-actor/generated/profile.json \
          "$TMPDIR/profile.json"
        for fixture in config/addressable-actor/fixtures/negative/*.ncl
        do
          if nickel export "$fixture" --format json \
            > "$TMPDIR/negative.json" 2> "$TMPDIR/negative.err"; then
            echo "negative addressable actor fixture unexpectedly exported: $fixture" >&2
            exit 1
          fi
        done
        if rg -n 'std::fs|std::path|std::env|std::time|redb::|cap_std::|std::process|println!|eprintln!' \
          crates/molten-core/src/addressable_actor; then
          echo "effect or infrastructure type leaked into the addressable actor core" >&2
          exit 1
        fi
        rg -Fq 'pub trait ActorCommitPort' src/addressable_actor/ports.rs
        rg -Fq 'pub trait ActorEffectPort' src/addressable_actor/ports.rs
        rg -Fq 'pub trait ActorStatusPort' src/addressable_actor/ports.rs
        touch "$out"
      '';

  world-operator-profile =
    pkgs.runCommand "molten-world-operator-profile"
      {
        nativeBuildInputs = [
          moltenPkg
          pkgs.diffutils
          pkgs.nickel
        ];
        src = sourceForConfigChecks;
      }
      ''
        set -euo pipefail
        cd "$src"
        mkdir -p "$TMPDIR/logical" "$TMPDIR/opaque"
        nickel export config/world-operator/profiles/logical-dogfood.ncl \
          --format json --output "$TMPDIR/logical/request.json"
        diff -u tests/fixtures/world-operator/logical/request.json \
          "$TMPDIR/logical/request.json"
        molten world plan \
          --request "$TMPDIR/logical/request.json" \
          --out "$TMPDIR/logical/plan.preserves" \
          --receipt-out "$TMPDIR/logical/receipt.preserves" \
          --summary-out "$TMPDIR/logical/summary.preserves" \
          > "$TMPDIR/logical/terminal.txt"
        cmp tests/fixtures/world-operator/logical/plan.preserves \
          "$TMPDIR/logical/plan.preserves"
        cmp tests/fixtures/world-operator/logical/receipt.preserves \
          "$TMPDIR/logical/receipt.preserves"
        cmp tests/fixtures/world-operator/logical/summary.preserves \
          "$TMPDIR/logical/summary.preserves"
        nickel export config/world-operator/profiles/opaque-replay.ncl \
          --format json --output "$TMPDIR/opaque/request.json"
        diff -u tests/fixtures/world-operator/opaque/request.json \
          "$TMPDIR/opaque/request.json"
        molten world replay \
          --request "$TMPDIR/opaque/request.json" \
          --plan-out "$TMPDIR/opaque/plan.preserves" \
          --receipt-out "$TMPDIR/opaque/receipt.preserves" \
          --summary-out "$TMPDIR/opaque/summary.preserves" \
          > "$TMPDIR/opaque/terminal.txt"
        cmp tests/fixtures/world-operator/opaque/plan.preserves \
          "$TMPDIR/opaque/plan.preserves"
        cmp tests/fixtures/world-operator/opaque/receipt.preserves \
          "$TMPDIR/opaque/receipt.preserves"
        cmp tests/fixtures/world-operator/opaque/summary.preserves \
          "$TMPDIR/opaque/summary.preserves"
        for fixture in config/world-operator/fixtures/negative/*.ncl
        do
          if nickel export "$fixture" --format json \
            > "$TMPDIR/negative.json" 2> "$TMPDIR/negative.err"; then
            echo "negative world operator fixture unexpectedly exported: $fixture" >&2
            exit 1
          fi
        done
        touch "$out"
      '';

  release-dependency-profile =
    pkgs.runCommand "molten-release-dependency-profile"
      {
        nativeBuildInputs = [
          releasePolicyPkg
          pkgs.nickel
        ];
        src = sourceForConfigChecks;
      }
      ''
        set -euo pipefail
        cp -R $src source
        chmod -R u+w source
        cd source
        molten-release-policy \
          --root . \
          --evidence-source valence-integrity=${valence-src} \
          --evidence-source octet-cutover=${octet-toolchain} \
          --evidence-source hardened-wasmtime-resumable=${hardenedWasmtimeSource} \
          --evidence-source mantle-wasm-consumer-verifier=${mantleWasmVerifierSource} \
          > "$out"
        nickel export config/release-dependencies/fixtures/positive/exact-pins.ncl \
          > "$TMPDIR/release-profile-positive.json"
        for fixture in config/release-dependencies/fixtures/negative/*.ncl
        do
          if nickel export "$fixture" > "$TMPDIR/release-profile-negative.json" 2> "$TMPDIR/release-profile-negative.err"; then
            echo "negative release dependency fixture unexpectedly exported: $fixture" >&2
            exit 1
          fi
        done
      '';

  # r[impl molten.prod_release_profile.executable_gate]
  # r[verify molten.prod_release_profile.executable_gate]
  # r[impl molten.prod_release_profile.fixture_non_claim]
  # r[verify molten.prod_release_profile.fixture_non_claim]
  release-profile-validation =
    pkgs.runCommand "molten-release-profile-validation"
      {
        nativeBuildInputs = [ moltenPkg ];
      }
      ''
        set -euo pipefail
        fixture_ref=blake3:a043cb9fc4524bda0424a13e2ff02772cce5b0dd9692db4f8dc62b2b0d2e4274
        placeholder_ref=blake3:0000000000000000000000000000000000000000000000000000000000000000
        valence_policy_hash=8f5174292fe31f8fc364dc8f49560b21581f2cf01e54ae3fe8820c6d90d62f65
        run_profile() {
          local source_gate_ref="$1"
          shift
          molten test gate release-profile \
            --profile-id release-profile-conformance-fixture \
            --tier release \
            --source-gate-ref "$source_gate_ref" \
            --policy-ref "$fixture_ref" \
            --octet-ref "$fixture_ref" \
            --cairn-ref "$fixture_ref" \
            --stack-provenance-ref "$fixture_ref" \
            --production-profile-ref "$fixture_ref" \
            --expected-generated-export-ref "$fixture_ref" \
            --actual-generated-export-ref "$fixture_ref" \
            --stack-provenance-required \
            --accepted-valence-policy-hash "$valence_policy_hash" \
            --caveat validator-wiring-fixture-only \
            "$@"
        }

        run_profile "$fixture_ref" \
          --candidate-ref "$fixture_ref" \
          --out "$out"
        grep -q release-profile-validation-v1 "$out"
        grep -q 'candidate-ref' "$out"
        grep -q pass "$out"

        if run_profile "$fixture_ref" \
          --out "$TMPDIR/missing-candidate.preserves"; then
          echo "missing candidate release profile unexpectedly passed" >&2
          exit 1
        fi
        grep -q missing-release-candidate-ref "$TMPDIR/missing-candidate.preserves"

        if run_profile "$placeholder_ref" \
          --candidate-ref "$fixture_ref" \
          --out "$TMPDIR/placeholder-source.preserves"; then
          echo "placeholder source release profile unexpectedly passed" >&2
          exit 1
        fi
        grep -q placeholder-release-ref "$TMPDIR/placeholder-source.preserves"
      '';

  # r[impl molten.prod_release_candidate.evidence_source_binding]
  # r[verify molten.prod_release_candidate.evidence_source_binding]
  # r[impl molten.prod_release_candidate.evidence_binding_non_claim]
  release-candidate-binding =
    pkgs.runCommand "molten-release-candidate-binding"
      {
        nativeBuildInputs = [ moltenPkg ];
      }
      ''
        set -euo pipefail
        candidate_ref=blake3:d54663d8d304af6d5f486ead64a51c06d74e1ab6320f62b2c6e9864dfe5f33c6
        artifact_ref=blake3:a043cb9fc4524bda0424a13e2ff02772cce5b0dd9692db4f8dc62b2b0d2e4274
        other_candidate_ref=blake3:6c0498ca351e3817c49603bc14dede0ecc22c5df9718c8f0ffa71f31aba38203
        binding="$artifact_ref@$candidate_ref"
        run_candidate() {
          local rust_binding="$1"
          shift
          molten test prod-soak release-candidate-gate \
            --candidate release-candidate-binding-conformance-fixture \
            --source-ref "$candidate_ref" \
            --rust-validation-binding "$rust_binding" \
            --nextest-binding "$binding" \
            --nix-check-binding "$binding" \
            --cairn-validation-binding "$binding" \
            --octet-binding "$binding" \
            --dogfood-binding "$binding" \
            --bundle-verify-binding "$binding" \
            --promotion-binding "$binding" \
            --export-verify-binding "$binding" \
            --pilot-decision-binding "$binding" \
            "$@"
        }

        run_candidate "$binding" --out "$out"
        grep -q prod-release-candidate-gate-v2 "$out"
        grep -q candidate-evidence "$out"
        grep -q "$candidate_ref" "$out"
        grep -q all-evidence-candidate-bound "$out"

        mismatch_binding="$artifact_ref@$other_candidate_ref"
        if run_candidate "$mismatch_binding" \
          --out "$TMPDIR/mismatch.preserves" \
          > "$TMPDIR/mismatch.stdout" \
          2> "$TMPDIR/mismatch.stderr"; then
          echo "mixed-candidate release evidence unexpectedly passed" >&2
          exit 1
        fi
        grep -q 'Rust validation candidate source mismatch' "$TMPDIR/mismatch.stderr"
      '';

  # r[verify molten.prod_release.pilot_candidate_freeze]
  # r[verify molten.prod_release.pilot_evidence_publication]
  release-pilot-manifest =
    pkgs.runCommand "molten-release-pilot-manifest"
      {
        nativeBuildInputs = [ pkgs.nickel ];
        src = sourceForConfigChecks;
      }
      ''
        set -euo pipefail
        cd "$src"
        nickel typecheck release/molten-0.1.0-pilot-contracts.ncl
        nickel export release/molten-0.1.0-pilot.ncl > "$TMPDIR/manifest.json"
        if nickel export release/fixtures/negative/mixed-source.ncl \
          > "$TMPDIR/mixed-source.json" \
          2> "$TMPDIR/mixed-source.stderr"; then
          echo "mixed-source pilot manifest unexpectedly passed" >&2
          exit 1
        fi
        grep -q 'contract broken by a value' "$TMPDIR/mixed-source.stderr"
        mkdir -p "$out"
        cp "$TMPDIR/manifest.json" "$out/manifest.json"
      '';

  content-store-adapter-profile =
    pkgs.runCommand "molten-content-store-adapter-profile"
      {
        nativeBuildInputs = [
          pkgs.nickel
          pkgs.diffutils
        ];
        src = sourceForConfigChecks;
      }
      ''
        set -euo pipefail
        cd "$src"
        profile=docs/content-store-adapter/profile.ncl
        generated=docs/content-store-adapter/generated/profile.json
        nickel export "$profile" --format json > "$TMPDIR/profile.json"
        diff -u "$generated" "$TMPDIR/profile.json"
        for fixture in docs/content-store-adapter/fixtures/negative/*.ncl
        do
          if nickel export "$fixture" --format json > "$TMPDIR/negative.json" 2> "$TMPDIR/negative.err"; then
            echo "negative content-store adapter fixture unexpectedly exported: $fixture" >&2
            exit 1
          fi
        done
        touch "$out"
      '';

  # r[verify molten.project.inherited_tracey_classification.verified_repair]
  # r[verify molten.project.runtime_spine_tracey.direct_repairs]
  # r[verify molten.project.runtime_spine_tracey.exact_manifest]
  # r[impl molten.project.runtime_spine_tracey.growth_denial]
  # r[verify molten.project.runtime_spine_tracey.non_claims]
  inherited-tracey-debt =
    pkgs.runCommand "molten-inherited-tracey-debt"
      {
        nativeBuildInputs = [
          rustToolchain
          pkgs.nickel
          pkgs.diffutils
          pkgs.b3sum
          pkgs.gnugrep
          pkgs.jq
        ];
        src = sourceForConfigChecks;
      }
      ''
        set -euo pipefail
        cd "$src"
        guard_source=tools/tracey/inherited_debt_guard.rs
        classifier_source=tools/tracey/inherited_debt_classifier.rs
        baseline=evidence/tracey/inherited-debt-baseline.txt
        metadata=evidence/tracey/inherited-debt-baseline.ncl
        generated=evidence/tracey/inherited-debt-baseline.json
        classification=evidence/tracey/inherited-debt-classification.tsv
        classification_summary=evidence/tracey/inherited-debt-classification.md
        classification_metadata=evidence/tracey/inherited-debt-classification.ncl
        classification_generated=evidence/tracey/inherited-debt-classification.json
        runtime_spine_repairs=evidence/tracey/runtime-spine-direct-repairs.ncl
        runtime_spine_repairs_generated=evidence/tracey/runtime-spine-direct-repairs.json
        expected_runtime_spine_repair_count=14
        # r[impl molten.project.runtime_spine_job_dag_tracey.direct_repairs]
        # r[verify molten.project.runtime_spine_job_dag_tracey.direct_repairs]
        # r[impl molten.project.runtime_spine_job_dag_tracey.exact_manifest]
        # r[verify molten.project.runtime_spine_job_dag_tracey.exact_manifest]
        # r[impl molten.project.runtime_spine_job_dag_tracey.growth_denial]
        # r[verify molten.project.runtime_spine_job_dag_tracey.growth_denial]
        # r[impl molten.project.runtime_spine_job_dag_tracey.non_claims]
        # r[verify molten.project.runtime_spine_job_dag_tracey.non_claims]
        runtime_spine_job_dag_repairs=evidence/tracey/runtime-spine-job-dag-direct-repairs.ncl
        runtime_spine_job_dag_repairs_generated=evidence/tracey/runtime-spine-job-dag-direct-repairs.json
        expected_runtime_spine_job_dag_repair_count=9
        expected_runtime_spine_job_dag_rejected_count=3
        # r[impl molten.project.runtime_spine_sam_tracey.direct_repairs]
        # r[verify molten.project.runtime_spine_sam_tracey.direct_repairs]
        # r[impl molten.project.runtime_spine_sam_tracey.exact_manifest]
        # r[verify molten.project.runtime_spine_sam_tracey.exact_manifest]
        # r[impl molten.project.runtime_spine_sam_tracey.growth_denial]
        # r[verify molten.project.runtime_spine_sam_tracey.growth_denial]
        # r[impl molten.project.runtime_spine_sam_tracey.non_claims]
        # r[verify molten.project.runtime_spine_sam_tracey.non_claims]
        runtime_spine_sam_repairs=evidence/tracey/runtime-spine-sam-direct-repairs.ncl
        runtime_spine_sam_repairs_generated=evidence/tracey/runtime-spine-sam-direct-repairs.json
        expected_runtime_spine_sam_repair_count=13
        # r[impl molten.project.runtime_spine_content_refs_tracey.direct_repairs]
        # r[verify molten.project.runtime_spine_content_refs_tracey.direct_repairs]
        # r[impl molten.project.runtime_spine_content_refs_tracey.exact_manifest]
        # r[verify molten.project.runtime_spine_content_refs_tracey.exact_manifest]
        # r[impl molten.project.runtime_spine_content_refs_tracey.growth_denial]
        # r[verify molten.project.runtime_spine_content_refs_tracey.growth_denial]
        # r[impl molten.project.runtime_spine_content_refs_tracey.non_claims]
        # r[verify molten.project.runtime_spine_content_refs_tracey.non_claims]
        # r[impl molten.runtime_spine.canonical_content_refs.cleanup_tests]
        # r[verify molten.runtime_spine.canonical_content_refs.cleanup_tests]
        # r[verify molten.runtime_spine.canonical_content_refs.migration]
        runtime_spine_content_refs_repairs=evidence/tracey/runtime-spine-content-refs-direct-repairs.ncl
        runtime_spine_content_refs_repairs_generated=evidence/tracey/runtime-spine-content-refs-direct-repairs.json
        expected_runtime_spine_content_refs_candidate_count=12
        expected_runtime_spine_content_refs_repair_count=10
        expected_runtime_spine_content_refs_rejected_count=2
        # r[impl molten.project.runtime_spine_preserves_boundary_tracey.direct_repairs]
        # r[verify molten.project.runtime_spine_preserves_boundary_tracey.direct_repairs]
        # r[impl molten.project.runtime_spine_preserves_boundary_tracey.exact_manifest]
        # r[verify molten.project.runtime_spine_preserves_boundary_tracey.exact_manifest]
        # r[impl molten.project.runtime_spine_preserves_boundary_tracey.growth_denial]
        # r[verify molten.project.runtime_spine_preserves_boundary_tracey.growth_denial]
        # r[impl molten.project.runtime_spine_preserves_boundary_tracey.non_claims]
        # r[verify molten.project.runtime_spine_preserves_boundary_tracey.non_claims]
        runtime_spine_preserves_boundary_repairs=evidence/tracey/runtime-spine-preserves-boundary-direct-repairs.ncl
        runtime_spine_preserves_boundary_repairs_generated=evidence/tracey/runtime-spine-preserves-boundary-direct-repairs.json
        expected_runtime_spine_preserves_boundary_candidate_count=9
        # r[verify molten.testing.traceability_code_backed_coverage]
        coverage_corrections=evidence/tracey/2026-11-26-code-backed-coverage-corrections.ncl
        coverage_corrections_generated=evidence/tracey/2026-11-26-code-backed-coverage-corrections.json
        expected_withdrawn_repair_count=10

        # r[verify molten.project.inherited_tracey_debt.active_delta_validation]
        rustc --edition=2024 --test "$guard_source" -o "$TMPDIR/guard-tests"
        "$TMPDIR/guard-tests"
        rustc --edition=2024 "$guard_source" -o "$TMPDIR/guard"
        "$TMPDIR/guard" --root . --baseline "$baseline" | tee "$TMPDIR/guard.out"
        for field in requirements referenced covered uncovered dangling uncompiled_marker_files; do
          expected="$(jq -r ".$field" "$generated")"
          if ! grep -Fxq "$field=$expected" "$TMPDIR/guard.out"; then
            echo "guard $field output differs from $generated ($expected)" >&2
            exit 1
          fi
        done

        nickel typecheck "$coverage_corrections"
        nickel export "$coverage_corrections" --format json > "$TMPDIR/coverage-corrections.json"
        diff -u "$coverage_corrections_generated" "$TMPDIR/coverage-corrections.json"
        withdrawn_count="$(jq '.withdrawn_repairs | length' "$coverage_corrections_generated")"
        test "$withdrawn_count" -eq "$expected_withdrawn_repair_count"
        jq -r '.withdrawn_repairs[] | [.manifest, .requirement_id] | @tsv' "$coverage_corrections_generated" \
          | while IFS="$(printf '\t')" read -r manifest requirement_id
        do
          jq -e --arg id "$requirement_id" '.repairs | any(.requirement_id == $id)' "$manifest" > /dev/null
          if ! grep -Fxq "$requirement_id" "$baseline"; then
            echo "withdrawn repair left inherited debt: $requirement_id" >&2
            exit 1
          fi
        done
        jq -r '.superseded_verifications[] | [.requirement_id, .verification_path] | @tsv' \
          "$coverage_corrections_generated" \
          | while IFS="$(printf '\t')" read -r requirement_id verification_path
        do
          grep -Fq "r[verify $requirement_id]" "$verification_path"
        done
        jq -r '.returned_to_debt[].requirement_id' "$coverage_corrections_generated" \
          | while IFS= read -r requirement_id
        do
          if ! grep -Fxq "$requirement_id" "$baseline"; then
            echo "requirement returned to debt is missing from the baseline: $requirement_id" >&2
            exit 1
          fi
        done

        rustc --edition=2024 --test "$classifier_source" -o "$TMPDIR/classifier-tests"
        "$TMPDIR/classifier-tests"
        rustc --edition=2024 "$classifier_source" -o "$TMPDIR/classifier"
        "$TMPDIR/classifier" \
          --root . \
          --baseline "$baseline" \
          --output "$TMPDIR/classification.tsv" \
          --summary-output "$TMPDIR/classification.md"
        diff -u "$classification" "$TMPDIR/classification.tsv"
        diff -u "$classification_summary" "$TMPDIR/classification.md"

        nickel typecheck "$metadata"
        nickel export "$metadata" --format json > "$TMPDIR/baseline.json"
        diff -u "$generated" "$TMPDIR/baseline.json"
        baseline_blake3="$(b3sum "$baseline" | cut -d ' ' -f 1)"
        grep -Fq "\"uncovered_list_blake3\": \"$baseline_blake3\"" "$generated"

        nickel typecheck "$classification_metadata"
        nickel export "$classification_metadata" --format json > "$TMPDIR/classification.json"
        diff -u "$classification_generated" "$TMPDIR/classification.json"
        classification_blake3="$(b3sum "$classification" | cut -d ' ' -f 1)"
        grep -Fq "\"blake3\": \"$classification_blake3\"" "$classification_generated"
        classification_summary_blake3="$(b3sum "$classification_summary" | cut -d ' ' -f 1)"
        grep -Fq "\"summary_blake3\": \"$classification_summary_blake3\"" "$classification_generated"

        nickel typecheck "$runtime_spine_repairs"
        nickel export "$runtime_spine_repairs" --format json > "$TMPDIR/runtime-spine-repairs.json"
        diff -u "$runtime_spine_repairs_generated" "$TMPDIR/runtime-spine-repairs.json"
        repair_count="$(jq '.repairs | length' "$runtime_spine_repairs_generated")"
        test "$repair_count" -eq "$expected_runtime_spine_repair_count"
        unique_repair_count="$(jq -r '.repairs[].requirement_id' "$runtime_spine_repairs_generated" | sort -u | wc -l)"
        test "$unique_repair_count" -eq "$expected_runtime_spine_repair_count"
        jq -r '.repairs[] | [.requirement_id, .implementation_path, .verification_path] | @tsv' \
          "$runtime_spine_repairs_generated" \
          | while IFS="$(printf '\t')" read -r requirement_id implementation_path verification_path
        do
          if grep -Fxq "$requirement_id" "$baseline"; then
            echo "runtime-spine repair remains in inherited debt baseline: $requirement_id" >&2
            exit 1
          fi
          grep -Fq "r[impl $requirement_id]" "$implementation_path"
          grep -Fq "r[verify $requirement_id]" "$verification_path"
        done

        nickel typecheck "$runtime_spine_job_dag_repairs"
        nickel export "$runtime_spine_job_dag_repairs" --format json > "$TMPDIR/runtime-spine-job-dag-repairs.json"
        diff -u "$runtime_spine_job_dag_repairs_generated" "$TMPDIR/runtime-spine-job-dag-repairs.json"
        job_dag_repair_count="$(jq '.repairs | length' "$runtime_spine_job_dag_repairs_generated")"
        test "$job_dag_repair_count" -eq "$expected_runtime_spine_job_dag_repair_count"
        unique_job_dag_repair_count="$(jq -r '.repairs[].requirement_id' "$runtime_spine_job_dag_repairs_generated" | sort -u | wc -l)"
        test "$unique_job_dag_repair_count" -eq "$expected_runtime_spine_job_dag_repair_count"
        rejected_job_dag_count="$(jq '.rejected_candidates | length' "$runtime_spine_job_dag_repairs_generated")"
        test "$rejected_job_dag_count" -eq "$expected_runtime_spine_job_dag_rejected_count"
        unique_rejected_job_dag_count="$(jq -r '.rejected_candidates[]' "$runtime_spine_job_dag_repairs_generated" | sort -u | wc -l)"
        test "$unique_rejected_job_dag_count" -eq "$expected_runtime_spine_job_dag_rejected_count"
        jq -r '.repairs[] | [.requirement_id, .implementation_path, .verification_path] | @tsv' \
          "$runtime_spine_job_dag_repairs_generated" \
          | while IFS="$(printf '\t')" read -r requirement_id implementation_path verification_path
        do
          if grep -Fxq "$requirement_id" "$baseline"; then
            echo "runtime-spine job-DAG repair remains in inherited debt baseline: $requirement_id" >&2
            exit 1
          fi
          grep -Fq "r[impl $requirement_id]" "$implementation_path"
          grep -Fq "r[verify $requirement_id]" "$verification_path"
        done
        jq -r '.rejected_candidates[]' "$runtime_spine_job_dag_repairs_generated" \
          | while IFS= read -r requirement_id
        do
          if ! grep -Fxq "$requirement_id" "$baseline"; then
            echo "rejected runtime-spine job-DAG candidate left inherited debt: $requirement_id" >&2
            exit 1
          fi
        done

        nickel typecheck "$runtime_spine_sam_repairs"
        nickel export "$runtime_spine_sam_repairs" --format json > "$TMPDIR/runtime-spine-sam-repairs.json"
        diff -u "$runtime_spine_sam_repairs_generated" "$TMPDIR/runtime-spine-sam-repairs.json"
        sam_repair_count="$(jq '.repairs | length' "$runtime_spine_sam_repairs_generated")"
        test "$sam_repair_count" -eq "$expected_runtime_spine_sam_repair_count"
        unique_sam_repair_count="$(jq -r '.repairs[].requirement_id' "$runtime_spine_sam_repairs_generated" | sort -u | wc -l)"
        test "$unique_sam_repair_count" -eq "$expected_runtime_spine_sam_repair_count"
        candidate_sam_count="$(jq '.candidate_count' "$runtime_spine_sam_repairs_generated")"
        test "$candidate_sam_count" -eq "$expected_runtime_spine_sam_repair_count"
        rejected_sam_count="$(jq '.rejected_candidates | length' "$runtime_spine_sam_repairs_generated")"
        test "$rejected_sam_count" -eq 0
        jq -r '.repairs[] | [.requirement_id, .implementation_path, .verification_path] | @tsv' \
          "$runtime_spine_sam_repairs_generated" \
          | while IFS="$(printf '\t')" read -r requirement_id implementation_path verification_path
        do
          if grep -Fxq "$requirement_id" "$baseline"; then
            echo "runtime-spine SAM repair remains in inherited debt baseline: $requirement_id" >&2
            exit 1
          fi
          grep -Fq "r[impl $requirement_id]" "$implementation_path"
          grep -Fq "r[verify $requirement_id]" "$verification_path"
        done

        nickel typecheck "$runtime_spine_content_refs_repairs"
        nickel export "$runtime_spine_content_refs_repairs" --format json \
          > "$TMPDIR/runtime-spine-content-refs-repairs.json"
        diff -u \
          "$runtime_spine_content_refs_repairs_generated" \
          "$TMPDIR/runtime-spine-content-refs-repairs.json"
        content_refs_candidate_count="$(jq '.candidate_count' "$runtime_spine_content_refs_repairs_generated")"
        test "$content_refs_candidate_count" -eq "$expected_runtime_spine_content_refs_candidate_count"
        content_refs_repair_count="$(jq '.repairs | length' "$runtime_spine_content_refs_repairs_generated")"
        test "$content_refs_repair_count" -eq "$expected_runtime_spine_content_refs_repair_count"
        unique_content_refs_repair_count="$(jq -r '.repairs[].requirement_id' \
          "$runtime_spine_content_refs_repairs_generated" | sort -u | wc -l)"
        test "$unique_content_refs_repair_count" -eq "$expected_runtime_spine_content_refs_repair_count"
        content_refs_rejected_count="$(jq '.rejected_candidates | length' \
          "$runtime_spine_content_refs_repairs_generated")"
        test "$content_refs_rejected_count" -eq "$expected_runtime_spine_content_refs_rejected_count"
        unique_content_refs_rejected_count="$(jq -r '.rejected_candidates[].requirement_id' \
          "$runtime_spine_content_refs_repairs_generated" | sort -u | wc -l)"
        test "$unique_content_refs_rejected_count" -eq "$expected_runtime_spine_content_refs_rejected_count"
        jq -r '.repairs[] | [.requirement_id, .implementation_path, .verification_path] | @tsv' \
          "$runtime_spine_content_refs_repairs_generated" \
          | while IFS="$(printf '\t')" read -r requirement_id implementation_path verification_path
        do
          if jq -e --arg id "$requirement_id" '.withdrawn_repairs | any(.requirement_id == $id)' \
            "$coverage_corrections_generated" > /dev/null; then
            continue
          fi
          if grep -Fxq "$requirement_id" "$baseline"; then
            echo "runtime-spine content-ref repair remains in inherited debt baseline: $requirement_id" >&2
            exit 1
          fi
          grep -Fq "r[impl $requirement_id]" "$implementation_path"
          grep -Fq "r[verify $requirement_id]" "$verification_path"
        done
        jq -r '.rejected_candidates[] | [.requirement_id, .counterexample_path] | @tsv' \
          "$runtime_spine_content_refs_repairs_generated" \
          | while IFS="$(printf '\t')" read -r requirement_id counterexample_path
        do
          if ! grep -Fxq "$requirement_id" "$baseline"; then
            echo "rejected runtime-spine content-ref candidate left inherited debt: $requirement_id" >&2
            exit 1
          fi
          test -f "$counterexample_path"
        done

        nickel typecheck "$runtime_spine_preserves_boundary_repairs"
        nickel export "$runtime_spine_preserves_boundary_repairs" --format json \
          > "$TMPDIR/runtime-spine-preserves-boundary-repairs.json"
        diff -u \
          "$runtime_spine_preserves_boundary_repairs_generated" \
          "$TMPDIR/runtime-spine-preserves-boundary-repairs.json"
        preserves_boundary_candidate_count="$(jq '.candidate_count' \
          "$runtime_spine_preserves_boundary_repairs_generated")"
        test "$preserves_boundary_candidate_count" -eq \
          "$expected_runtime_spine_preserves_boundary_candidate_count"
        preserves_boundary_repair_count="$(jq '.repairs | length' \
          "$runtime_spine_preserves_boundary_repairs_generated")"
        test "$preserves_boundary_repair_count" -eq \
          "$expected_runtime_spine_preserves_boundary_candidate_count"
        unique_preserves_boundary_repair_count="$(jq -r '.repairs[].requirement_id' \
          "$runtime_spine_preserves_boundary_repairs_generated" | sort -u | wc -l)"
        test "$unique_preserves_boundary_repair_count" -eq \
          "$expected_runtime_spine_preserves_boundary_candidate_count"
        preserves_boundary_rejected_count="$(jq '.rejected_candidates | length' \
          "$runtime_spine_preserves_boundary_repairs_generated")"
        test "$preserves_boundary_rejected_count" -eq 0
        jq -r '.repairs[] | [.requirement_id, .implementation_path, .verification_path] | @tsv' \
          "$runtime_spine_preserves_boundary_repairs_generated" \
          | while IFS="$(printf '\t')" read -r requirement_id implementation_path verification_path
        do
          if jq -e --arg id "$requirement_id" '.withdrawn_repairs | any(.requirement_id == $id)' \
            "$coverage_corrections_generated" > /dev/null; then
            continue
          fi
          if grep -Fxq "$requirement_id" "$baseline"; then
            echo "runtime-spine Preserves boundary repair remains in inherited debt baseline: $requirement_id" >&2
            exit 1
          fi
          grep -Fq "r[impl $requirement_id]" "$implementation_path"
          grep -Fq "r[verify $requirement_id]" "$verification_path"
        done

        for repaired in \
          molten.choreography.chorus_design_reference \
          molten.evidence.valence_stack_adapter.docs \
          molten.testing.receipt_driven_traceability.coverage_derivation
        do
          if grep -Fxq "$repaired" "$baseline"; then
            echo "verified repair remains in inherited debt baseline: $repaired" >&2
            exit 1
          fi
        done
        grep -Fq 'r[impl molten.choreography.chorus_design_reference]' crates/molten-protocol-session-core/src/conversation/typed/guard.rs
        grep -Fq 'r[verify molten.choreography.chorus_design_reference]' src/protocol/tests/typed.rs
        grep -Fq 'r[impl molten.evidence.valence_stack_adapter.docs]' crates/molten-core/src/stack/mod.rs
        grep -Fq 'r[verify molten.evidence.valence_stack_adapter.docs]' crates/molten-core/src/stack/tests.rs
        grep -Fq 'r[impl molten.testing.receipt_driven_traceability.coverage_derivation]' crates/molten-evidence-proof-core/src/traceability/tracking/runs.rs
        grep -Fq 'r[verify molten.testing.receipt_driven_traceability.coverage_derivation]' crates/molten-evidence-cluster-shell/src/trace_core/tests/ledger.rs
        touch "$out"
      '';

  world-snapshot-dependency-identity =
    pkgs.runCommand "molten-world-snapshot-dependency-identity"
      {
        nativeBuildInputs = [ pkgs.ripgrep ];
      }
      ''
        test -f ${worldSnapshotSources.chaoscontrol}/crates/chaoscontrol-snapshot-descriptor/src/lib.rs
        test -f ${worldSnapshotSources.chaoscontrol}/.cairn/archive/1970-01-01-adopt-vm-cohort-mechanics/tasks.md
        test -f ${worldSnapshotSources.vmCohort}/crates/vm-cohort-core/src/lib.rs
        test -f ${worldSnapshotSources.vmCohort}/.cairn/archive/1970-01-01-build-vm-cohort/tasks.md
        if rg -n 'chaoscontrol_|chaoscontrol-|molten::|molten-' \
          ${worldSnapshotSources.vmCohort}/crates/vm-cohort-core; then
          echo "consumer-domain meaning leaked into VM Cohort core" >&2
          exit 1
        fi
        touch "$out"
      '';

  world-authority-dependency-identity =
    pkgs.runCommand "molten-world-authority-dependency-identity" { }
      ''
        test -f ${basalt-src}/src/world_branch_authority/mod.rs
        test -f ${basalt-src}/.cairn/archive/2026-08-26-add-world-branch-authority-policy/tasks.md
        test -f ${../../.cairn/archive/1970-01-01-bind-world-promotion-to-effect-release/tasks.md}
        test -f ${../../crates/molten-core/src/world_branch_authority/mod.rs}
        test -f ${../../crates/molten-world-ops/src/world_branch_authority/promotion.rs}
        grep -Fq 'dispatch_authorized: false' ${../../crates/molten-world-ops/src/world_branch_authority/promotion.rs}
        ! grep -Fq 'fn dispatch' ${../../crates/molten-world-ops/src/world_branch_authority/ports.rs}
        touch "$out"
      '';

  world-authority-schema-inventory =
    pkgs.runCommand "molten-world-authority-schema-inventory"
      {
        nativeBuildInputs = [ pkgs.ripgrep ];
      }
      ''
        schema_root=${../../schemas/preserves-boundaries}
        expected_schema_count=5
        actual_schema_count="$(find "$schema_root" -maxdepth 1 -type f -name 'molten-world-branch-authority-*.preserves' | wc -l)"
        test "$actual_schema_count" -eq "$expected_schema_count"
        for schema_id in \
          molten.world-branch-authority-plan.v1 \
          molten.world-branch-authority-observation.v1 \
          molten.world-branch-authority-activation.v1 \
          molten.world-branch-authority-transfer.v1 \
          molten.world-branch-authority-receipt.v1
        do
          rg -F "<schema-id \"$schema_id\">" "$schema_root" >/dev/null
        done
        touch "$out"
      '';

  world-benchmark-dependency-identity =
    pkgs.runCommand "molten-world-benchmark-dependency-identity" { }
      ''
        test -f ${worldSnapshotSources.chaoscontrol}/crates/chaoscontrol-snapshot-descriptor/src/lib.rs
        test -f ${../../crates/molten-core/src/world_benchmark/mod.rs}
        touch "$out"
      '';

  world-replay-schema-inventory =
    pkgs.runCommand "molten-world-replay-schema-inventory"
      {
        nativeBuildInputs = [ pkgs.ripgrep ];
      }
      ''
        test -f ${../../schemas/preserves-boundaries/molten-world-transition-trace-v1.preserves}
        test -f ${../../schemas/preserves-boundaries/molten-world-replay-capsule-v1.preserves}
        test -f ${../../schemas/preserves-boundaries/molten-world-replay-plan-v1.preserves}
        test -f ${../../schemas/preserves-boundaries/molten-world-replay-divergence-v1.preserves}
        test -f ${../../schemas/preserves-boundaries/molten-world-replay-receipt-v1.preserves}
        test -f ${../../schemas/preserves-boundaries/molten-world-replay-import-receipt-v1.preserves}
        rg -q 'molten.world-replay.transition-trace.v1' ${../../schemas/preserves-boundaries/molten-world-transition-trace-v1.preserves}
        rg -q 'molten.world-replay.capsule.v1' ${../../schemas/preserves-boundaries/molten-world-replay-capsule-v1.preserves}
        rg -q 'molten.world-replay.receipt.v1' ${../../schemas/preserves-boundaries/molten-world-replay-receipt-v1.preserves}
        touch "$out"
      '';

  world-state-oracle-schema-inventory =
    pkgs.runCommand "molten-world-state-oracle-schema-inventory"
      {
        nativeBuildInputs = [ pkgs.ripgrep ];
      }
      ''
        schema_root=${../../schemas/preserves-boundaries}
        expected_schema_count=4
        actual_schema_count="$(find "$schema_root" -maxdepth 1 -type f -name 'molten-semantic-state-oracle-*.preserves' | wc -l)"
        test "$actual_schema_count" -eq "$expected_schema_count"
        for schema_id in \
          molten.semantic-state-oracle-source.v1 \
          molten.semantic-state-oracle-observation.v1 \
          molten.semantic-state-oracle-comparison.v1 \
          molten.semantic-state-oracle-projection.v1
        do
          rg -F "<schema-id \"$schema_id\">" "$schema_root" >/dev/null
        done
        touch "$out"
      '';

  prolly-map-schema-inventory =
    pkgs.runCommand "molten-prolly-map-schema-inventory"
      {
        nativeBuildInputs = [ pkgs.ripgrep ];
      }
      ''
        schema_root=${../../schemas/preserves-boundaries}
        expected_schema_count=10
        actual_schema_count="$(find "$schema_root" -maxdepth 1 -type f -name 'molten-prolly-*.preserves' | wc -l)"
        test "$actual_schema_count" -eq "$expected_schema_count"
        for schema_id in \
          molten.prolly-map-profile.v1 \
          molten.prolly-leaf-node.v1 \
          molten.prolly-internal-node.v1 \
          molten.prolly-map-root.v1 \
          molten.prolly-map-edit-plan.v1 \
          molten.prolly-map-diff.v1 \
          molten.prolly-map-gc-plan.v1 \
          molten.prolly-map-publication-receipt.v1 \
          molten.prolly-map-differential.v1 \
          molten.prolly-map-benchmark.v1
        do
          rg -F "<schema-id \"$schema_id\">" "$schema_root" >/dev/null
        done
        touch "$out"
      '';

  coordination-delivery-schema-inventory =
    pkgs.runCommand "molten-coordination-delivery-schema-inventory"
      {
        nativeBuildInputs = [ pkgs.ripgrep ];
      }
      ''
        schema_root=${../../schemas/preserves-boundaries}
        expected_schema_count=17
        actual_schema_count="$(find "$schema_root" -maxdepth 1 -type f -name 'molten-coordination-delivery-*.preserves' | wc -l)"
        test "$actual_schema_count" -eq "$expected_schema_count"
        for schema_id in \
          molten.coordination-delivery-manifest.v1 \
          molten.coordination-delivery-policy.v1 \
          molten.coordination-delivery-host-binding.v1 \
          molten.coordination-delivery-item.v1 \
          molten.coordination-delivery-token.v1 \
          molten.coordination-delivery-attempt.v1 \
          molten.coordination-delivery-state.v1 \
          molten.coordination-delivery-ack.v1 \
          molten.coordination-delivery-nack.v1 \
          molten.coordination-delivery-expiry.v1 \
          molten.coordination-delivery-retry.v1 \
          molten.coordination-delivery-dead-letter.v1 \
          molten.coordination-delivery-redrive.v1 \
          molten.coordination-delivery-transition.v1 \
          molten.coordination-delivery-status.v1 \
          molten.coordination-delivery-commit-receipt.v1 \
          molten.coordination-delivery-worker-plan.v1
        do
          rg -F "<schema-id \"$schema_id\">" "$schema_root" >/dev/null
        done
        touch "$out"
      '';

  addressable-actor-schema-inventory =
    pkgs.runCommand "molten-addressable-actor-schema-inventory"
      {
        nativeBuildInputs = [ pkgs.ripgrep ];
      }
      ''
        schema_root=${../../schemas/preserves-boundaries}
        expected_schema_count=11
        actual_schema_count="$(find "$schema_root" -maxdepth 1 -type f -name 'molten-addressable-actor-*.preserves' | wc -l)"
        test "$actual_schema_count" -eq "$expected_schema_count"
        for schema_id in \
          molten.addressable-actor.key.v1 \
          molten.addressable-actor.profile.v1 \
          molten.addressable-actor.survival-matrix.v1 \
          molten.addressable-actor.state.v1 \
          molten.addressable-actor.request.v1 \
          molten.addressable-actor.wake.v1 \
          molten.addressable-actor.transition.v1 \
          molten.addressable-actor.effect-intent.v1 \
          molten.addressable-actor.status.v1 \
          molten.addressable-actor.host-binding.v1 \
          molten.addressable-actor.commit-receipt.v1
        do
          rg -F "<schema-id \"$schema_id\">" "$schema_root" >/dev/null
        done
        touch "$out"
      '';

  world-faults-schema-inventory =
    pkgs.runCommand "molten-world-faults-schema-inventory"
      {
        nativeBuildInputs = [ pkgs.ripgrep ];
      }
      ''
        schema_root=${../../schemas/preserves-boundaries}
        expected_schema_count=3
        actual_schema_count="$(find "$schema_root" -maxdepth 1 -type f -name 'molten-world-*fault*.preserves' -o -name 'molten-world-mutation-inventory-v1.preserves' | wc -l)"
        test "$actual_schema_count" -eq "$expected_schema_count"
        for schema_id in \
          molten.world-mutation-inventory.v1 \
          molten.world-fault-profile.v2 \
          molten.world-fault-conformance-receipt.v2
        do
          rg -F "<schema-id \"$schema_id\">" "$schema_root" >/dev/null
        done
        touch "$out"
      '';

  world-operator-schema-inventory =
    pkgs.runCommand "molten-world-operator-schema-inventory"
      {
        nativeBuildInputs = [ pkgs.ripgrep ];
      }
      ''
        schema_root=${../../schemas/preserves-boundaries}
        expected_schema_count=4
        actual_schema_count="$(find "$schema_root" -maxdepth 1 -type f -name 'molten-world-workflow-*.preserves' | wc -l)"
        test "$actual_schema_count" -eq "$expected_schema_count"
        for schema_id in \
          molten.world-workflow.request.v1 \
          molten.world-workflow.plan.v1 \
          molten.world-workflow.receipt.v1 \
          molten.world-workflow.summary.v1
        do
          rg -F "<schema-id \"$schema_id\">" "$schema_root" >/dev/null
        done
        touch "$out"
      '';

  world-operator-dependency-identity =
    pkgs.runCommand "molten-world-operator-dependency-identity" { }
      ''
        test -f ${../../.cairn/archive/2026-08-26-introduce-world-commit-core/tasks.md}
        test -f ${../../.cairn/archive/2026-08-26-add-world-branch-head-protocol/tasks.md}
        test -f ${../../.cairn/archive/2026-08-26-add-world-state-diff-and-merge/tasks.md}
        test -f ${../../.cairn/archive/1970-01-01-add-world-execution-snapshot-profiles/tasks.md}
        test -f ${../../.cairn/archive/1970-01-01-adopt-world-branch-authority-policy/tasks.md}
        test -f ${../../.cairn/archive/1970-01-01-bind-world-promotion-to-effect-release/tasks.md}
        test -f ${../../.cairn/archive/2026-08-27-add-world-commit-replication-and-retention/tasks.md}
        test -f ${../../.cairn/archive/1970-01-01-add-world-commit-replay-capsules/tasks.md}
        test -f ${../../crates/molten-core/src/world_operator/mod.rs}
        test -f ${../../crates/molten-world-ops/src/world_operator/mod.rs}
        touch "$out"
      '';

  world-distribution-dependency-identity =
    pkgs.runCommand "molten-world-distribution-dependency-identity" { }
      ''
        test -f ${artifactSource}/crates/artifact-binding-core/src/lib.rs
        test -f ${choregraphSource}/crates/choregraph-history/src/refs.rs
        test -f ${../../crates/molten-core/src/dag_sync/mod.rs}
        test -f ${../../crates/molten-core/src/content_replication/mod.rs}
        touch "$out"
      '';

  world-promotion-dependency-identity =
    pkgs.runCommand "molten-world-promotion-dependency-identity" { }
      ''
        test -f ${transactionalReconciliationSource}/crates/transactional-reconciliation-core/src/lib.rs
        test -f ${choregraphSource}/crates/choregraph-history/src/lib.rs
        test '${transactionalReconciliationRid}' = 'rad:z4Tky6zvC8w4Y6c4YBzNxVbq5n752'
        grep -Fq 'dee51eff9940bc53921bd8675b68c5abce8b05dd' \
          ${../../.cairn/archive/1970-01-01-bind-world-promotion-to-effect-release/proposal.md}
        ! grep -R -F 'weft-replay' \
          ${../../Cargo.toml} \
          ${../../crates/molten-core/Cargo.toml} \
          ${../../crates/molten-core/src/world_promotion} \
          ${../../crates/molten-world-promotion}
        touch "$out"
      '';

  world-merge-dependency-identity = pkgs.runCommand "molten-world-merge-dependency-identity" { } ''
    test -f ${schemaMigrationSource}/crates/schema-migration-core/src/lib.rs
    test -f ${choregraphSource}/crates/choregraph-history/src/refs.rs
    touch "$out"
  '';

  world-head-dependency-identity = pkgs.runCommand "molten-world-head-dependency-identity" { } ''
    test -f ${choregraphSource}/crates/choregraph-history/src/refs.rs
    test -f ${artifactSource}/crates/artifact-auth-core/src/lib.rs
    test -f ${artifactSource}/crates/artifact-auth-ed25519/src/lib.rs
    touch "$out"
  '';

  atlas-current =
    pkgs.runCommand "molten-atlas-current"
      {
        nativeBuildInputs = [
          pkgs.python3
          nickelPackage
        ];
        src = sourceForConfigChecks;
      }
      ''
        set -euo pipefail
        cp -R $src source
        chmod -R u+w source
        cd source
        python3 scripts/test_generate_atlas.py
        nickel export --format json docs/atlas.ncl > "$TMPDIR/atlas.json"
        python3 scripts/generate-atlas.py "$TMPDIR/atlas.json" --check
        touch "$out"
      '';

  # r[impl molten.project.license_boundary.notice_revisions]
  # Selected dependency revisions are bound to their own reviewed notice rows (#27).
  license-boundary =
    pkgs.runCommand "molten-license-boundary"
      {
        nativeBuildInputs = [ rustToolchain ];
        src = sourceForConfigChecks;
      }
      ''
        set -euo pipefail
        cd "$src"
        rustc --edition=2024 tools/check-license-boundary.rs -o "$TMPDIR/check-license-boundary"
        "$TMPDIR/check-license-boundary" .
        touch "$out"
      '';

  # r[impl molten.project.real_module_encapsulation]
  # Rust embeds (`include_str!`/`include_bytes!`) never read governing docs; data lives under config/.
  docs-embed-hygiene =
    pkgs.runCommand "molten-docs-embed-hygiene"
      {
        nativeBuildInputs = [ pkgs.python3 ];
        src = sourceForConfigChecks;
      }
      ''
        set -euo pipefail
        cd "$src"
        python3 scripts/test_check_docs_embeds.py
        python3 scripts/check-docs-embeds.py --root .
        touch "$out"
      '';

  # r[impl molten.project.unified_governance_pins_and_defect_tracking]
  # One reviewed revision each for Cairn, Octet and ChaosControl across flake.nix, flake.lock, Cargo.toml and
  # Cargo.lock; no placeholder Cairn policy hash or `.stale-bak` file. Every policy-export digest and the
  # Valence integrity receipt hash in the vendored policy must hash the bytes of the pinned Cairn revision.
  governance-pins =
    pkgs.runCommand "molten-governance-pins"
      {
        nativeBuildInputs = [
          pkgs.python3
          pkgs.jq
          pkgs.b3sum
        ];
        src = sourceForConfigChecks;
      }
      ''
        set -euo pipefail
        cd "$src"
        python3 scripts/test_check_governance_pins.py
        python3 scripts/check-governance-pins.py --root .
        jq -r '.authenticated_evidence_policy
          | (.policy_exports[] | "\(.path) \(.digest_blake3)"),
            "\(.accepted_valence_integrity_receipt_path) \(.accepted_valence_integrity_receipt_hash)"' \
          cairn-policy/generated/cairn-policy.json > "$TMPDIR/bound-digests"
        test "$(wc -l < "$TMPDIR/bound-digests")" -eq 3
        while read -r path digest; do
          observed="$(b3sum --no-names "${cairn-validator}/$path")"
          if [ "$observed" != "$digest" ]; then
            echo "$path: policy digest $digest does not hash the pinned Cairn bytes ($observed)" >&2
            exit 1
          fi
        done < "$TMPDIR/bound-digests"
        touch "$out"
      '';

  # r[impl molten.project.documentation_links.local_targets]
  # Local links and anchors in the public entry pages and docs/ resolve (#29).
  doc-links =
    pkgs.runCommand "molten-doc-links"
      {
        nativeBuildInputs = [ pkgs.python3 ];
        src = sourceForConfigChecks;
      }
      ''
        set -euo pipefail
        cd "$src"
        python3 scripts/test_check_doc_links.py
        python3 scripts/test_readme_quickstart.py
        python3 scripts/check-doc-links.py --root .
        touch "$out"
      '';

  # r[impl molten.project.documentation_links.quickstart_commands]
  # The README first-workflow commands run with the packaged binary (#29).
  readme-quickstart =
    pkgs.runCommand "molten-readme-quickstart"
      {
        nativeBuildInputs = [ pkgs.python3 ];
        src = sourceForConfigChecks;
      }
      ''
        set -euo pipefail
        cd "$src"
        python3 scripts/readme-quickstart.py --molten ${moltenPkg}/bin/molten --readme README.md
        touch "$out"
      '';

  # r[impl molten.project.evidence_publication.host_material]
  # Host paths, host names and private addresses stay out of new published evidence (#52).
  evidence-publication =
    pkgs.runCommand "molten-evidence-publication"
      {
        nativeBuildInputs = [
          pkgs.b3sum
          pkgs.python3
        ];
        src = sourceForConfigChecks;
      }
      ''
        set -euo pipefail
        cd "$src"
        python3 scripts/test_evidence_publication_guard.py
        python3 scripts/evidence-publication-guard.py --all
        touch "$out"
      '';

  # r[impl molten.project.evidence_publication.archive_dates]
  # Only the recorded historical archives may carry Cairn's 1970-01-01 fallback date (#52).
  epoch-archive-dates =
    pkgs.runCommand "molten-epoch-archive-dates"
      {
        src = sourceForConfigChecks;
      }
      ''
        set -euo pipefail
        cd "$src"
        grep -v '^#' tools/repository-hygiene/epoch-archives.txt > "$TMPDIR/recorded"
        LC_ALL=C sort -uc "$TMPDIR/recorded"
        find .cairn/archive -mindepth 1 -maxdepth 1 -name '1970-01-01-*' -printf '%f\n' \
          | LC_ALL=C sort > "$TMPDIR/present"
        LC_ALL=C comm -23 "$TMPDIR/present" "$TMPDIR/recorded" > "$TMPDIR/unexpected"
        LC_ALL=C comm -13 "$TMPDIR/present" "$TMPDIR/recorded" > "$TMPDIR/missing"
        if [ -s "$TMPDIR/unexpected" ] || [ -s "$TMPDIR/missing" ]; then
          sed 's|^|epoch-dated archive not in the historical set (archive with CAIRN_ARCHIVE_DATE): |' \
            "$TMPDIR/unexpected" >&2
          sed 's|^|recorded historical archive is missing (archives are preserved): |' "$TMPDIR/missing" >&2
          exit 1
        fi
        touch "$out"
      '';

  # Generated plans must carry the metadata-free `pkgs.fetchgit` identity for every git source.
  git-source-hash-binding =
    pkgs.runCommand "molten-git-source-hash-binding"
      {
        nativeBuildInputs = [
          pkgs.bash
          pkgs.gawk
          pkgs.jq
        ];
        src = sourceForConfigChecks;
      }
      ''
        set -euo pipefail
        MOLTEN_ROOT="$src" bash "$src/scripts/git-source-hashes.sh" --check
        touch "$out"
      '';

  # r[verify molten.artifact_auth_adoption.source]
  # r[verify molten.artifact_auth_adoption.radicle_transport]
  # r[verify molten.artifact_auth_adoption.radicle_agreement]
  # r[verify molten.artifact_auth_adoption.radicle_behavior]
  # r[verify molten.artifact_auth_adoption.radicle_fallback]
  # r[verify molten.artifact_auth_adoption.radicle_evidence]
  artifact-auth-radicle-cutover =
    pkgs.runCommand "molten-artifact-auth-radicle-cutover"
      {
        nativeBuildInputs = [
          pkgs.b3sum
          pkgs.jq
          pkgs.nickel
          pkgs.ripgrep
        ];
        src = ../..;
      }
      ''
        set -euo pipefail
        cd "$src"

        nickel typecheck evidence/radicle/artifact-auth-cutover-v1.ncl
        nickel typecheck lib/artifact-auth-cutover-receipt.ncl
        nickel export --format json tests/artifact-auth-cutover.ncl > "$TMPDIR/tests.json"
        grep -Fq '"tests": true' "$TMPDIR/tests.json"

        nickel export --format json evidence/radicle/artifact-auth-cutover-v1.ncl > "$TMPDIR/cutover.json"
        jq --sort-keys . "$TMPDIR/cutover.json" > "$TMPDIR/cutover.normalized.json"
        jq --sort-keys . evidence/radicle/artifact-auth-cutover-v1.json > "$TMPDIR/evidence.normalized.json"
        diff --unified "$TMPDIR/cutover.normalized.json" "$TMPDIR/evidence.normalized.json"

        receipt_hash="$(b3sum evidence/radicle/artifact-auth-cutover-v1.json | cut -d ' ' -f 1)"
        expected_receipt_hash="$(tr -d '\n' < evidence/radicle/artifact-auth-cutover-v1.blake3)"
        test "$receipt_hash" = "$expected_receipt_hash"

        nickel typecheck evidence/source/artifact-workspace-migration-v1.ncl
        nickel typecheck lib/artifact-source-migration-receipt.ncl
        nickel export --format json tests/artifact-source-migration.ncl > "$TMPDIR/migration-tests.json"
        grep -Fq '"tests": true' "$TMPDIR/migration-tests.json"
        nickel export --format json evidence/source/artifact-workspace-migration-v1.ncl > "$TMPDIR/migration.json"
        jq --sort-keys . "$TMPDIR/migration.json" > "$TMPDIR/migration.normalized.json"
        jq --sort-keys . evidence/source/artifact-workspace-migration-v1.json > "$TMPDIR/migration-evidence.normalized.json"
        diff --unified "$TMPDIR/migration.normalized.json" "$TMPDIR/migration-evidence.normalized.json"
        migration_hash="$(b3sum evidence/source/artifact-workspace-migration-v1.json | cut -d ' ' -f 1)"
        expected_migration_hash="$(tr -d '\n' < evidence/source/artifact-workspace-migration-v1.blake3)"
        test "$migration_hash" = "$expected_migration_hash"

        source_url='https://github.com/OnixResearch/onix-artifact.git'
        source_rev='5f3962d7471d1547e044f57daeda72f56621fd52'
        source_nar_hash='sha256-Xr7ocFkPN15XYb6NA4bv3I9Q42NvoSYtXWfsrj7I3WY='
        jq -e \
          --arg url "$source_url" \
          --arg rev "$source_rev" \
          --arg nar_hash "$source_nar_hash" \
          '.nodes["artifact-src"] as $source
           | $source.locked.url == $url
           and $source.original.url == $url
           and $source.locked.rev == $rev
           and $source.original.rev == $rev
           and $source.locked.narHash == $nar_hash' \
          flake.lock >/dev/null

        nickel export --format json config/release-dependencies/profile.ncl > "$TMPDIR/release-profile.json"
        expected_profile_rows=3
        test "$(jq --arg url "$source_url" --arg rev "$source_rev" \
          '[.dependencies[] | select(.package_name == "artifact-auth-core" or .package_name == "artifact-auth-ed25519" or .package_name == "artifact-binding-core") | select(.source_coordinate == $url and .immutable_revision == $rev and .nix_input == "artifact-src" and .transport_policy == "https")] | length' \
          "$TMPDIR/release-profile.json")" = "$expected_profile_rows"

        expected_default_packages=3
        expected_release_packages=2
        for plan_binding in \
          "build-plan.json:$expected_default_packages" \
          "release-policy-build-plan.json:$expected_release_packages"; do
          plan="''${plan_binding%%:*}"
          expected_count="''${plan_binding#*:}"
          actual_count="$(jq --arg url "$source_url" --arg rev "$source_rev" \
            '[.crates[] | select((.crateName == "artifact-auth-core" or .crateName == "artifact-auth-ed25519" or .crateName == "artifact-binding-core") and .source.url == $url and .source.rev == $rev)] | length' \
            "$plan")"
          test "$actual_count" = "$expected_count"
        done

        radicle_host='git.onix.computer'
        radicle_rid='z4JGYYW7WsesXUq7MXVdx16Fawu2f'
        github_host='github.com'
        for forbidden_source in \
          "$radicle_host/$radicle_rid" \
          "$github_host/OnixResearch/artifact-auth"; do
          if rg -F "$forbidden_source" \
            Cargo.toml crates/molten-core/Cargo.toml Cargo.lock \
            flake.nix flake.lock config/release-dependencies/profile.ncl; then
            echo "executable predecessor source remains: $forbidden_source" >&2
            exit 1
          fi
          for plan in build-plan.json release-policy-build-plan.json; do
            if jq -e --arg forbidden "$forbidden_source" \
              '[.crates | to_entries[] | select((.key | contains($forbidden)) or ((.value.source.url // "") | contains($forbidden)))] | length > 0' \
              "$plan" >/dev/null; then
              echo "generated plan retains predecessor source: $plan" >&2
              exit 1
            fi
          done
        done

        touch "$out"
      '';

  # r[impl molten.evidence_gates.flake_checks_canonical_non_circular]
  # Drift over Aspen's real spec tree: two independent executions must agree, and a mutated
  # copy of a real spec must be reported as drift. No output is copied onto another.
  deterministic-drift-gate =
    pkgs.runCommand "molten-deterministic-drift-gate"
      {
        nativeBuildInputs = [
          moltenPkg
          pkgs.bash
        ];
        src = sourceForConfigChecks;
      }
      ''
        set -euo pipefail
        mkdir -p "$out"
        cp -R $src source
        chmod -R u+w source
        repo="$PWD/source"
        # The real tree lacks coverage inputs, so the manifest denies; drift compares the
        # canonical manifests themselves, which both executions must still produce.
        scan='molten test traceability scan --root "$1" --out "$2/traceability.preserves" > /dev/null 2>&1 || true; test -s "$2/traceability.preserves"'
        molten test drift rerun \
          --workflow requirement-traceability \
          --left-root "$TMPDIR/left" \
          --right-root "$TMPDIR/right" \
          --command bash \
          --arg=-c --arg "$scan" --arg scan --arg "$repo" --arg '{root}' \
          --artifact traceability.preserves \
          --out "$out/drift-pass.preserves"
        cp "$TMPDIR/left/traceability.preserves" "$out/real-tree-traceability.preserves"

        # Negative: an independent execution over a mutated real spec must drift.
        {
          printf '\n### Requirement: Drift probe\n'
          printf '%s\n' 'r[molten.testing.drift_gate.mutation_probe] Aspen MUST report this mutation as drift.'
        } >> "$repo/.cairn/specs/testing-harness/spec.md"
        mkdir -p "$TMPDIR/mutated"
        bash -c "$scan" scan "$repo" "$TMPDIR/mutated"
        if molten test drift compare \
          --workflow requirement-traceability \
          --left "$TMPDIR/left/traceability.preserves" \
          --right "$TMPDIR/mutated/traceability.preserves" \
          --out "$out/drift-deny.preserves" 2> "$out/drift-deny.err"; then
          echo "mutated real spec tree unexpectedly reported no drift" >&2
          exit 1
        fi
        test -s "$out/drift-deny.preserves"
      '';

  # r[impl molten.evidence_gates.flake_checks_canonical_non_circular]
  # Traceability over accepted requirements of Aspen's real spec tree, backed by
  # verification-run receipts from executions in this check: actual unit tests for the
  # positive side and actual `molten` denials of synthetic VM inputs for the negative side.
  requirement-traceability-gate =
    pkgs.runCommand "molten-requirement-traceability-gate"
      {
        nativeBuildInputs = [
          moltenPkg
          pkgs.b3sum
          pkgs.gnugrep
        ];
        src = sourceForConfigChecks;
        testBinaries = moltenTestBinaries;
      }
      ''
        set -euo pipefail
        export LD_LIBRARY_PATH=${pkgs.lib.escapeShellArg rustLibDir}
        mkdir -p "$out" runs
        cp -R $src source
        chmod -R u+w source
        boundary=molten.testing.vm_shard_scope.synthetic_metadata_boundary
        aggregate=molten.testing.vm_shard_scope.aggregate_scope_denial
        file_ref() { printf 'blake3:%s\n' "$(b3sum --no-names "$1")"; }
        receipt() {
          requirement=$1; kind=$2; target=$3; status=$4; log=$5; artifact=$6; name=$7; shift 7
          molten test traceability verification-run --requirement "$requirement" \
            --coverage-kind "$kind" --target "$target" --profile-ref "$(file_ref "$artifact")" \
            --exit-status "$status" --stdout-ref "$(file_ref "$log")" --stderr-ref "$(file_ref "$log")" \
            --artifact-ref "$(file_ref "$artifact")" "$@" --out "runs/$name.preserves"
        }
        unit_test() {
          test_name=$1; name=$2; requirement=$3; target=$4
          selected=
          count=0
          for binary in "$testBinaries"/tests/*; do
            test -f "$binary" && test -x "$binary" || continue
            if "$binary" --list --exact "$test_name" > "$TMPDIR/test-list" 2>/dev/null \
              && grep -Fxq "$test_name: test" "$TMPDIR/test-list"; then
              selected="$binary"
              count=$((count + 1))
            fi
          done
          test "$count" -eq 1
          status=0
          # Octet metadata fixtures read the workspace manifest, so run from the source root.
          (cd source && "$selected" --exact "$test_name") > "runs/$name.log" 2>&1 || status=$?
          if [ "$status" -ne 0 ]; then cat "runs/$name.log" >&2; fi
          receipt "$requirement" positive "$target" "$status" "runs/$name.log" "$selected" "$name" \
            --argv "$test_name"
        }
        unit_test machine::tests::vm_shard_run_derives_pass_from_observed_node_receipts boundary-positive \
          "$boundary" src/nixos/shardtests.rs
        unit_test machine::tests::vm_aggregate_admits_only_derived_shards aggregate-positive \
          "$aggregate" src/nixos/shardaggtests.rs

        # Negative executions: the real CLI must deny synthetic, unobserved VM inputs.
        vm=runs/vm
        mkdir -p "$vm"
        for kind in identity startup health control-loop heartbeat; do
          printf '<vm-synthetic "%s">\n' "$kind" > "$vm/$kind.preserves"
        done
        printf 'synthetic\n' > "$vm/run.txt"
        molten test nixos-vm topology --node node_a --package-ref store:synthetic \
          --package-path /nix/store/synthetic --caveat 'synthetic negative input' \
          --out "$vm/topology.preserves"
        molten test nixos-vm node-evidence --node node_a --state-root /var/lib/molten \
          --startup "$vm/startup.preserves" --health "$vm/health.preserves" \
          --control-loop "$vm/control-loop.preserves" --heartbeat "$vm/heartbeat.preserves" \
          --log "$vm/run.txt" --out "$vm/node-evidence.preserves"
        molten test nixos-vm run-receipt --topology "$vm/topology.preserves" \
          --node-evidence "$vm/node-evidence.preserves" --scenario synthetic \
          --child-ref "$(file_ref "$vm/run.txt")" --log "$vm/run.txt" \
          --caveat 'synthetic negative input' --out "$vm/test-run.preserves"
        status=0
        molten test nixos-vm shard-run --shard-id nixos-vm-synthetic --topology "$vm/topology.preserves" \
          --node-evidence "$vm/node-evidence.preserves" --test-run "$vm/test-run.preserves" \
          --log "$vm/run.txt" --caveat 'synthetic negative input' --out "$vm/shard.preserves" \
          > runs/boundary-negative.log 2>&1 || status=$?
        receipt "$boundary" negative src/nixos/vm/parts/validation/p008/body.rs "$status" runs/boundary-negative.log \
          "$vm/shard.preserves" boundary-negative --argv shard-run
        status=0
        molten test nixos-vm aggregate --topology-ref "$(file_ref "$vm/topology.preserves")" \
          --package-ref store:synthetic --manifest-ref "$(file_ref "$vm/run.txt")" \
          --required-shard-id nixos-vm-synthetic --shard "$vm/shard.preserves" \
          --caveat 'synthetic negative input' --out "$vm/aggregate.preserves" \
          > runs/aggregate-negative.log 2>&1 || status=$?
        receipt "$aggregate" negative src/nixos/vm/parts/validation/p009/body.rs "$status" runs/aggregate-negative.log \
          "$vm/aggregate.preserves" aggregate-negative --argv aggregate

        molten test traceability scan --root source --requirement "$boundary" --requirement "$aggregate" \
          --receipt runs/boundary-positive.preserves --receipt runs/boundary-negative.preserves \
          --receipt runs/aggregate-positive.preserves --receipt runs/aggregate-negative.preserves \
          --require-receipt-backed --out "$out/traceability-pass.preserves"

        # Missing negative evidence for a real requirement must deny.
        if molten test traceability scan --root source --requirement "$boundary" \
          --receipt runs/boundary-positive.preserves --require-receipt-backed \
          --out "$out/traceability-deny.preserves" 2> "$out/traceability-deny.err"; then
          echo "real requirement without negative evidence unexpectedly passed" >&2
          exit 1
        fi
        # A requirement absent from the real tree cannot be selected.
        if molten test traceability scan --root source --requirement molten.testing.absent_probe \
          2> "$out/traceability-absent.err"; then
          echo "absent requirement unexpectedly scanned" >&2
          exit 1
        fi
        cp -R runs "$out/runs"
      '';

  consensus-fastpath-model-profile =
    pkgs.runCommand "molten-consensus-fastpath-model-profile"
      {
        nativeBuildInputs = [
          pkgs.nickel
          pkgs.jq
          pkgs.ripgrep
        ];
        src = sourceForConfigChecks;
      }
      ''
        set -euo pipefail
        cd "$src"
        profile=config/consensus-fastpath/profile.ncl
        negative_production=config/consensus-fastpath/negative-production.ncl
        negative_reference=config/consensus-fastpath/negative-reference.ncl
        expected_profiles=2
        expected_three_replicas=3
        expected_five_replicas=5

        nickel typecheck "$profile"
        nickel export --format json "$profile" > "$TMPDIR/profile.json"
        test "$(jq 'length' "$TMPDIR/profile.json")" = "$expected_profiles"
        jq -e '.three_replica.claim_profile == "pure-model-only"' "$TMPDIR/profile.json"
        jq -e \
          --argjson three "$expected_three_replicas" \
          --argjson five "$expected_five_replicas" \
          '.three_replica.node_count == $three and .five_replica.node_count == $five' \
          "$TMPDIR/profile.json"

        for fixture in "$negative_production" "$negative_reference"; do
          if nickel export --format json "$fixture" > "$TMPDIR/negative.json" 2> "$TMPDIR/negative.stderr"; then
            echo "negative fast-path profile unexpectedly passed: $fixture" >&2
            exit 1
          fi
        done

        # Acceleration descriptors stay default-off and model/simulation-scoped, each over
        # the live base its voter count runs; service profiles select them from a group
        # manifest and bind the same replica. Every negative case must fail while the
        # unmodified control descriptors and service profiles pass.
        # r[verify molten.consensus.fast_path_acceleration.profile]
        # r[verify molten.consensus.fast_path_acceleration.compatibility]
        acceleration=config/consensus-fastpath/acceleration-profile.ncl
        negative_acceleration=config/consensus-fastpath/negative-acceleration.ncl
        expected_negative_acceleration_cases=29
        nickel typecheck "$acceleration"
        nickel export --format json "$acceleration" > "$TMPDIR/acceleration.json"
        jq -e '[.three_replica, .five_replica] | all(
          .enablement == "disabled"
          and .claim_profile == "experimental-default-off"
          and (.environment.selection == "pure-model" or .environment.selection == "deterministic-simulation")
        )' "$TMPDIR/acceleration.json"
        jq -e '.three_replica.base.implementation_profile == "live-raft-static-v1"
          and .five_replica.base.implementation_profile == "live-raft-static-5-v1"' "$TMPDIR/acceleration.json"
        jq -e '.selection.selection_source == "group-manifest"' "$TMPDIR/acceleration.json"
        jq -e '[.three_replica_service, .five_replica_service] | all(
          .selection.selection_source == "group-manifest"
          and .replica.membership == "static"
          and .replica.implementation_profile == .descriptor.base.implementation_profile
          and .descriptor.enablement == "disabled"
        )' "$TMPDIR/acceleration.json"
        nickel export --format json "$negative_acceleration" --field control > "$TMPDIR/control.json"
        printf 'std.record.fields (import "%s/%s")\n' "$PWD" "$negative_acceleration" > "$TMPDIR/cases.ncl"
        nickel export --format json "$TMPDIR/cases.ncl" | jq -r '.[] | select(. != "control")' > "$TMPDIR/cases.txt"
        test "$(wc -l < "$TMPDIR/cases.txt")" = "$expected_negative_acceleration_cases"
        while read -r case; do
          if nickel export --format json "$negative_acceleration" --field "$case" > "$TMPDIR/negative.json" 2> "$TMPDIR/negative.stderr"; then
            echo "negative acceleration descriptor unexpectedly passed: $case" >&2
            exit 1
          fi
        done < "$TMPDIR/cases.txt"

        # Routing profiles are typed, default-free and default-off: the only routing
        # default is original-only, every descriptor references it, every adaptive
        # profile is disabled, and every negative routing case fails while both
        # unmodified controls pass.
        # r[verify molten.consensus.fast_path_acceleration.adaptive_policy]
        routing=config/consensus-fastpath/routing-profile.ncl
        negative_routing=config/consensus-fastpath/routing-negative.ncl
        expected_negative_routing_cases=38
        nickel typecheck "$routing"
        nickel export --format json "$routing" > "$TMPDIR/routing.json"
        jq -e '.original_only.identity.routing_id == "original-only-routing-v1"
          and .original_only.mode == "original-only"
          and (.original_only | has("adaptive") | not)' "$TMPDIR/routing.json"
        jq -e '[.[] | select(.mode == "adaptive")] | all(.enablement == "disabled")' "$TMPDIR/routing.json"
        jq -e '[.[] | .claim_profile] | all(. == "experimental-default-off")' "$TMPDIR/routing.json"
        jq -e '[.three_replica, .five_replica] | all(.routing_profile_ref == "original-only-routing-v1")' \
          "$TMPDIR/acceleration.json"
        for control in control original_only_control; do
          nickel export --format json "$negative_routing" --field "$control" > "$TMPDIR/routing-control.json"
        done
        printf 'std.record.fields (import "%s/%s")\n' "$PWD" "$negative_routing" > "$TMPDIR/routing-cases.ncl"
        nickel export --format json "$TMPDIR/routing-cases.ncl" \
          | jq -r '.[] | select(. != "control" and . != "original_only_control")' > "$TMPDIR/routing-cases.txt"
        test "$(wc -l < "$TMPDIR/routing-cases.txt")" = "$expected_negative_routing_cases"
        while read -r case; do
          if nickel export --format json "$negative_routing" --field "$case" > "$TMPDIR/negative.json" 2> "$TMPDIR/negative.stderr"; then
            echo "negative routing profile unexpectedly passed: $case" >&2
            exit 1
          fi
        done < "$TMPDIR/routing-cases.txt"

        # Benchmark profiles are loopback, environment-unbound non-claims whose thresholds
        # stay unaccepted (H1, H3). The Rust harness mirror (fastpath/bench/profile.rs)
        # uses exactly these workloads, and every negative benchmark case fails while both
        # unmodified controls pass.
        # r[verify molten.consensus.fast_path_acceleration.production_admission]
        # r[verify molten.consensus.fast_path_acceleration.nonclaims]
        benchmark=config/consensus-fastpath/benchmark-profile.ncl
        negative_benchmark=config/consensus-fastpath/benchmark-negative.ncl
        expected_negative_benchmark_cases=40
        nickel typecheck "$benchmark"
        nickel export --format json "$benchmark" > "$TMPDIR/benchmark.json"
        jq -e '[.[]] | length == 1 and all(
          .environment.kind == "loopback"
          and .environment.binding == "unbound"
          and .environment.environment_ref == "loopback-experimental-v1"
          and .claim == "non-claim"
          and .thresholds.status == "unaccepted"
          and .replica_count == 3
          and .fault_schedule == "minority-partition"
          and .arms.adaptive.tick_micros == 1000
        )' "$TMPDIR/benchmark.json"
        jq -e '.loopback_smoke.workload == {"latency_operations": 4, "batch_operations": 4, "hot_key_every": 2}
          and .loopback_smoke.warmup_operations == 1
          and .loopback_smoke.duration.max_arm_seconds == 120' "$TMPDIR/benchmark.json"
        jq -e '.adaptive_loopback.identity.routing_id == "adaptive-loopback-routing-v1"' "$TMPDIR/routing.json"
        nickel export --format json "$negative_benchmark" --field control > "$TMPDIR/benchmark-control.json"
        printf 'std.record.fields (import "%s/%s")\n' "$PWD" "$negative_benchmark" > "$TMPDIR/benchmark-cases.ncl"
        nickel export --format json "$TMPDIR/benchmark-cases.ncl" \
          | jq -r '.[] | select(. != "control")' > "$TMPDIR/benchmark-cases.txt"
        test "$(wc -l < "$TMPDIR/benchmark-cases.txt")" = "$expected_negative_benchmark_cases"
        while read -r case; do
          if nickel export --format json "$negative_benchmark" --field "$case" > "$TMPDIR/negative.json" 2> "$TMPDIR/negative.stderr"; then
            echo "negative benchmark profile unexpectedly passed: $case" >&2
            exit 1
          fi
        done < "$TMPDIR/benchmark-cases.txt"

        # The pure core reads no ambient time, files, or environment at all; the live shell
        # takes its clock as an injected `fn() -> Instant` port, so outside its test-only
        # `tests/` and `bench/` modules it never calls `Instant::now` or reads the system
        # clock, files, or environment either.
        shell_ambient='flux_profiler|enable_profiler|std::fs|std::env|Instant::now|SystemTime'
        shell_guard() { rg -n -g '!**/tests/**' -g '!**/bench/**' "$shell_ambient" "$1"; }
        if rg -n 'flux_profiler|enable_profiler|std::fs|std::env|std::time::Instant' crates/molten-fastpath-core/src \
          || shell_guard src/fabric_consistency/fastpath; then
          echo "pure fast-path model contains an ambient shell dependency" >&2
          exit 1
        fi
        # Negative fixture: the same guard catches `Instant::now` planted in a shell file,
        # and still ignores it in a test-only module.
        planted="$TMPDIR/planted-shell"
        mkdir -p "$planted/shell" "$planted/tests"
        printf 'fn tick() -> std::time::Instant { std::time::Instant::now() }\n' > "$planted/tests/clock.rs"
        if shell_guard "$planted" > /dev/null; then
          echo "shell ambient guard flagged a test-only module" >&2
          exit 1
        fi
        cp "$planted/tests/clock.rs" "$planted/shell/clock.rs"
        if ! shell_guard "$planted" > /dev/null; then
          echo "shell ambient guard missed Instant::now in a shell file" >&2
          exit 1
        fi
        touch "$out"
      '';

  # r[impl molten.nickel_toolchain.cohort]
  # r[verify molten.nickel_toolchain.cohort]
  # r[verify molten.nickel_toolchain.compatibility]
  # r[verify molten.nickel_toolchain.validation]
  nickel-toolchain-cohort =
    pkgs.runCommand "molten-nickel-toolchain-cohort"
      {
        nativeBuildInputs = [
          pkgs.nickel
          pkgs.jq
          pkgs.ripgrep
        ];
        src = sourceForConfigChecks;
      }
      ''
        set -euo pipefail
        cd "$src"
        nickel --version | tee "$TMPDIR/nickel-version.txt"
        grep -Fq 'nickel 1.17.0 (rev 1320a98)' "$TMPDIR/nickel-version.txt"
        rg -U 'name = "nickel-lang"\nversion = "2.2.0"' Cargo.lock
        rg -U 'name = "nickel-lang-core"\nversion = "0.18.0"' Cargo.lock
        rg -U 'name = "nickel-lang-parser"\nversion = "0.3.0"' Cargo.lock
        rg -U 'name = "nickel-lang-vector"\nversion = "0.2.0"' Cargo.lock
        jq -e '.nodes."nickel-cli".locked.rev == "1320a983e6c3d1e2fb53dd2464b084b4903b1426"' flake.lock >/dev/null
        fixture_candidate_ref=blake3:d54663d8d304af6d5f486ead64a51c06d74e1ab6320f62b2c6e9864dfe5f33c6
        candidate_input="candidate_source_ref=\"$fixture_candidate_ref\""
        nickel export docs/production-node-profile.ncl -- "$candidate_input" > "$TMPDIR/production-profile.json"
        for fixture in \
          docs/production-profile-fixtures/negative/malformed-ref.ncl \
          docs/production-profile-fixtures/negative/fractional-limit.ncl \
          docs/production-profile-fixtures/negative/unsupported-metadata.ncl \
          docs/production-profile-fixtures/negative/missing-required-adapter.ncl
        do
          if nickel export "$fixture" > "$TMPDIR/negative.json" 2> "$TMPDIR/negative.err"; then
            echo "negative Nickel cohort fixture unexpectedly exported: $fixture" >&2
            exit 1
          fi
        done
        printf '%s\n' 'import "missing-cohort-import.ncl"' > "$TMPDIR/missing-import.ncl"
        if nickel export "$TMPDIR/missing-import.ncl" > "$TMPDIR/missing-import.json" 2> "$TMPDIR/missing-import.err"; then
          echo 'missing Nickel import unexpectedly exported' >&2
          exit 1
        fi
        touch "$out"
      '';

  production-profile-fixtures =
    pkgs.runCommand "molten-production-profile-fixtures"
      {
        nativeBuildInputs = [
          pkgs.nickel
          pkgs.diffutils
        ];
        src = sourceForConfigChecks;
      }
      ''
        set -euo pipefail
        cp -R $src source
        chmod -R u+w source
        cd source

        fixture_candidate_ref=blake3:d54663d8d304af6d5f486ead64a51c06d74e1ab6320f62b2c6e9864dfe5f33c6
        candidate_input="candidate_source_ref=\"$fixture_candidate_ref\""
        nickel export docs/production-node-profile.ncl -- "$candidate_input" > "$TMPDIR/production-node-profile.json"
        nickel export docs/production-profile-fixtures/valid.ncl > "$TMPDIR/production-profile-valid.json"
        diff -u "$TMPDIR/production-profile-valid.json" "$TMPDIR/production-node-profile.json"
        nickel export docs/production-node-profile.ncl --field profile.resource_limits -- "$candidate_input" > "$TMPDIR/resource-limits.json"
        diff -u docs/production-profile-fixtures/expected-resource-limits.json "$TMPDIR/resource-limits.json"

        if nickel export docs/production-node-profile.ncl > "$TMPDIR/missing-candidate.json" 2> "$TMPDIR/missing-candidate.err"; then
          echo "production profile without a candidate input unexpectedly exported" >&2
          exit 1
        fi

        failed=0
        for fixture in docs/production-profile-fixtures/negative/*.ncl; do
          name=$(basename "$fixture")
          if nickel export "$fixture" > "$TMPDIR/$name.json" 2> "$TMPDIR/$name.err"; then
            echo "negative fixture unexpectedly exported: $fixture" >&2
            failed=1
          fi
        done
        if [ "$failed" -ne 0 ]; then
          exit 1
        fi
        touch "$out"
      '';

  contract-export-drift-gate =
    pkgs.runCommand "molten-contract-export-drift-gate"
      {
        nativeBuildInputs = [
          pkgs.nickel
          pkgs.diffutils
        ];
        src = sourceForConfigChecks;
      }
      ''
        set -euo pipefail
        cp -R $src source
        chmod -R u+w source
        cd source

        nickel export cairn-policy/default.ncl > "$TMPDIR/cairn-policy.json"
        diff -u cairn-policy/generated/cairn-policy.json "$TMPDIR/cairn-policy.json"

        nickel export docs/plugin-extension-contracts/storage.contract-envelope.ncl > "$TMPDIR/storage.contract-envelope.json"
        diff -u docs/plugin-extension-contracts/generated/storage.contract-envelope.json "$TMPDIR/storage.contract-envelope.json"
        nickel export docs/plugin-extension-contracts/storage.grant-envelope.ncl > "$TMPDIR/storage.grant-envelope.json"
        diff -u docs/plugin-extension-contracts/generated/storage.grant-envelope.json "$TMPDIR/storage.grant-envelope.json"

        fixture_candidate_ref=blake3:d54663d8d304af6d5f486ead64a51c06d74e1ab6320f62b2c6e9864dfe5f33c6
        candidate_input="candidate_source_ref=\"$fixture_candidate_ref\""
        nickel export docs/production-node-profile.ncl --field profile.resource_limits -- "$candidate_input" > "$TMPDIR/resource-limits.json"
        diff -u docs/production-profile-fixtures/expected-resource-limits.json "$TMPDIR/resource-limits.json"

        failed=0
        positive_fixture() {
          label="$1"
          fixture="$2"
          if ! nickel export "$fixture" > "$TMPDIR/$label.json" 2> "$TMPDIR/$label.err"; then
            echo "positive fixture failed: $fixture" >&2
            cat "$TMPDIR/$label.err" >&2
            failed=1
          fi
        }
        negative_fixture() {
          label="$1"
          fixture="$2"
          if nickel export "$fixture" > "$TMPDIR/$label.json" 2> "$TMPDIR/$label.err"; then
            echo "negative fixture unexpectedly exported: $fixture" >&2
            failed=1
          fi
        }

        if ! nickel export docs/production-node-profile.ncl -- "$candidate_input" > "$TMPDIR/production-node-profile.json" 2> "$TMPDIR/production-node-profile.err"; then
          echo "customized production profile failed" >&2
          cat "$TMPDIR/production-node-profile.err" >&2
          failed=1
        fi
        if nickel export docs/production-node-profile.ncl > "$TMPDIR/production-node-profile-missing.json" 2> "$TMPDIR/production-node-profile-missing.err"; then
          echo "production profile without candidate input unexpectedly exported" >&2
          failed=1
        fi
        positive_fixture production-profile-valid docs/production-profile-fixtures/valid.ncl
        diff -u "$TMPDIR/production-profile-valid.json" "$TMPDIR/production-node-profile.json"
        for fixture in docs/production-profile-fixtures/negative/*.ncl; do
          negative_fixture "production-$(basename "$fixture" .ncl)" "$fixture"
        done
        # r[impl molten.runtime_spine.preserves_boundary_profile.final_validation]
        # r[impl molten.runtime_spine.preserves_boundary_profile.final_validation.fixtures]
        # r[verify molten.runtime_spine.preserves_boundary_profile.docs]
        # r[verify molten.runtime_spine.preserves_boundary_profile.docs.non_claims]
        # r[verify molten.runtime_spine.preserves_boundary_profile.fixtures.positive]
        # r[verify molten.runtime_spine.preserves_boundary_profile.fixtures.negative]
        positive_fixture preserves-boundary-profile-valid docs/preserves-boundary-profile/valid.ncl
        # r[verify molten.runtime_spine.preserves_boundary_profile.validation]
        # Each negative must fail with the diagnostic of the rule it breaks, not an unrelated error.
        while IFS='|' read -r name expected; do
          fixture="docs/preserves-boundary-profile/$name.ncl"
          label="preserves-boundary-$name"
          negative_fixture "$label" "$fixture"
          if ! grep -Fq "$expected" "$TMPDIR/$label.err"; then
            echo "negative fixture $fixture did not report: $expected" >&2
            failed=1
          fi
        done <<'PROFILE_NEGATIVES'
        non-canonical|non-canonical-bytes: node-control-envelope
        missing-schema-label|missing definition for `schema_label`
        stale-ref|stale-blake3-ref:
        uppercase-ref|stale-blake3-ref:
        unsupported-consumer|unsupported-consumer: evidence-envelope
        missing-non-claim|missing-boundary-non-claim:
        raw-core-coupling|raw-preserves-core-coupling: receipt
        PROFILE_NEGATIVES
        grep -Fq 'Profile success proves canonical boundary identity and adapter placement only' \
          docs/modularity-boundaries.md
        grep -Fq 'it does not prove transport liveness, actor authority correctness, replay completeness, or Valence Evidence IR acceptance' \
          docs/modularity-boundaries.md
        positive_fixture peer-profile-valid docs/peer-profile-fixtures/valid.ncl
        for fixture in docs/peer-profile-fixtures/negative/*.ncl; do
          negative_fixture "peer-$(basename "$fixture" .ncl)" "$fixture"
        done
        for fixture in docs/multinode-scenario-fixtures/valid/*.ncl; do
          positive_fixture "multinode-valid-$(basename "$fixture" .ncl)" "$fixture"
        done
        for fixture in docs/multinode-scenario-fixtures/negative/*.ncl; do
          negative_fixture "multinode-negative-$(basename "$fixture" .ncl)" "$fixture"
        done
        positive_fixture plugin-storage docs/plugin-extension-contracts/storage.ncl
        positive_fixture plugin-storage-grant docs/plugin-extension-contracts/storage.grant.ncl
        positive_fixture plugin-storage-revoked-grant docs/plugin-extension-contracts/storage-revoked.grant.ncl
        positive_fixture plugin-storage-contract-envelope docs/plugin-extension-contracts/storage.contract-envelope.ncl
        positive_fixture plugin-storage-grant-envelope docs/plugin-extension-contracts/storage.grant-envelope.ncl
        for fixture in docs/plugin-extension-contracts/storage-*.ncl docs/plugin-extension-contracts/storage-*.grant.ncl; do
          case "$fixture" in
            docs/plugin-extension-contracts/storage-revoked.grant.ncl|docs/plugin-extension-contracts/storage.contract-envelope.ncl|docs/plugin-extension-contracts/storage.grant-envelope.ncl) continue ;;
          esac
          negative_fixture "plugin-$(basename "$fixture" .ncl)" "$fixture"
        done
        positive_fixture cairn-policy-default cairn-policy/default.ncl
        for fixture in cairn-policy/fixtures/*.ncl; do
          name=$(basename "$fixture" .ncl)
          case "$name" in
            valid*) positive_fixture "cairn-$name" "$fixture" ;;
            *) negative_fixture "cairn-$name" "$fixture" ;;
          esac
        done

        if [ "$failed" -ne 0 ]; then
          exit 1
        fi
        touch "$out"
      '';

  # Phase 2 / Phase 4 structural monolith CI guard: zero `parts/**/body.rs` `include!()` shards,
  # zero `compat_module!` aliases, single `wasmtime` major version in `Cargo.lock`, and zero
  # retired Wasmtime-33 RPC crates (`wasmtime-rpc`, `wrpc-*`) in workspace manifests.
  structural-monolith-guard =
    pkgs.runCommand "molten-structural-monolith-guard"
      {
        nativeBuildInputs = [ pkgs.nushell ];
        src = sourceForConfigChecks;
      }
      ''
        set -euo pipefail
        HOME="$TMPDIR" XDG_CONFIG_HOME="$TMPDIR" \
          nu --no-config-file "$src/scripts/structural-monolith-guard.nu" --root "$src"
        touch "$out"
      '';

  # Planted positive and negative controls proving `structural-monolith-guard` fails closed on
  # each structural invariant violation while passing on clean fixtures.
  structural-monolith-guard-controls =
    pkgs.runCommand "molten-structural-monolith-guard-controls"
      {
        nativeBuildInputs = [ pkgs.nushell ];
        src = sourceForConfigChecks;
      }
      ''
        set -euo pipefail
        HOME="$TMPDIR" XDG_CONFIG_HOME="$TMPDIR" \
          nu --no-config-file "$src/scripts/structural-monolith-guard-controls.nu"
        touch "$out"
      '';
}
