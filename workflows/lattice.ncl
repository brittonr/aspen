# Isolated Lattice controller configuration for Aspen's golden multi-host & NixOS-VM
# qualification campaigns (`workflows/golden-multihost-fabric.ncl`).
#
# Reproducible empty-store CLI sequence:
#   1. lattice --config workflows/lattice.ncl --data-dir <empty_dir> import workflows/golden-multihost-fabric.ncl
#   2. lattice --config workflows/lattice.ncl --data-dir <empty_dir> authority inspect golden-multihost-fabric
#   3. lattice --config workflows/lattice.ncl --data-dir <empty_dir> run golden-multihost-fabric --output json \
#        --root declaration=<decl_dir> --root evidence=<evidence_dir> --root diagnostics=<diag_dir>
#
# Security & provenance invariants:
# - `effect_authority = null` keeps host effects fail-closed until an operator supplies an explicit
#   absolute operator-owned authority profile path or grants effects after `authority inspect`.
# - `data_dir` isolates every campaign run from ambient user stores so fresh runs start from an
#   empty store.
# - Effect-free cassette replay (`--replay-cassette`) verifies DAG determinism only and NEVER
#   emits fresh multi-host or NixOS-VM qualification evidence.
#
# r[impl molten.testing_harness.lattice_golden_multihost_workflow]
let PositiveNumber =
  std.contract.from_predicate (fun value =>
    std.is_number value && value > 0
  )
in
let PositiveNatural =
  std.contract.from_predicate (fun value =>
    std.is_number value && value > 0 && value % 1 == 0
  )
in
let ProcessLimits = {
  stdin_max_bytes | PositiveNumber,
  stdout_max_bytes | PositiveNumber,
  stderr_max_bytes | PositiveNumber,
  command_agent_timeout_secs | PositiveNumber,
  poll_interval_millis | PositiveNumber,
  teardown_grace_millis | PositiveNumber,
}
in
let ConcurrencyPolicy = {
  total_slots | PositiveNatural,
  resource_lanes = {
    pure | PositiveNatural,
    process | PositiveNatural,
    network | PositiveNatural,
    filesystem | PositiveNatural,
    image | PositiveNatural,
    agent | PositiveNatural,
    operation | PositiveNatural,
    subworkflow | PositiveNatural,
    approval | PositiveNatural,
  },
}
in
let stream_limit_bytes = 64 * 1024 * 1024 in
let concurrency =
  {
    total_slots = 6,
    resource_lanes = {
      pure = 6,
      process = 6,
      network = 4,
      filesystem = 4,
      image = 1,
      agent = 1,
      operation = 6,
      subworkflow = 2,
      approval = 1,
    },
  } | ConcurrencyPolicy
in
let configured_process_limits =
  {
    stdin_max_bytes = stream_limit_bytes,
    stdout_max_bytes = stream_limit_bytes,
    stderr_max_bytes = stream_limit_bytes,
    command_agent_timeout_secs = 900,
    poll_interval_millis = 10,
    teardown_grace_millis = 1000,
  } | ProcessLimits
in
{
  data_dir = "/tmp/aspen-lattice-golden-multihost-fabric",
  default_timeout_secs = 600,
  shell = "sh",
  # Select only an explicit absolute operator-owned profile path; null keeps effects fail-closed.
  effect_authority = null,
  max_parallelism = concurrency.total_slots,
  resource_lanes = concurrency.resource_lanes,
  process_limits = configured_process_limits,
  agent_runtime = {
    max_output_bytes = stream_limit_bytes,
    runtimes = {},
    openai_compatible = {},
  },
}
