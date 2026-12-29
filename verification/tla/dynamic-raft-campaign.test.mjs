import assert from "node:assert/strict";
import { existsSync } from "node:fs";
import { dirname, join } from "node:path";
import { test } from "node:test";
import { fileURLToPath } from "node:url";
import { parseTlc } from "../tla-ts/campaign.mjs";
import { DYNAMIC_RUNS, validateDynamicRun } from "./dynamic-raft-campaign.mjs";

const here = dirname(fileURLToPath(import.meta.url));
const header = "TLC2 Version 2.19 of 08 August 2024 (rev: synthetic-test-input)\n";
const success = parseTlc(header + "Model checking completed. No error has been found.\n" +
  "1,234 states generated, 567 distinct states found, 0 states left on queue.\n", 0);
const violation = (name, states = 2) => parseTlc(header + `Error: Invariant ${name} is violated.\n` +
  Array.from({ length: states }, (_, index) => `State ${index + 1}: <Action>\n`).join("") +
  "12 states generated, 9 distinct states found, 3 states left on queue.\n", 12);

// r[verify molten.consensus.dynamic_membership_and_multiraft]
test("every dynamic Raft run has existing .tla/.cfg files and valid expected safety invariants", () => {
  const invariants = new Set([
    "ElectionSafety",
    "LogMatching",
    "LeaderCompleteness",
    "StateMachineSafety",
    "AtMostOneUncommittedConfig",
    "ConfigBoundQuorumSafety",
    "DiskLossFenceSafety",
    "SnapshotSuffixConsistency",
  ]);
  const baselines = DYNAMIC_RUNS.filter((run) => run.expected === null);
  const mutants = DYNAMIC_RUNS.filter((run) => run.expected !== null);
  assert.ok(baselines.length >= 4);
  assert.equal(mutants.length, 4);
  for (const run of DYNAMIC_RUNS) {
    assert.ok(existsSync(join(here, run.model)), `missing model ${run.model}`);
    assert.ok(existsSync(join(here, run.config)), `missing config ${run.config}`);
    assert.ok(run.expected === null || invariants.has(run.expected), run.label);
  }
  assert.equal(new Set(mutants.map((run) => run.model)).size, 4, "each mutant must have its own standalone .tla");
  assert.equal(new Set(DYNAMIC_RUNS.map((run) => run.config)).size, DYNAMIC_RUNS.length);
});

test("dynamic baselines must exhaust the bounded state space with 0 queued states", () => {
  assert.deepEqual(validateDynamicRun(success, null), { exhaustive: true });
  assert.throws(() => validateDynamicRun({ ...success, queuedStates: 1 }, null), /incomplete/);
  assert.throws(() => validateDynamicRun(violation("ConfigBoundQuorumSafety"), null), /expected success/);
});

test("dynamic mutants must violate their named invariant with a multi-state causal trace", () => {
  assert.deepEqual(validateDynamicRun(violation("ConfigBoundQuorumSafety", 12), "ConfigBoundQuorumSafety"), { exhaustive: false });
  assert.throws(() => validateDynamicRun(success, "LeaderCompleteness"), /expected invariant-violation/);
  assert.throws(() => validateDynamicRun(violation("TypeOK"), "ElectionSafety"), /expected ElectionSafety, got TypeOK/);
  assert.throws(() => validateDynamicRun(violation("ElectionSafety", 1), "ElectionSafety"), /causal/);
});
