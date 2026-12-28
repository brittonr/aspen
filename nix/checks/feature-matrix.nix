# Optional feature matrix, CI coverage audit, and x86_64-linux specialized test rails.
{
  pkgs,
  system,
  rustLibDir,
  sourceForConfigChecks,
  moltenTestBinaries,
  featureMatrix,
  fluxProfilerCli,
  chaosControlGuest,
  tpm2SealedIdentity,
}:
{
  # r[impl molten.testing.feature_and_ignore_ci_accounting]
  # r[impl molten.project.safety_suppression_ratchet]
  # Reviewed `#[ignore]` inventory and Hegel-property presence over the source, with the
  # audit script's own positive and negative tests.
  ci-coverage-audit =
    pkgs.runCommand "molten-ci-coverage-audit"
      {
        nativeBuildInputs = [
          pkgs.python3
          pkgs.ast-grep
          pkgs.git
        ];
        src = sourceForConfigChecks;
      }
      ''
        set -euo pipefail
        cd "$src"
        python3 scripts/test_ci_coverage.py
        python3 scripts/ci-coverage.py ignored-tests
        python3 scripts/ci-coverage.py hegel-coverage
        python3 scripts/ci-coverage.py nextest-scope
        python3 scripts/ci-coverage.py release-overflow
        python3 scripts/ci-coverage.py forbidden-suppressions
        python3 scripts/ci-coverage.py forbid-unsafe
        python3 scripts/test_safety_suppressions.py
        python3 scripts/safety-suppressions.py --source-snapshot
        touch "$out"
      '';

  feature-matrix = featureMatrix;
}
// pkgs.lib.optionalAttrs (system == "x86_64-linux") {
  dev-function-profiling = fluxProfilerCli;
  chaoscontrol-guest-closure = chaosControlGuest.check;
  tpm2-sealed-identity = tpm2SealedIdentity;
  # r[impl molten.testing.feature_and_ignore_ci_accounting]
  # Same-host rail for the ignored captured-Nickel job tests: pinned Nickel and util-linux prlimit.
  # Its libtest output must show every inventory test assigned to this rail passed.
  job-captured-nickel =
    pkgs.runCommand "molten-job-captured-nickel"
      {
        nativeBuildInputs = [
          pkgs.gnugrep
          pkgs.python3
        ];
        src = sourceForConfigChecks;
        testBinaries = moltenTestBinaries;
        MOLTEN_GRAPH_NICKEL = "${pkgs.nickel}/bin/nickel";
        MOLTEN_GRAPH_PRLIMIT = "${pkgs.util-linux}/bin/prlimit";
      }
      ''
        set -euo pipefail
        export LD_LIBRARY_PATH=${pkgs.lib.escapeShellArg rustLibDir}
        mkdir -p "$out"
        selected=0
        for binary in "$testBinaries"/tests/*; do
          test -f "$binary" && test -x "$binary" || continue
          "$binary" --list --ignored captured_nickel_live_ 2>/dev/null \
            | sed -n 's/: test$//p' > "$TMPDIR/list" || continue
          count=$(wc -l < "$TMPDIR/list")
          [ "$count" -gt 0 ] || continue
          selected=$((selected + count))
          "$binary" --ignored --test-threads 1 captured_nickel_live_ | tee -a "$out/run.txt"
        done
        test "$selected" -eq 4
        grep -Eq '^test result: ok\. 4 passed' "$out/run.txt"
        python3 "$src/scripts/ci-coverage.py" --root "$src" \
          ignored-rail-evidence --rail nix:job-captured-nickel --log "$out/run.txt"
      '';
}
