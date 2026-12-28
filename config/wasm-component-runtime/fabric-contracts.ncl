# Typed compatibility contract for Aspen's separately admitted Fabric Wasm world
# (`molten.wasm.component.fabric.v1` / `aspen:fabric@1.0.0`).
# Leaves `molten.wasm.component.v1` and contract-only `molten.wasm.component.effects.v1`
# (`execution_admitted = false`) completely untouched.
# Rust consumes the checked JSON export; it does not evaluate Nickel at runtime.
let Prelude = import "../../docs/nickel-contract-prelude.ncl" in
let SchemaId = "molten.wasm-component-fabric-profile.v1" in
let SchemaVersion = 1 in
let SourceLanguage = "nickel" in
let ProfileId = "molten.wasm.component.fabric.v1" in
let EvidenceScope = "production" in
let RuntimeStrategy = "portable-component" in

let WasmtimeVersion = "49.0.5" in
let WasmToolsVersion = "1.240.0" in
let WasmparserVersion = "0.240.0" in
let WitBindgenVersion = "0.46.0" in
let WasmtimeWasiVersion = "49.0.5" in
let WasiPackageVersion = "0.2.6" in

let WitPackage = "aspen:fabric@1.0.0" in
let WitWorld = "fabric-component" in
let WitSourceRef = "blake3:2dc4271c6c5c0b61bdd2cc1910cf9ad7ade1dc78494ac24f7785fdc0f08dcb0b" in

let AllowedImports = [
  "aspen:fabric/actor@1.0.0",
  "aspen:fabric/blob@1.0.0",
  "aspen:fabric/dataspace@1.0.0",
  "aspen:fabric/state@1.0.0",
  "aspen:fabric/telemetry@1.0.0",
  "aspen:fabric/time@1.0.0",
]
in

let AllowedExports = ["invoke"] in

let RequiredCurrentInputs = [
  "policy",
  "basalt-ucan",
  "generation",
  "incarnation",
  "resources",
  "recorded-effect",
  "request-sequence",
  "host-future-deadline",
]
in

let RequiredNonClaims = [
  "not-behavioral-correctness",
  "not-semantic-equivalence",
  "not-authority",
  "not-release-eligibility",
  "not-whole-system-safety",
  "not-build-trust-transfer",
  "not-hardware-side-channel-immunity",
  "not-multihost-production-qualification",
]
in

let KiB = 1024 in
let MiB = KiB * KiB in

let BaseResources = {
  max_component_bytes = 4 * MiB,
  max_wit_bytes = 64 * KiB,
  max_table_elements = 1024,
  max_instances = 16,
  max_memories = 4,
  max_tables = 4,
  max_stack_bytes = 512 * KiB,
  max_result_bytes = 64 * KiB,
  max_concurrency = 1,
  max_imports = 128,
  max_exports = 128,
  max_preserves_depth = 32,
  max_preserves_nodes = 4096,
}
in

let MeasuredBudgetTiers = {
  micro_callback = {
    tier_id = "micro-callback",
    fuel = 250000,
    max_memory_bytes = 4 * MiB,
    max_single_hostcall_bytes = 64 * KiB,
    max_cumulative_hostcall_bytes = 256 * KiB,
    max_hostcalls_per_turn = 16,
    epoch_deadline_ticks = 1000,
    epoch_tick_interval_ms = 1,
    host_future_deadline_ms = 500,
    host_cleanup_deadline_ms = 100,
  },
  actor_turn = {
    tier_id = "actor-turn",
    fuel = 2000000,
    max_memory_bytes = 16 * MiB,
    max_single_hostcall_bytes = 64 * KiB,
    max_cumulative_hostcall_bytes = 1 * MiB,
    max_hostcalls_per_turn = 64,
    epoch_deadline_ticks = 5000,
    epoch_tick_interval_ms = 1,
    host_future_deadline_ms = 5000,
    host_cleanup_deadline_ms = 500,
  },
  service_handler = {
    tier_id = "service-handler",
    fuel = 10000000,
    max_memory_bytes = 32 * MiB,
    max_single_hostcall_bytes = 256 * KiB,
    max_cumulative_hostcall_bytes = 4 * MiB,
    max_hostcalls_per_turn = 256,
    epoch_deadline_ticks = 15000,
    epoch_tick_interval_ms = 1,
    host_future_deadline_ms = 15000,
    host_cleanup_deadline_ms = 1000,
  },
}
in

let mk_op = fun iface op effectful_flag =>
  {
    interface = iface,
    wit_import = "aspen:fabric/%{iface}@1.0.0",
    effect_id = "%{iface}.%{op}",
    ucan_ability = "%{iface}/%{op}",
    resource_prefix = "molten://%{iface}/",
    is_effectful = effectful_flag,
  }
in

let ClosedCapabilityMatrix = [
  mk_op "dataspace" "assert" true,
  mk_op "dataspace" "retract" true,
  mk_op "dataspace" "query" false,
  mk_op "actor" "send" true,
  mk_op "actor" "call" true,
  mk_op "actor" "self-id" false,
  mk_op "state" "get" false,
  mk_op "state" "put" true,
  mk_op "state" "delete" true,
  mk_op "state" "checkpoint-root" false,
  mk_op "blob" "get" false,
  mk_op "blob" "put" true,
  mk_op "blob" "has" false,
  mk_op "time" "logical-now" false,
  mk_op "time" "schedule-timer" true,
  mk_op "time" "cancel-timer" true,
  mk_op "telemetry" "emit" true,
]
in

let exact = fun expected actual => actual == expected in
let pos = Prelude.is_positive_integer in

let valid_toolchain = fun value =>
  std.is_record value
  && exact WasmtimeVersion value.wasmtime
  && exact WasmToolsVersion value.wasm_tools
  && exact WasmparserVersion value.wasmparser
  && exact WitBindgenVersion value.wit_bindgen
  && exact WasmtimeWasiVersion value.wasmtime_wasi
  && exact WasiPackageVersion value.wasi_package
in

let valid_wit = fun value =>
  std.is_record value
  && exact WitPackage value.package
  && exact WitWorld value.world
  && exact WitSourceRef value.source_ref
in

let valid_features = fun value =>
  std.is_record value
  && value.component_model
  && value.multi_value
  && value.bulk_memory
  && value.reference_types
  && value.simd
  && !value.relaxed_simd
  && !value.threads
  && !value.tail_call
  && !value.multi_memory
  && !value.exceptions
  && !value.gc
  && !value.memory64
  && !value.extended_const
  && !value.function_references
  && !value.custom_page_sizes
  && !value.wide_arithmetic
  && !value.component_async
in

let valid_determinism = fun value =>
  std.is_record value
  && value.fuel_interruption
  && value.nan_canonicalization
  && value.relaxed_simd_deterministic
  && exact "fixed" value.memory_growth
  && exact "fixed" value.table_growth
  && exact "recorded-effects-only" value.host_inputs
in

let valid_tier = fun expected value =>
  std.is_record value
  && value == expected
  && pos value.fuel
  && pos value.max_memory_bytes
  && pos value.max_single_hostcall_bytes
  && pos value.max_cumulative_hostcall_bytes
  && value.max_single_hostcall_bytes <= value.max_cumulative_hostcall_bytes
  && pos value.max_hostcalls_per_turn
  && pos value.epoch_deadline_ticks
  && pos value.epoch_tick_interval_ms
  && pos value.host_future_deadline_ms
  && pos value.host_cleanup_deadline_ms
  && value.host_cleanup_deadline_ms <= value.host_future_deadline_ms
in

let valid_safety_invariants = fun value =>
  std.is_record value
  && value.independent_host_future_cancellation_owner == true
  && value.reservation_persisted_before_effect == true
  && value.outcome_persisted_before_replay == true
  && value.poison_session_on_post_reservation_failure == true
  && value.silent_retry_permitted == false
  && value.offline_replay_live_adapters == 0
  && value.offline_replay_authority_grants == 0
in

let valid_profile = fun value =>
  std.is_record value
  && exact ProfileId value.profile_id
  && value.execution_admitted == true
  && exact EvidenceScope value.evidence_scope
  && exact RuntimeStrategy value.runtime_strategy
  && valid_toolchain value.toolchain
  && valid_wit value.wit
  && valid_features value.features
  && valid_determinism value.determinism
  && value.base_resources == BaseResources
  && valid_tier MeasuredBudgetTiers.micro_callback value.budget_tiers.micro_callback
  && valid_tier MeasuredBudgetTiers.actor_turn value.budget_tiers.actor_turn
  && valid_tier MeasuredBudgetTiers.service_handler value.budget_tiers.service_handler
  && value.allowed_imports == AllowedImports
  && value.allowed_exports == AllowedExports
  && std.is_array value.allowed_wasi_interfaces
  && std.array.length value.allowed_wasi_interfaces == 0
  && value.capability_matrix == ClosedCapabilityMatrix
  && value.required_current_inputs == RequiredCurrentInputs
  && valid_safety_invariants value.safety_invariants
  && value.non_claims == RequiredNonClaims
in

let valid_export = fun value =>
  std.is_record value
  && exact SchemaId value.schema_id
  && exact SchemaVersion value.schema_version
  && exact SourceLanguage value.source_language
  && valid_profile value.profile
in

{
  schema_id = SchemaId,
  schema_version = SchemaVersion,
  source_language = SourceLanguage,
  profile_id = ProfileId,
  evidence_scope = EvidenceScope,
  runtime_strategy = RuntimeStrategy,
  toolchain = {
    wasmtime = WasmtimeVersion,
    wasm_tools = WasmToolsVersion,
    wasmparser = WasmparserVersion,
    wit_bindgen = WitBindgenVersion,
    wasmtime_wasi = WasmtimeWasiVersion,
    wasi_package = WasiPackageVersion,
  },
  wit = {
    package = WitPackage,
    world = WitWorld,
    source_ref = WitSourceRef,
  },
  base_resources = BaseResources,
  budget_tiers = MeasuredBudgetTiers,
  allowed_imports = AllowedImports,
  allowed_exports = AllowedExports,
  capability_matrix = ClosedCapabilityMatrix,
  required_current_inputs = RequiredCurrentInputs,
  non_claims = RequiredNonClaims,
  Export = std.contract.from_predicate valid_export,
}
