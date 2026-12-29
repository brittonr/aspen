import { spawnSync } from "node:child_process";
import { copyFileSync, mkdirSync, mkdtempSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";
import { parseTlc, requireCheckerCapture } from "../tla-ts/campaign.mjs";

// TLC campaign for Aspen's dynamic single-server (§4.1) Raft model
// (live-raft-dynamic-v1) and its 4 mandatory counterexample mutants.
// Every positive baseline must exhaust its bounded state graph with 0 errors
// and 0 queued states; every mutant must fail with its expected safety
// invariant and a causal multi-state trace.
// r[verify molten.consensus.dynamic_membership_and_multiraft]
const DYNAMIC_RAFT = "AspenRaftDynamic.tla";
export const DYNAMIC_RUNS = Object.freeze([
  { label: "dynamic-prevote-baseline", model: DYNAMIC_RAFT, config: "AspenRaftDynamic.cfg", expected: null },
  { label: "dynamic-promote-snapshot-baseline", model: DYNAMIC_RAFT, config: "AspenRaftDynamicPromote.cfg", expected: null },
  { label: "dynamic-four-voter-baseline", model: DYNAMIC_RAFT, config: "AspenRaftDynamicFourVoters.cfg", expected: null },
  { label: "dynamic-disk-loss-baseline", model: DYNAMIC_RAFT, config: "AspenRaftDynamicDiskLoss.cfg", expected: null },
  {
    label: "mutant-1-premature-reconfig",
    model: "AspenRaftDynamicMutant1PrematureReconfig.tla",
    config: "AspenRaftDynamicMutant1PrematureReconfig.cfg",
    expected: "LeaderCompleteness",
    parallel: true,
  },
  {
    label: "mutant-2-stale-quorum-credit",
    model: "AspenRaftDynamicMutant2StaleQuorumCredit.tla",
    config: "AspenRaftDynamicMutant2StaleQuorumCredit.cfg",
    expected: "ConfigBoundQuorumSafety",
  },
  {
    label: "mutant-3-subset-floor-without-proof",
    model: "AspenRaftDynamicMutant3SubsetFloor.tla",
    config: "AspenRaftDynamicMutant3SubsetFloor.cfg",
    expected: "ElectionSafety",
  },
  {
    label: "mutant-4-equal-term-no-fence-commit",
    model: "AspenRaftDynamicMutant4EqualTermFence.tla",
    config: "AspenRaftDynamicMutant4EqualTermFence.cfg",
    expected: "ElectionSafety",
  },
]);
export const RUN_TIMEOUT_MS = 2_400_000;

function requireThat(condition, message) {
  if (!condition) throw new Error(message);
}

export function validateDynamicRun(summary, expected) {
  requireThat(Number.isSafeInteger(summary.distinctStates) && summary.distinctStates > 0,
    `${summary.tool}: missing distinct-state count`);
  if (expected === null) {
    requireThat(summary.status === "success", `baseline: expected success, got ${summary.status}`);
    requireThat(summary.queuedStates === 0, "baseline: search incomplete");
    return { exhaustive: true };
  }
  requireThat(summary.status === "invariant-violation", `mutant: expected invariant-violation, got ${summary.status}`);
  requireThat(summary.violation?.name === expected,
    `mutant: expected ${expected}, got ${summary.violation?.name ?? "no violation"}`);
  requireThat(summary.violation.traceLength > 1, "mutant: missing causal counterexample");
  return { exhaustive: false };
}

export function runDynamicCampaign(outputDirectory, workers, tlcExecutable = "tlc") {
  const modelDirectory = dirname(fileURLToPath(import.meta.url));
  const output = resolve(outputDirectory);
  mkdirSync(output);
  const started = performance.now();
  const report = {
    schema: "molten.dynamic-raft-model-campaign.v1",
    evidenceKind: "finite-model-only",
    claimScope: "Bounded TLC checking of the live-raft-dynamic-v1 design model; not a proof of Aspen's Rust implementation.",
    status: "failed",
    checker: "TLC 2.19 / TLA+ 1.7.4",
    runs: [],
  };
  const save = () => {
    report.elapsedMs = performance.now() - started;
    writeFileSync(join(output, "campaign.json"), `${JSON.stringify(report, null, 2)}\n`);
  };
  try {
    const files = new Set([DYNAMIC_RAFT, ...DYNAMIC_RUNS.flatMap((run) => [run.model, run.config])]);
    for (const name of files) {
      copyFileSync(join(modelDirectory, name), join(output, name));
    }
    for (const { label, model, config, expected, parallel } of DYNAMIC_RUNS) {
      const states = mkdtempSync(join(tmpdir(), `aspen-dynamic-raft-${label}-`));
      const runWorkers = expected === null || parallel ? String(workers) : "1";
      const args = ["-workers", runWorkers, "-metadir", states, "-config", join(output, config), join(output, model)];
      const runStarted = performance.now();
      const result = spawnSync(tlcExecutable, args, {
        timeout: RUN_TIMEOUT_MS,
        killSignal: "SIGKILL",
        maxBuffer: 256 * 1024 * 1024,
      });
      const elapsedMs = performance.now() - runStarted;
      writeFileSync(join(output, `${label}.stdout`), result.stdout ?? "");
      writeFileSync(join(output, `${label}.stderr`), result.stderr ?? "");
      const observed = { label, model, config, expected, args, elapsedMs, exitCode: result.status, signal: result.signal };
      report.runs.push(observed);
      save();
      requireCheckerCapture(result, label, elapsedMs, RUN_TIMEOUT_MS);
      observed.result = parseTlc(`${result.stdout}\n${result.stderr}`, result.status);
      observed.validation = validateDynamicRun(observed.result, expected);
      save();
    }
    report.status = "passed";
  } catch (error) {
    report.error = `${error.name}: ${error.message}`;
    save();
    throw error;
  }
  save();
  return report;
}

if (process.argv[1] && import.meta.url === pathToFileURL(resolve(process.argv[1])).href) {
  const [output, workers, tlcExecutable] = process.argv.slice(2);
  if (!output || !/^[1-9][0-9]*$/.test(workers ?? "")) {
    throw new Error("usage: dynamic-raft-campaign.mjs NEW_OUTPUT_DIRECTORY BASELINE_WORKERS [TLC_BIN]");
  }
  runDynamicCampaign(output, Number(workers), tlcExecutable || "tlc");
}
