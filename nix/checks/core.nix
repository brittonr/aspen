# Core workspace build, test, lint, formatting, authority boundary, model, and oracle checks.
{
  pkgs,
  system,
  onixpkgs,
  rustToolchain,
  targetTriple,
  rustLibDir,
  ws,
  releasePolicyWs,
  mkUnit2nixWorkspace,
  mkUnit2nixRust,
  kacheCacheDir,
  kacheKeySalt,
  moltenPkg,
  moltenOwnedCrates,
  moltenRootTestBinaries,
  moltenTestBinaries,
  noStdKernelNames,
  sourceForConfigChecks,
  startupBindingSource,
  startupSourceBinding,
  octet-toolchain,
  dependencyAudit,
  fastpathQuint,
  doltlite-src,
  doltliteSourceAdmitted,
  doltliteOracle,
}:
let
  # The guard mutant patches `crates/molten-fastpath-core/src/quorate.rs`; the mutated workspace
  # rebuilds that path dependency, so the `fastpathquint` tests link the mutated admission guard.
  fastpathMutantWs = mkUnit2nixWorkspace {
    src = fastpathQuint.mutateSource sourceForConfigChecks;
  };
  fastpathMutantTests = moltenRootTestBinaries fastpathMutantWs;

  # r[impl molten.testing.ci_workspace_member_coverage]
  # Every workspace member's test binaries; each per-member graph adds only that member's dev-deps.
  # The no_std kernel crates run here under their default (std) feature set, like molten-core;
  # their no_std builds are gated separately by `checks.<kernel>-no-std`.
  memberTestBinaries =
    workspace: name: (workspace.test.workspaceMembers.${name}.build).override { buildTests = true; };
  workspaceTestBinarySets = pkgs.lib.genAttrs noStdKernelNames (memberTestBinaries ws) // {
    molten = moltenTestBinaries;
    molten-core = memberTestBinaries ws "molten-core";
    molten-node-host = memberTestBinaries ws "molten-node-host";
    # The workspace plan omits this member's binary target, which holds all of its unit tests; the
    # release-policy plan (generated with `--bin molten-release-policy`) carries it. Its tests embed
    # repository fixtures (`../../../config/...`), so the test build unpacks the whole source.
    molten-release-policy = (memberTestBinaries releasePolicyWs "molten-release-policy").overrideAttrs (_old: {
      src = sourceForConfigChecks;
      sourceRoot = "source/crates/molten-release-policy";
    });
  };

  # r[impl molten.testing.ci_workspace_member_coverage]
  # `cargo nextest run --profile ci` over prebuilt unit2nix test binaries of the selected workspace
  # members (attrset member -> binaries). `receipt` adds the canonical CI run receipt; `postRun`
  # runs inside the source copy after nextest wrote target/nextest/ci/junit.xml.
  mkWorkspaceNextest =
    {
      name,
      members,
      receipt ? false,
      postRun ? "",
    }:
    pkgs.runCommand name
      {
        nativeBuildInputs = [
          rustToolchain
          pkgs.cargo-nextest
          pkgs.nickel
          fastpathQuint.quint
          pkgs.perl
          pkgs.python3
        ]
        ++ pkgs.lib.optional receipt moltenPkg;
        src = sourceForConfigChecks;
        testBinarySets = pkgs.lib.concatStringsSep " " (
          pkgs.lib.mapAttrsToList (member: binaries: "${member}=${binaries}") members
        );
        inherit targetTriple rustLibDir;
      }
      ''
        set -euo pipefail
        export HOME="$TMPDIR/home"
        mkdir -p "$HOME"
        cp -R $src source
        chmod -R u+w source
        cd source
        cargo metadata --format-version 1 --no-deps --locked > cargo-metadata.json
        perl -MJSON::PP -e '
          use strict;
          use warnings;
          my $metadata_path = "cargo-metadata.json";
          my $target_triple = $ENV{targetTriple};
          my $rust_lib_dir = $ENV{rustLibDir};
          my $metadata = decode_json(do { local $/; open my $fh, "<", $metadata_path or die "open $metadata_path: $!"; <$fh> });
          my %packages = map { $_->{name} => $_ } @{$metadata->{packages}};

          my %rust_binaries;
          my $target_directory;
          for my $set (split " ", $ENV{testBinarySets}) {
            my ($member, $root) = split /=/, $set, 2;
            my $package = $packages{$member} or die "cargo metadata did not contain package $member\n";
            my $test_dir = "$root/tests";
            die "missing unit2nix test binary directory for $member: $test_dir\n" unless -d $test_dir;
            $target_directory //= $root;
            my $index = 0;
            for my $path (sort glob("$test_dir/*")) {
              next unless -f $path && -x $path;
              next unless system("$path --list --format terse >/dev/null 2>&1") == 0;
              (my $name = $path) =~ s{.*/}{};
              my $id = "$member" . "::nix-test/$index/$name";
              $rust_binaries{$id} = {
                "binary-id" => $id,
                "binary-name" => $name,
                "package-id" => $package->{id},
                "kind" => "test",
                "binary-path" => $path,
                "build-platform" => "target",
              };
              $index++;
            }
            die "no libtest-compatible binaries found for $member in $test_dir\n" unless $index;
          }
          die "no workspace member test binaries selected\n" unless defined $target_directory;

          my $binaries_metadata = {
            "rust-build-meta" => {
              "target-directory" => $target_directory,
              "base-output-directories" => ["tests"],
              "non-test-binaries" => {},
              "build-script-out-dirs" => {},
              "build-script-info" => {},
              "linked-paths" => [],
              "platforms" => {
                "host" => {
                  "platform" => {
                    "triple" => $target_triple,
                    "target-features" => "unknown",
                  },
                  "libdir" => {
                    "status" => "available",
                    "path" => $rust_lib_dir,
                  },
                },
                "targets" => [],
              },
              "target-platforms" => [{
                "triple" => $target_triple,
                "target-features" => "unknown",
              }],
              "target-platform" => undef,
            },
            "rust-binaries" => \%rust_binaries,
          };

          open my $out, ">", "binaries-metadata.json" or die "write binaries-metadata.json: $!";
          print $out JSON::PP->new->canonical->pretty->encode($binaries_metadata);
        '
        cargo nextest run \
          --profile ci \
          --user-config-file none \
          --cargo-metadata cargo-metadata.json \
          --binaries-metadata binaries-metadata.json \
          --no-tests fail
        mkdir -p "$out"
        cp cargo-metadata.json binaries-metadata.json "$out"/
        if [ ! -s target/nextest/ci/junit.xml ]; then
          echo "missing CI JUnit evidence at target/nextest/ci/junit.xml" >&2
          find target/nextest -maxdepth 4 -type f | sort >&2 || true
          exit 1
        fi
        cp target/nextest/ci/junit.xml "$out"/
        # Every selected member must have executed tests: a member silently dropped by a filter fails.
        python3 scripts/ci-coverage.py junit-members --junit target/nextest/ci/junit.xml \
          $(for set in $testBinarySets; do printf ' --member %s' "''${set%%=*}"; done)
        ${pkgs.lib.optionalString receipt ''
          molten test traceability ci-run-receipt \
            --source-marker "$src" \
            --profile-id ci \
            --command-surface 'cargo nextest run --profile ci --user-config-file none --cargo-metadata cargo-metadata.json --binaries-metadata binaries-metadata.json --no-tests fail' \
            --nextest-config .config/nextest.toml \
            --cargo-metadata cargo-metadata.json \
            --binaries-metadata binaries-metadata.json \
            --junit target/nextest/ci/junit.xml \
            --caveat 'JUnit is a rendered view over canonical CI receipt metadata' \
            --out "$out/ci-test-run-receipt.preserves"
        ''}
        ${postRun}
      '';
  # The hermetic molten-core rail also proves its Hegel properties exist, ran, and passed.
  moltenCoreHegelCoverage = ''
    python3 scripts/ci-coverage.py hegel-coverage --junit target/nextest/ci/junit.xml
    printf 'hegel-coverage decision=pass\n' > "$out/hegel-coverage.txt"
  '';

  nextest = mkWorkspaceNextest {
    name = "molten-nextest";
    members = workspaceTestBinarySets;
    receipt = true;
    postRun = moltenCoreHegelCoverage;
  };
in
{
  # The hermetic nextest check supplies binary metadata for CLI tests
  # using CARGO_BIN_EXE_molten; the raw unit2nix libtest runner does not.
  molten = nextest;
  molten-node-host = mkWorkspaceNextest {
    name = "molten-node-host-nextest";
    members = { inherit (workspaceTestBinarySets) molten-node-host; };
  };
  molten-core = mkWorkspaceNextest {
    name = "molten-core-nextest";
    members = { inherit (workspaceTestBinarySets) molten-core; };
    postRun = moltenCoreHegelCoverage;
  };
  molten-release-policy = mkWorkspaceNextest {
    name = "molten-release-policy-nextest";
    members = { inherit (workspaceTestBinarySets) molten-release-policy; };
  };
  # Full molten-core unit/property tests under the default std feature set.
  molten-core-tests = ws.test.check."molten-core";
  clippy = ws.clippy.allWorkspaceMembers;

  # Every workspace member's tests under the CI profile, plus the canonical CI run receipt.
  inherit nextest;

  nextest-config =
    pkgs.runCommand "molten-nextest-config-check"
      {
        nativeBuildInputs = [
          rustToolchain
          pkgs.cargo-nextest
          pkgs.gnugrep
          pkgs.python3
        ];
        src = sourceForConfigChecks;
      }
      ''
        set -euo pipefail
        cp -R $src source
        chmod -R u+w source
        cd source
        cargo nextest show-config version --user-config-file none --profile default > default.txt
        cargo nextest show-config version --user-config-file none --profile ci > ci.txt
        cargo nextest show-config version --user-config-file none --profile deterministic > deterministic.txt
        cargo nextest show-config version --user-config-file none --profile exploratory > exploratory.txt
        cargo nextest show-config version --user-config-file none --profile fast-core > fast-core.txt
        cargo nextest show-config version --user-config-file none --profile harness > harness.txt
        cargo nextest show-config version --user-config-file none --profile cli > cli.txt
        cargo nextest show-config version --user-config-file none --profile distributed-simulation > distributed-simulation.txt
        cargo nextest show-config version --user-config-file none --profile outside-in > outside-in.txt
        cargo nextest show-config version --user-config-file none --profile vm-platform > vm-platform.txt
        cargo nextest show-config version --user-config-file none --profile dogfood-soak > dogfood-soak.txt
        mkdir -p $out
        cp default.txt ci.txt deterministic.txt exploratory.txt fast-core.txt harness.txt cli.txt distributed-simulation.txt outside-in.txt vm-platform.txt dogfood-soak.txt .config/nextest.toml $out/
        profiles='ci deterministic exploratory fast-core harness cli distributed-simulation outside-in vm-platform dogfood-soak'
        profile_block_context=16
        for profile in $profiles; do
          grep -q "^\[profile.$profile\]" .config/nextest.toml
          grep -A $profile_block_context "^\[profile.$profile\]" .config/nextest.toml | grep '^default-filter = ' > "$out/$profile-filter.txt"
          grep -A $profile_block_context "^\[profile.$profile\]" .config/nextest.toml | grep '^junit = ' > "$out/$profile-junit-config.txt"
        done
        grep -A $profile_block_context '^\[profile.exploratory\]' .config/nextest.toml | grep '^retries = 1' > $out/exploratory-retry-policy.txt
        grep -A $profile_block_context '^\[profile.exploratory\]' .config/nextest.toml | grep '^flaky-result = "pass"' > $out/exploratory-flaky-result.txt
        # r[impl molten.testing.ci_workspace_member_coverage]
        # CI and deterministic profiles must name every workspace member; a planted drop must deny.
        python3 scripts/ci-coverage.py nextest-scope
        planted="$TMPDIR/planted-scope"
        mkdir -p "$planted/.config"
        cp Cargo.toml "$planted/"
        for member in crates/molten-*/; do
          mkdir -p "$planted/$member"
          cp "$member/Cargo.toml" "$planted/$member/"
        done
        sed 's/all()/all() \& not package(molten-core)/' .config/nextest.toml > "$planted/.config/nextest.toml"
        if python3 scripts/ci-coverage.py --root "$planted" nextest-scope 2> "$out/planted-scope.txt"; then
          echo "nextest scope guard admitted a profile without molten-core" >&2
          exit 1
        fi
        grep -Fxq 'nextest-profile-missing-member:ci:molten-core' "$out/planted-scope.txt"
        grep -Fxq 'nextest-profile-missing-member:deterministic:molten-core' "$out/planted-scope.txt"
        # The fast-path aggregate suite (task 17) selects the fast-path kernel crate and
        # every `fastpath` module of `molten`, and the benchmark runs hold every thread.
        # r[verify molten.consensus.fast_path_acceleration.validation]
        cargo nextest show-config version --user-config-file none --profile fastpath > "$out/fastpath.txt"
        grep -A $profile_block_context '^\[profile.fastpath\]' .config/nextest.toml | grep '^default-filter = ' > "$out/fastpath-filter.txt"
        grep -Fxq "default-filter = 'package(molten-fastpath-core) | (package(molten) & test(/fastpath::/))'" "$out/fastpath-filter.txt"
        grep -A 3 'live_process::fastpath::bench::run::' .config/nextest.toml | grep -Fxq 'threads-required = "num-test-threads"'
        printf 'cargo nextest run --workspace --profile fastpath\n' > $out/fastpath-command.txt
        printf 'nextest-profile-matrix decision=pass diagnostics=none\n' > $out/nextest-profile-matrix.txt
        printf 'cargo nextest run --profile ci\n' > $out/ci-command.txt
        printf 'cargo nextest run --profile deterministic\n' > $out/deterministic-command.txt
        printf 'cargo nextest run --profile exploratory\n' > $out/exploratory-command.txt
        printf 'cargo nextest run --profile fast-core\n' > $out/fast-core-command.txt
        printf 'cargo nextest run --profile harness\n' > $out/harness-command.txt
        printf 'cargo nextest run --profile cli\n' > $out/cli-command.txt
        printf 'cargo nextest run --profile distributed-simulation\n' > $out/distributed-simulation-command.txt
        printf 'cargo nextest run --profile outside-in\n' > $out/outside-in-command.txt
        printf 'cargo nextest run --profile vm-platform\n' > $out/vm-platform-command.txt
        printf 'cargo nextest run --profile dogfood-soak\n' > $out/dogfood-soak-command.txt
        printf 'target/nextest/ci/junit.xml\n' > $out/ci-junit-path.txt
        printf 'target/nextest/deterministic/junit.xml\n' > $out/deterministic-junit-path.txt
        printf 'target/nextest/exploratory/junit.xml\n' > $out/exploratory-junit-path.txt
        printf 'target/nextest/fast-core/junit.xml\n' > $out/fast-core-junit-path.txt
        printf 'target/nextest/harness/junit.xml\n' > $out/harness-junit-path.txt
        printf 'target/nextest/cli/junit.xml\n' > $out/cli-junit-path.txt
        printf 'target/nextest/distributed-simulation/junit.xml\n' > $out/distributed-simulation-junit-path.txt
        printf 'target/nextest/outside-in/junit.xml\n' > $out/outside-in-junit-path.txt
        printf 'target/nextest/vm-platform/junit.xml\n' > $out/vm-platform-junit-path.txt
        printf 'target/nextest/dogfood-soak/junit.xml\n' > $out/dogfood-soak-junit-path.txt
      '';

  fmt =
    pkgs.runCommand "cargo-fmt-check"
      {
        nativeBuildInputs = [ rustToolchain ];
        src = ../..;
      }
      ''
        cp -R $src source
        chmod -R u+w source
        cd source
        cargo fmt --check
        touch $out
      '';

  # Every Molten-owned crate derivation carries the release overflow option (docs/development.md).
  release-overflow-checks =
    let
      missing = builtins.filter (
        name:
        !(builtins.elem "overflow-checks=on" (ws.workspaceMembers.${name}.build.extraRustcOpts or [ ]))
      ) moltenOwnedCrates;
    in
    pkgs.runCommand "molten-release-overflow-checks" { } (
      if missing == [ ] then
        ''touch "$out"''
      else
        ''
          echo "release overflow checks missing for: ${builtins.concatStringsSep " " missing}" >&2
          exit 1
        ''
    );

  cap-std-store-authority =
    pkgs.runCommand "molten-cap-std-store-authority"
      {
        nativeBuildInputs = [ pkgs.ast-grep ];
        src = sourceForConfigChecks;
      }
      ''
        set -euo pipefail
        cd "$src"
        rule=tools/ast-grep/runtime-authority/rules/store-ambient-filesystem-call.yml
        positive=tools/ast-grep/runtime-authority/fixtures/positive/store_ambient_filesystem_calls.rs
        if ast-grep scan --rule "$rule" --json=compact "$positive" > "$TMPDIR/positive.json"; then
          echo "blocking store fixture unexpectedly produced no findings" >&2
          exit 1
        fi
        ast-grep scan --rule "$rule" --json=compact \
          tools/ast-grep/runtime-authority/fixtures/negative/store_capability_shells.rs \
          tools/ast-grep/runtime-authority/fixtures/negative/tests/adversarial_store_setup.rs \
          > "$TMPDIR/negative.json"
        ast-grep scan --rule "$rule" --json=compact \
          crates/molten-artifacts/src/parts/mod \
          src/chunk/store.rs \
          src/chunk/store \
          src/retention \
          crates/molten-retention-core/src \
          src/remote/parts/dataspace \
          src/iroh/parts/exchange \
          > "$TMPDIR/converted.json"
        touch "$out"
      '';

  cap-std-test-workspaces =
    pkgs.runCommand "molten-cap-std-test-workspaces"
      {
        nativeBuildInputs = [ pkgs.ast-grep ];
        src = sourceForConfigChecks;
      }
      ''
        set -euo pipefail
        cd "$src"
        rule=tools/ast-grep/runtime-authority/rules/test-ambient-temp-workspace.yml
        positive=tools/ast-grep/runtime-authority/fixtures/positive/test_ambient_temp_workspace.rs
        if ast-grep scan --rule "$rule" --json=compact "$positive" > "$TMPDIR/positive.json"; then
          echo "blocking test-workspace fixture unexpectedly produced no findings" >&2
          exit 1
        fi
        ast-grep scan --rule "$rule" --json=compact \
          tools/ast-grep/runtime-authority/fixtures/negative/test_capability_workspace.rs \
          > "$TMPDIR/negative.json"
        ast-grep scan --rule "$rule" --json=compact \
          src/test/support.rs \
          src/test/parts/support/p000/body.rs \
          src/test/parts/support/p001/body.rs \
          src/test/parts/support/p002/body.rs \
          crates/molten-cli/src/main/tests/ops/helpers.rs \
          crates/molten-local-materialization/src/local_store/tests.rs \
          src/chunk/store/tests/mod.rs \
          src/retention/tests/verdicts.rs \
          src/retention/tests/screening/forgery.rs \
          src/remote/parts/dataspace/tests/m000/p001/body.rs \
          src/iroh/parts/exchange/tests/m000/p001/body.rs \
          src/evidence/parts/chain/tests/m000/p003/body.rs \
          src/node/daemon/tests/lifecycle/startup.rs \
          src/node/daemon/tests/lifecycle/mailbox.rs \
          src/node/daemon/tests/lifecycle/looping.rs \
          src/node/daemon/tests/services/loopbacks.rs \
          src/node/daemon/tests/services/supervisors.rs \
          tests/cliharness/config/happy.rs \
          tests/cliharness/support/command.rs \
          tests/cliharness/support/archive.rs \
          tests/cliharness/support/nodeops.rs \
          > "$TMPDIR/converted.json"
        touch "$out"
      '';

  # r[verify linux_ebpf_observability.boundary]
  linux-ebpf-observation-boundary =
    pkgs.runCommand "molten-linux-ebpf-observation-boundary"
      {
        nativeBuildInputs = [
          pkgs.ast-grep
          pkgs.nushell
        ];
        src = sourceForConfigChecks;
      }
      ''
        set -euo pipefail
        nu "$src/tools/ast-grep/runtime-authority/check-linux-ebpf-observation.nu" "$src"
        touch "$out"
      '';

  # Feature-independent guard: the fabricated Octet gate receipt may only be referenced by
  # its definition and test files. The planted tree proves the guard fires on a non-test caller.
  test-fixture-callers =
    pkgs.runCommand "molten-test-fixture-callers"
      {
        src = sourceForConfigChecks;
      }
      ''
        set -euo pipefail
        guard="$src/scripts/check-test-fixture-callers.sh"
        bash "$guard" "$src"
        planted="$TMPDIR/planted"
        mkdir -p "$planted/crates/molten-octet/src/parts/gate/p002" "$planted/src/rewrites" "$planted/tests"
        cp "$src/crates/molten-octet/src/parts/gate/p002/body.rs" "$planted/crates/molten-octet/src/parts/gate/p002/body.rs"
        printf '%s\n' 'fn t() { molten::quality::synthetic_clean_octet_gate_receipt_for_tests(); }' \
          > "$planted/tests/allowed.rs"
        bash "$guard" "$planted"
        printf '%s\n' 'fn planted() { crate::quality::synthetic_clean_octet_gate_receipt_for_tests(); }' \
          > "$planted/src/rewrites/planted.rs"
        if bash "$guard" "$planted"; then
          echo "test-fixture caller guard missed a planted non-test caller" >&2
          exit 1
        fi
        touch "$out"
      '';

  # r[verify molten.consensus.fast_path_acceleration.production_admission]
  # The experimental loopback harness selection (operator decision D1) compiles only under
  # molten-fastpath-core's `test-fixtures`. The molten-fastpath-core that packages.molten links
  # must lack the feature and the selection's variant name and ledger label in its built rlib.
  # The copy linked by the root test binaries is the negative control: it must carry both, and
  # an always-compiled sibling selection must appear in both rlibs, so the probe is not vacuous.
  fastpath-loopback-release-guard =
    let
      fastpathCoreLinkedBy =
        drv:
        let
          linked = builtins.filter (
            dependency: dependency.crateName == "molten-fastpath-core"
          ) drv.dependencies;
        in
        assert pkgs.lib.assertMsg (
          builtins.length linked == 1
        ) "${drv.name} must link exactly one molten-fastpath-core";
        builtins.head linked;
      releaseCore = fastpathCoreLinkedBy moltenPkg;
      fixturesCore = fastpathCoreLinkedBy moltenTestBinaries;
    in
    pkgs.runCommand "molten-fastpath-loopback-release-guard"
      {
        releaseFeatures = pkgs.lib.concatStringsSep "," releaseCore.crateFeatures;
        fixturesFeatures = pkgs.lib.concatStringsSep "," fixturesCore.crateFeatures;
        releaseLibrary = releaseCore.lib;
        fixturesLibrary = fixturesCore.lib;
      }
      ''
        set -euo pipefail
        case ",$releaseFeatures," in
          *,test-fixtures,*)
            echo "packages.molten links molten-fastpath-core with test-fixtures" >&2
            exit 1
            ;;
        esac
        case ",$fixturesFeatures," in
          *,test-fixtures,*) ;;
          *)
            echo "root tests link molten-fastpath-core without test-fixtures; the negative control is gone" >&2
            exit 1
            ;;
        esac
        rlib_in() {
          local rlibs=("$1"/lib/libmolten_fastpath_core-*.rlib)
          if [ "''${#rlibs[@]}" -ne 1 ] || [ ! -f "''${rlibs[0]}" ]; then
            echo "expected exactly one molten-fastpath-core rlib in $1" >&2
            exit 1
          fi
          printf '%s\n' "''${rlibs[0]}"
        }
        release_rlib=$(rlib_in "$releaseLibrary")
        fixtures_rlib=$(rlib_in "$fixturesLibrary")
        # Variant name (crate metadata) and canonical ledger label (code): gated marker, then the
        # always-compiled sibling selection that proves the same channel is readable.
        for pair in ExperimentalLoopbackHarness:DeterministicSimulation \
          experimental-loopback-harness:deterministic-simulation; do
          gated="''${pair%%:*}"
          sibling="''${pair#*:}"
          for rlib in "$release_rlib" "$fixtures_rlib"; do
            if ! grep -aqF "$sibling" "$rlib"; then
              echo "probe cannot read $sibling from $rlib; the release check would be vacuous" >&2
              exit 1
            fi
          done
          if grep -aqF "$gated" "$release_rlib"; then
            echo "packages.molten's molten-fastpath-core rlib contains $gated" >&2
            exit 1
          fi
          if ! grep -aqF "$gated" "$fixtures_rlib"; then
            echo "negative control: the root-test molten-fastpath-core rlib lacks $gated" >&2
            exit 1
          fi
        done
        touch "$out"
      '';

  node-state-authority =
    pkgs.runCommand "molten-node-state-authority"
      {
        nativeBuildInputs = [ pkgs.ast-grep ];
        src = sourceForConfigChecks;
      }
      ''
        set -euo pipefail
        cd "$src"
        ambient_rule=tools/ast-grep/runtime-authority/rules/node-state-ambient-filesystem-call.yml
        reacquisition_rule=tools/ast-grep/runtime-authority/rules/node-state-root-reacquisition.yml
        positive=tools/ast-grep/runtime-authority/fixtures/positive/node_state_ambient_authority.rs
        if ast-grep scan --rule "$ambient_rule" --json=compact "$positive" > "$TMPDIR/ambient-positive.json"; then
          echo "blocking node-state ambient fixture unexpectedly produced no findings" >&2
          exit 1
        fi
        if ast-grep scan --rule "$reacquisition_rule" --json=compact "$positive" > "$TMPDIR/reacquisition-positive.json"; then
          echo "blocking node-state reacquisition fixture unexpectedly produced no findings" >&2
          exit 1
        fi
        ast-grep scan --rule "$ambient_rule" --json=compact \
          tools/ast-grep/runtime-authority/fixtures/negative/node_state_capability_shell.rs \
          > "$TMPDIR/ambient-negative.json"
        ast-grep scan --rule "$reacquisition_rule" --json=compact \
          tools/ast-grep/runtime-authority/fixtures/negative/node_state_carried_authority.rs \
          > "$TMPDIR/reacquisition-negative.json"
        ast-grep scan --rule "$ambient_rule" --json=compact \
          src/node/daemon.rs \
          src/node/daemon \
          src/node/ingress \
          src/node/parts/identity/p001/body.rs \
          src/node/parts/identity/p004/body.rs \
          src/job/dag/admission/gatekeeping.rs \
          src/job/dag/execution/launches.rs \
          src/job/dag/execution/targeting.rs \
          src/job/dag/runner/caching.rs \
          src/job/dag/runner/emit.rs \
          src/job/dag/runner/ingest.rs \
          src/job/dag/runner/operators.rs \
          crates/molten-job-dag-core/src \
          > "$TMPDIR/ambient-converted.json"
        ast-grep scan --rule "$reacquisition_rule" --json=compact \
          src/node/daemon \
          src/node/ingress \
          src/node/parts/identity/p001/body.rs \
          src/node/parts/identity/p004/body.rs \
          src/job/dag/admission/gatekeeping.rs \
          src/job/dag/execution/launches.rs \
          src/job/dag/execution/targeting.rs \
          src/job/dag/runner/caching.rs \
          src/job/dag/runner/emit.rs \
          src/job/dag/runner/ingest.rs \
          src/job/dag/runner/operators.rs \
          crates/molten-job-dag-core/src \
          > "$TMPDIR/reacquisition-converted.json"
        touch "$out"
      '';

  materialization-authority =
    pkgs.runCommand "molten-materialization-authority"
      {
        nativeBuildInputs = [ pkgs.ast-grep ];
        src = sourceForConfigChecks;
      }
      ''
        set -euo pipefail
        cd "$src"
        rule=tools/ast-grep/runtime-authority/rules/materialization-ambient-output.yml
        positive=tools/ast-grep/runtime-authority/fixtures/positive/materialization_ambient_output.rs
        if ast-grep scan --rule "$rule" --json=compact "$positive" > "$TMPDIR/positive.json"; then
          echo "blocking materialization fixture unexpectedly produced no findings" >&2
          exit 1
        fi
        ast-grep scan --rule "$rule" --json=compact \
          tools/ast-grep/runtime-authority/fixtures/negative/materialization_capability_shell.rs \
          > "$TMPDIR/negative.json"
        ast-grep scan --rule "$rule" --json=compact \
          crates/molten-cli/src/cli/runtime/repro/bundle.rs \
          crates/molten-cli/src/cli/runtime/repro/bundle/unpack.rs \
          src/retention/parcel \
          src/retention/rehearsal.rs \
          crates/molten-cli/src/cli/ops/dogfood/archive.rs \
          crates/molten-cli/src/cli/ops/dogfood/io.rs \
          src/operator/parts/dogfood/p008/body.rs \
          src/operator/parts/dogfood/p021/body.rs \
          > "$TMPDIR/converted.json"
        touch "$out"
      '';

  # r[impl molten.modularity.fabric_boundary.enforcement.adapter_trait]
  # r[impl molten.modularity.fabric_boundary.enforcement.raw_error]
  # r[impl molten.modularity.fabric_boundary.enforcement.construction]
  # r[verify molten.modularity.fabric_boundary.core]
  fabric-port-boundaries =
    pkgs.runCommand "molten-fabric-port-boundaries"
      {
        nativeBuildInputs = [ pkgs.ripgrep ];
        src = sourceForConfigChecks;
      }
      ''
        set -euo pipefail
        cd "$src"
        adapters=(
          crates/molten-fabric-membership/src/adapters.rs
          crates/molten-fabric-time/src/adapters.rs
          crates/molten-fabric-time/src/parts/adapters
          crates/molten-fabric-transport/src/adapters.rs
          crates/molten-fabric-transport/src/parts/adapters
          crates/molten-fabric-durability/src/adapters.rs
          crates/molten-fabric-durability/src/parts/adapters
        )
        ports=(
          crates/molten-fabric-membership/src/ports.rs
          crates/molten-fabric-time/src/ports.rs
          crates/molten-fabric-transport/src/ports.rs
          crates/molten-fabric-durability/src/ports.rs
        )

        if rg -n 'pub trait ' "''${adapters[@]}"; then
          echo "maintained adapter module owns an application port" >&2
          exit 1
        fi
        if rg -n 'Result<[^>]*, *String>' "''${ports[@]}"; then
          echo "maintained fabric port returns a raw string failure" >&2
          exit 1
        fi
        if rg -n --glob '!**/tests.rs' --glob '!**/*_tests.rs' --glob '!**/tests/**' 'std::fs::|std::env::|std::process::|SystemTime::now|Instant::now|std::thread::sleep|iroh::Endpoint|redb::Database' crates/molten-core/src; then
          echo "pure fabric core contains a host effect" >&2
          exit 1
        fi
        if rg -n --glob '!**/tests.rs' --glob '!**/*_tests.rs' --glob '!**/tests/**' 'LiveClockAdapter::new|OperatingSystemEntropySource::default|IrohTransportAdapter::new|RedbDurableStateAdapter::' crates/molten-core/src; then
          echo "pure fabric core constructs a concrete adapter" >&2
          exit 1
        fi
        touch "$out"
      '';

  # r[verify molten.onixpkgs_kache.contract]
  kache-nix-rust-wrapper-contract =
    let
      missingCacheDiagnostic = "cache directory is not writable";
      fakeKache = pkgs.writeShellApplication {
        name = "kache";
        text = ''
          if [ -n "''${KACHE_NIX_TRACE:-}" ]; then
            {
              printf 'fake_kache_invoked=true\n'
              printf 'argv=%s\n' "$*"
              printf 'KACHE_KEY_SALT=%s\n' "''${KACHE_KEY_SALT:-}"
              printf 'KACHE_CACHE_DIR=%s\n' "''${KACHE_CACHE_DIR:-}"
            } >> "$KACHE_NIX_TRACE"
          fi
          exec "$@"
        '';
      };
      checkedKacheLib = onixpkgs.lib.kacheNixRust {
        lib = pkgs.lib;
        inherit pkgs;
        kachePackage = fakeKache;
      };
      checkedWrappedRust = checkedKacheLib.mkWrappedRustPackage {
        name = "molten-checked-kache-rust";
        rust = rustToolchain;
        cacheDir = kacheCacheDir;
        keySalt = kacheKeySalt;
      };
      disabledRust = mkUnit2nixRust { enableKache = false; };
    in
    pkgs.runCommand "molten-kache-nix-rust-wrapper-contract" { } ''
      set -eu

      if [ ${pkgs.lib.escapeShellArg (toString disabledRust)} != ${pkgs.lib.escapeShellArg (toString rustToolchain)} ]; then
        echo "negative: disabled unit2nix path must use the unwrapped Rust toolchain" >&2
        exit 1
      fi
      if [ ${pkgs.lib.escapeShellArg (toString checkedWrappedRust)} = ${pkgs.lib.escapeShellArg (toString rustToolchain)} ]; then
        echo "positive: enabled unit2nix path must use a wrapped Rust toolchain" >&2
        exit 1
      fi

      wrapper=${checkedWrappedRust}/bin/rustc
      cache_dir="$PWD/cache"
      trace="$PWD/kache.trace"

      KACHE_NIX_DISABLED=1 KACHE_NIX_TRACE="$PWD/disabled.trace" "$wrapper" -vV > "$PWD/disabled-rustc-version.txt"
      if [ -s "$PWD/disabled.trace" ]; then
        echo "negative: disabled mode should not invoke kache" >&2
        exit 1
      fi

      if KACHE_NIX_CACHE_DIR="$PWD/missing-cache" "$wrapper" -vV > "$PWD/missing-cache.stdout" 2> "$PWD/missing-cache.stderr"; then
        echo "negative: missing cache directory unexpectedly succeeded" >&2
        exit 1
      fi
      if ! ${pkgs.gnugrep}/bin/grep -Fq ${pkgs.lib.escapeShellArg missingCacheDiagnostic} "$PWD/missing-cache.stderr"; then
        echo "negative: missing cache directory did not produce the expected diagnostic" >&2
        cat "$PWD/missing-cache.stderr" >&2
        exit 1
      fi

      mkdir -p "$cache_dir"
      KACHE_NIX_CACHE_DIR="$cache_dir" KACHE_NIX_TRACE="$trace" "$wrapper" -vV > "$PWD/wrapped-rustc-version.txt"
      if ! ${pkgs.gnugrep}/bin/grep -Fq 'fake_kache_invoked=true' "$trace"; then
        echo "positive: wrapper did not invoke kache" >&2
        cat "$trace" >&2
        exit 1
      fi
      if ! ${pkgs.gnugrep}/bin/grep -Fq "KACHE_CACHE_DIR=$cache_dir" "$trace"; then
        echo "positive: wrapper did not export the runtime cache directory" >&2
        cat "$trace" >&2
        exit 1
      fi
      if ! ${pkgs.gnugrep}/bin/grep -Fq 'operator=${kacheKeySalt}' "$trace"; then
        echo "positive: wrapper did not include the operator key salt" >&2
        cat "$trace" >&2
        exit 1
      fi
      if ! [ -x ${checkedWrappedRust}/bin/rustdoc ]; then
        echo "positive: wrapped rust package must preserve rustdoc compatibility" >&2
        exit 1
      fi
      if ${pkgs.gnugrep}/bin/grep -R -Fq '/home/<user>/.cache/kache' ${checkedWrappedRust}; then
        echo "negative: wrapper must not reference the user-level kache cache" >&2
        exit 1
      fi
      if ${pkgs.gnugrep}/bin/grep -R -Fq '/home/<user>/.cargo/config.toml' ${checkedWrappedRust}; then
        echo "negative: wrapper must not read user-level Cargo config" >&2
        exit 1
      fi

      touch "$out"
    '';

  dogfood-local-node =
    pkgs.runCommand "molten-dogfood-local-node"
      {
        nativeBuildInputs = [
          moltenPkg
          pkgs.gnugrep
          octet-toolchain.inputs.cairn.packages.${system}.cairn
        ];
        src = sourceForConfigChecks;
        nextestCheck = nextest;
        # Real Octet strict-ci gate receipt produced over this same source by the pinned cohort.
        octetGateReceipt = "${startupSourceBinding}/gate-receipt.preserves";
        # The object corpus that gate receipt binds; release-promote re-reads its sources.
        octetObjectCorpus = "${startupSourceBinding}/primary/object-corpus-receipt.json";
        cairnPolicy = "${octet-toolchain.inputs.cairn}/cairn-policy/generated/cairn-policy.json";
      }
      ''
        set -euo pipefail
        export HOME="$TMPDIR/home"
        mkdir -p "$HOME"
        cp -R $src source
        chmod -R u+w source
        cd source
        molten dogfood local-node \
          --state-root "$TMPDIR/dogfood-state" \
          --out dogfood-report.preserves \
          --release-gate-out release-gate.preserves \
          --replay-verify-out replay-verify.preserves \
          --replay-index-out replay-evidence-index.preserves \
          > dogfood-summary.txt
        # Canonical receipt readback gates the run; the rendered summary is non-normative.
        molten dogfood verify-decision dogfood-report.preserves
        molten dogfood verify-decision release-gate.preserves
        molten dogfood verify-decision replay-verify.preserves
        mkdir -p "$out"
        cp dogfood-summary.txt dogfood-report.preserves release-gate.preserves replay-verify.preserves replay-evidence-index.preserves "$out"/
        printf '%s\n' "$nextestCheck" > "$out/after-nextest.txt"
        molten dogfood nix-release-export \
          --output-path "$out" \
          --out "$out/nix-dogfood-evidence.preserves"
        molten dogfood nix-release-verify \
          --output-path "$out" \
          --evidence "$out/nix-dogfood-evidence.preserves" \
          --receipt-out "$out/nix-dogfood-verify.preserves" \
          | tee "$out/nix-dogfood-verify.txt"
        molten dogfood verify-decision "$out/nix-dogfood-verify.preserves"
        molten dogfood release-bundle-export \
          --output-path "$out" \
          --out "$out/release-evidence-bundle.preserves"
        mkdir -p "$out/signed-keyring"
        molten receipts key import \
          --ledger "$out/signed-keyring" \
          --key-id local-release-key-v1 \
          --signer local-release-signer \
          --trust-root local-release-trust-root \
          --key local-release-key \
          > "$out/signed-keyring-import.txt"
        molten receipts sign "$out/dogfood-report.preserves" \
          --out "$out/dogfood-report.signed.preserves" \
          --signer local-release-signer \
          --purpose release-evidence \
          --trust-root local-release-trust-root \
          --key local-release-key
        molten receipts sign "$out/release-gate.preserves" \
          --out "$out/release-gate.signed.preserves" \
          --signer local-release-signer \
          --purpose release-evidence \
          --trust-root local-release-trust-root \
          --key local-release-key
        molten receipts sign "$out/replay-verify.preserves" \
          --out "$out/replay-verify.signed.preserves" \
          --signer local-release-signer \
          --purpose release-evidence \
          --trust-root local-release-trust-root \
          --key local-release-key
        molten receipts sign "$out/replay-evidence-index.preserves" \
          --out "$out/replay-evidence-index.signed.preserves" \
          --signer local-release-signer \
          --purpose release-evidence \
          --trust-root local-release-trust-root \
          --key local-release-key
        molten receipts sign "$out/nix-dogfood-evidence.preserves" \
          --out "$out/nix-dogfood-evidence.signed.preserves" \
          --signer local-release-signer \
          --purpose release-evidence \
          --trust-root local-release-trust-root \
          --key local-release-key
        molten receipts sign "$out/nix-dogfood-verify.preserves" \
          --out "$out/nix-dogfood-verify.signed.preserves" \
          --signer local-release-signer \
          --purpose release-evidence \
          --trust-root local-release-trust-root \
          --key local-release-key
        molten dogfood release-bundle-verify \
          --output-path "$out" \
          --bundle "$out/release-evidence-bundle.preserves" \
          --receipt-out "$out/release-evidence-bundle-verify.preserves" \
          --require-signed-members \
          --signed-purpose release-evidence \
          --signed-trust-root local-release-trust-root \
          --signed-key-ledger "$out/signed-keyring" \
          --signed-key-id local-release-key-v1 \
          --signed-signer local-release-signer \
          --signed-member "$out/dogfood-report.signed.preserves" \
          --signed-member "$out/release-gate.signed.preserves" \
          --signed-member "$out/replay-verify.signed.preserves" \
          --signed-member "$out/replay-evidence-index.signed.preserves" \
          --signed-member "$out/nix-dogfood-evidence.signed.preserves" \
          --signed-member "$out/nix-dogfood-verify.signed.preserves" \
          | tee "$out/release-evidence-bundle-verify.txt"
        molten dogfood verify-decision "$out/release-evidence-bundle-verify.preserves"
        # Strict Cairn validation of this candidate tree, bound to every validated document.
        molten dogfood cairn-validate --cairn "$(command -v cairn)" --policy "$cairnPolicy" \
          --out "$out/cairn-validation.preserves"
        printf '%s' octet:external-clean-gate-required > "$TMPDIR/octet-placeholder"
        printf '%s' cairn:external-strict-validate-required > "$TMPDIR/cairn-placeholder"
        molten dogfood release-promote \
          --output-path "$out" \
          --bundle-verify "$out/release-evidence-bundle-verify.preserves" \
          --receipt-out "$TMPDIR/placeholder-promotion.preserves" \
          --signed-key-ledger "$out/signed-keyring" \
          --signed-key-id local-release-key-v1 \
          --signed-trust-root local-release-trust-root \
          --signed-signer local-release-signer \
          --source-evidence "flake-source:$src" \
          --octet-gate-receipt "$TMPDIR/octet-placeholder" \
          --octet-object-corpus "$octetObjectCorpus" \
          --cairn-validation-receipt "$TMPDIR/cairn-placeholder"
        molten dogfood verify-decision --expect deny "$TMPDIR/placeholder-promotion.preserves"
        # The same receipts must not promote a candidate whose source or specs changed.
        for stale in src/main.rs .cairn/specs/evidence-gates/spec.md; do
          stale_root="$TMPDIR/stale-$(basename "$stale")"
          cp -R . "$stale_root"
          chmod -R u+w "$stale_root"
          printf '\n// changed after the gate and strict validation\n' >> "$stale_root/$stale"
          (cd "$stale_root" && molten dogfood release-promote \
            --output-path "$out" \
            --bundle-verify "$out/release-evidence-bundle-verify.preserves" \
            --receipt-out "$TMPDIR/stale-promotion.preserves" \
            --signed-key-ledger "$out/signed-keyring" \
            --signed-key-id local-release-key-v1 \
            --signed-trust-root local-release-trust-root \
            --signed-signer local-release-signer \
            --source-evidence "flake-source:$src" \
            --octet-gate-receipt "$octetGateReceipt" \
            --octet-object-corpus "$octetObjectCorpus" \
            --cairn-validation-receipt "$out/cairn-validation.preserves")
          molten dogfood verify-decision --expect deny "$TMPDIR/stale-promotion.preserves"
          rm -rf "$stale_root"
        done
        molten dogfood release-promote \
          --output-path "$out" \
          --bundle-verify "$out/release-evidence-bundle-verify.preserves" \
          --receipt-out "$out/release-promotion-gate.preserves" \
          --signed-key-ledger "$out/signed-keyring" \
          --signed-key-id local-release-key-v1 \
          --signed-trust-root local-release-trust-root \
          --signed-signer local-release-signer \
          --source-evidence "flake-source:$src" \
          --octet-gate-receipt "$octetGateReceipt" \
          --octet-object-corpus "$octetObjectCorpus" \
          --cairn-validation-receipt "$out/cairn-validation.preserves" \
          | tee "$out/release-promotion-gate.txt"
        molten dogfood verify-decision "$out/release-promotion-gate.preserves"
        molten receipts sign "$out/release-promotion-gate.preserves" \
          --out "$out/release-promotion-gate.signed.preserves" \
          --signer local-release-signer \
          --purpose release-promotion \
          --trust-root local-release-trust-root \
          --key local-release-key
        promotion_ref=$(sed -n 's/.* receipt=\([^ ]*\).*/\1/p' "$out/release-promotion-gate.txt")
        test -n "$promotion_ref"
        molten receipts verify-signed "$out/release-promotion-gate.signed.preserves" \
          --purpose release-promotion \
          --trust-root local-release-trust-root \
          --key-ledger "$out/signed-keyring" \
          --key-id local-release-key-v1 \
          --signer local-release-signer \
          --subject-ref "$promotion_ref" \
          | tee "$out/release-promotion-gate-signed-verify.txt"
        # verify-signed exits non-zero unless the signed envelope verifies for this subject.
        molten dogfood release-promotion-summary \
          --output-path "$out" \
          --out "$out/release-promotion-summary.preserves" \
          --signed-key-ledger "$out/signed-keyring" \
          --signed-key-id local-release-key-v1 \
          --signed-trust-root local-release-trust-root \
          --signed-signer local-release-signer \
          | tee "$out/release-promotion-summary.txt"
        molten dogfood verify-decision "$out/release-promotion-summary.preserves"
        molten dogfood release-export \
          --output-path "$out" \
          --out "$out/release-evidence.tar.zst" \
          --manifest-out "$out/release-export-manifest.preserves" \
          | tee "$out/release-export.txt"
        molten dogfood release-export-verify \
          --bundle "$out/release-evidence.tar.zst" \
          --receipt-out "$out/release-export-verify.preserves" \
          | tee "$out/release-export-verify.txt"
        molten dogfood verify-decision "$out/release-export-verify.preserves"
      '';

  dependency-audit-scanner-fixture = dependencyAudit.fixtureCheck;

  consensus-fastpath-quint = fastpathQuint.mkConformanceCheck {
    src = sourceForConfigChecks;
    normalTests = moltenTestBinaries;
    mutantTests = fastpathMutantTests;
    inherit rustLibDir;
  };

  world-state-oracle-source =
    assert doltliteSourceAdmitted;
    pkgs.runCommand "molten-world-state-oracle-source"
      {
        nativeBuildInputs = [
          pkgs.b3sum
          pkgs.coreutils
          pkgs.diffutils
          pkgs.ripgrep
        ];
        src = sourceForConfigChecks;
      }
      ''
        set -euo pipefail
        source_root=${doltlite-src}
        package_root=${doltliteOracle}
        cd "$src"
        test "$(b3sum "$source_root/APACHE_LICENSE" | cut -d ' ' -f 1)" = \
          a24e4e2958e399474e4b0913dde32c6be84630b6dcf153af7eae29779399eb2f
        test "$(b3sum "$source_root/LICENSE.md" | cut -d ' ' -f 1)" = \
          4f91d1a7d7b99eefb5c81ddb148446616d8260fc0c8113999cf2a48d3589267c
        test "$(b3sum "$source_root/test/sqlite_compatibility_contract.tsv" | cut -d ' ' -f 1)" = \
          82d470f924e39e4e6eed5ce48095bcb30e682b15e076476a1caf847dac9ab664
        test "$(b3sum "$source_root/test/concurrency_contract.tsv" | cut -d ' ' -f 1)" = \
          9efcaf8c67d3b1d6c1e9eac578810bfd266bb2fb920344230299db143d6afcc8
        test "$(b3sum "$source_root/test/storage_format_contract.tsv" | cut -d ' ' -f 1)" = \
          9a24814b1023720459092e2fc0126c09ad6af221b6ec876948d0c67c2bcb5452
        test "$(b3sum "$package_root/bin/doltlite" | cut -d ' ' -f 1)" = \
          019983d04bbbd689aec0faac418f99fa49f2f61e888bed8d9e0f34cfc8b3e08b
        test "$(b3sum crates/molten-world-ops/src/world_state_oracle/process.rs | cut -d ' ' -f 1)" = \
          a4b36a1a46cff61a2c4efb5fa4bbd26778467d65b9cc511197470607ac3e393a
        rg -Fq 'pin_commit_rejected' "$source_root/test/concurrent_commit_test.c"
        rg -Fq 'mp_conflict_detected' "$source_root/test/multi_process_test.c"
        rg -Fq 'reader_iter_saw_all_rows' "$source_root/test/multi_process_gc_test.c"
        rg -Fq 'attached tag readonly' "$source_root/test/detached_head_test.c"
        rg -Fq 'tampered_wal_offset_detected' "$source_root/test/corruption_test.c"
        rg -Fq 'bad_version_detected' "$source_root/test/corruption_test.c"
        rg -Fq 'trunc_before_email_len' "$source_root/test/commit_deserialize_test.c"
        rg -Fq 'fresh-db image deserializes' "$source_root/test/serialize_pending_test.c"
        rg -Fq 'reopen_bytes_match' "$source_root/test/catalog_serialize_determinism_test.c"
        rg -Fq 'skew_version_13_notadb' "$source_root/test/storage_format_contract_test.sh"
        cmp "$source_root/APACHE_LICENSE" \
          "$package_root/share/molten-doltlite-oracle/APACHE_LICENSE"
        cmp "$source_root/LICENSE.md" \
          "$package_root/share/molten-doltlite-oracle/LICENSE.md"
        for contract in \
          sqlite_compatibility_contract.tsv \
          concurrency_contract.tsv \
          storage_format_contract.tsv
        do
          cmp "$source_root/test/$contract" \
            "$package_root/share/molten-doltlite-oracle/contracts/$contract"
        done
        for harness in \
          detached_head_test \
          concurrent_commit_test \
          vc_concurrency_test \
          multi_process_test \
          multi_process_gc_test \
          gc_tip_survival_test \
          corruption_test \
          commit_deserialize_test \
          catalog_serialize_determinism_test \
          serialize_pending_test
        do
          test -x "$package_root/libexec/molten-doltlite-oracle/$harness"
        done
        rg -Fq 'DOLTLITE_ENABLE_REMOTES=0' flake.nix
        rg -Fq 'DOLTLITE_VEC1=0' flake.nix
        rg -Fq '#[cfg(feature = "doltlite-oracle")]' src/lib.rs
        rg -Fq 'pub trait SemanticStateOracle' crates/molten-world-ops/src/world_state_oracle/ports.rs
        if rg -n 'std::fs|std::path|PathBuf|sqlite3|bounded_exec|CommandSpec' \
          crates/molten-core/src/world_state_oracle; then
          echo "effect or vendor type leaked into the oracle core" >&2
          exit 1
        fi
        touch "$out"
      '';

  world-state-oracle-format-contract =
    pkgs.runCommand "molten-world-state-oracle-format-contract"
      {
        nativeBuildInputs = [
          pkgs.bash
          pkgs.coreutils
          pkgs.gnugrep
          pkgs.gnused
          pkgs.perl
          pkgs.python3
        ];
      }
      ''
        set -euo pipefail
        cp -R ${doltlite-src} "$TMPDIR/doltlite-source"
        chmod -R u+w "$TMPDIR/doltlite-source"
        bash "$TMPDIR/doltlite-source/test/storage_format_contract_test.sh" \
          ${doltliteOracle}/bin/doltlite
        touch "$out"
      '';

  world-state-oracle-upstream-harnesses =
    pkgs.runCommand "molten-world-state-oracle-upstream-harnesses" { }
      ''
        set -euo pipefail
        harness_root=${doltliteOracle}/libexec/molten-doltlite-oracle
        for harness in \
          detached_head_test \
          concurrent_commit_test \
          vc_concurrency_test \
          multi_process_test \
          multi_process_gc_test \
          gc_tip_survival_test \
          corruption_test \
          commit_deserialize_test \
          catalog_serialize_determinism_test \
          serialize_pending_test
        do
          "$harness_root/$harness"
        done
        touch "$out"
      '';
}
// import ../consensus-fastpath-model.nix {
  inherit pkgs;
  src = sourceForConfigChecks;
}
// import ../consensus-production-admission.nix {
  inherit pkgs startupBindingSource;
  src = sourceForConfigChecks;
}
// import ../production-raft-model.nix { inherit pkgs; }
