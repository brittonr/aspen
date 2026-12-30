# Fail-closed Nickel report contract for molten.100x.benchmark-report.v1.
let Cohort = import "contract.ncl" in
let Ratchet = Cohort.Ratchet in
let Exact = fun expected => std.contract.from_predicate (fun value => value == expected) in
let Integer = fun low high => std.contract.from_predicate (fun x =>
  std.is_number x && x >= low && x <= high && std.number.floor x == x) in
let NonNegativeInt = std.contract.from_predicate (fun x =>
  std.is_number x && x >= 0 && std.number.floor x == x) in
let Hex64 = std.contract.from_predicate (fun x =>
  std.is_string x && std.string.is_match "^[0-9a-f]{64}$" x) in
let NonEmpty = std.contract.from_predicate (fun xs => std.array.length xs >= 1) in
let EmptyArray = std.contract.from_predicate (fun xs => std.array.length xs == 0) in
let VeinStatus = std.contract.from_predicate (fun x =>
  x == "measured" || x == "unavailable_tool" || x == "single_repo_only") in
let TraceLabStatus = std.contract.from_predicate (fun x =>
  x == "executed_pass" || x == "unavailable_lab_tool") in
let ClaimStatus = std.contract.from_predicate (fun x =>
  x == "verified" || x == "non_claim") in
let OnixOsReadinessStatus = std.contract.from_predicate (fun x =>
  x == "verified" || x == "pending_migration") in
let IrohTransportStatus = std.contract.from_predicate (fun x =>
  x == "live_verified" || x == "pending_migration") in
let ChaosGateStatus = std.contract.from_predicate (fun x =>
  x == "live_verified" || x == "contract_ready_artifact_pending" || x == "pending_migration") in
let ReadinessClaimStatus = std.contract.from_predicate (fun x =>
  x == "verified" || x == "partial_readiness" || x == "pending_migration") in
let CorePurityResult = {
  crate_name | String,
  has_no_std_attr | Exact true,
  forbidden_deps_found | Array String | EmptyArray,
  cargo_check_no_default_features_ok | Exact true,
  wall_ms | NonNegativeInt,
} in
let RaftCrateResult = {
  crate_name | String,
  passed | NonNegativeInt,
  failed | Exact 0,
  ignored | NonNegativeInt,
  pass_rate | Exact 1,
  wall_ms | Integer 1 600000,
  exit_code | Exact 0,
} in
let TraceLabFields = {
  status | TraceLabStatus,
  claim_status | ClaimStatus,
  tool_binary | String,
  tla_spec_dir | String,
  tla_files_found | NonNegativeInt,
  cfg_files_found | NonNegativeInt,
  reason | String,
} in
let TraceLabInvariant = std.contract.from_predicate (fun t =>
  (t.status == "executed_pass" && t.claim_status == "verified")
  || (t.status == "unavailable_lab_tool" && t.claim_status == "non_claim")) in
let TraceLabReport = std.contract.Sequence [TraceLabFields, TraceLabInvariant] in
let OnixOsIrohChaosFields = {
  onixos_modules_status | OnixOsReadinessStatus,
  onixos_modules_found | NonNegativeInt,
  iroh_transport_status | IrohTransportStatus,
  iroh_transport_source | String,
  chaoscontrol_gate_status | ChaosGateStatus,
  chaoscontrol_gate_workflow_present | Bool,
  chaoscontrol_cohort_profile_found | Bool,
  enforced_fault_invariants | Array String | NonEmpty,
  failure_trace_schema | Exact "kiln.failure-trace.v1",
  claim_status | ReadinessClaimStatus,
  reason | String,
} in
let OnixOsIrohChaosInvariant = std.contract.from_predicate (fun r =>
  (r.claim_status == "verified"
    && r.onixos_modules_status == "verified"
    && r.iroh_transport_status == "live_verified"
    && r.chaoscontrol_gate_status == "live_verified")
  || (r.claim_status == "partial_readiness"
    && r.chaoscontrol_gate_status != "live_verified")
  || (r.claim_status == "pending_migration"
    && r.onixos_modules_status == "pending_migration"
    && r.chaoscontrol_gate_status == "pending_migration")) in
let OnixOsIrohChaosReport = std.contract.Sequence [OnixOsIrohChaosFields, OnixOsIrohChaosInvariant] in
let NoStdPurityFields = {
  cores_checked | Integer 20 64,
  cores_passed | Integer 20 64,
  all_passed | Exact true,
  results | Array CorePurityResult | NonEmpty,
} in
let NoStdPurityInvariant = std.contract.from_predicate (fun p =>
  p.cores_checked == p.cores_passed
  && p.cores_checked >= Ratchet.required_no_std_cores) in
let NoStdPurityReport = std.contract.Sequence [NoStdPurityFields, NoStdPurityInvariant] in
let RaftTestsFields = {
  total_passed | Integer 104 100000,
  total_failed | Exact 0,
  pass_rate | Exact 1,
  total_wall_ms | Integer 1 600000,
  crates | Array RaftCrateResult | NonEmpty,
} in
let RaftTestsInvariant = std.contract.from_predicate (fun r =>
  r.total_wall_ms <= Ratchet.max_raft_wall_ms) in
let RaftTestsReport = std.contract.Sequence [RaftTestsFields, RaftTestsInvariant] in
let ReportShape = {
  schema | Exact "molten.100x.benchmark-report.v1",
  cohort_schema | Exact "molten.100x.benchmark.v1",
  seed | Integer 1 4294967295,
  candidate_commit | String,
  trusted_tools | {
    contract_ncl_blake3 | Hex64,
    cohort_ncl_blake3 | Hex64,
    run_nu_blake3 | Hex64,
    combined_blake3 | Hex64,
  },
  report_digest | Hex64,
  no_std_purity | NoStdPurityReport,
  raft_tests | RaftTestsReport,
  vein_seams | {
    status | VeinStatus,
    repos_scanned | Array String,
    files_indexed | NonNegativeInt,
    units_indexed | NonNegativeInt,
    cross_repo_seam_count | NonNegativeInt,
    exact_ast_clone_count | NonNegativeInt,
    wall_ms | NonNegativeInt,
  },
  trace_lab | TraceLabReport,
  onixos_iroh_chaos_readiness | OnixOsIrohChaosReport,
  verdict | Exact "PASS",
} in
{
  Report = ReportShape,
}
