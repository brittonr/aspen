//! Compiled Wasmtime 49 WAT component fixtures and structured verification receipts for C4 live
//! runtime suites.
// r[verify molten.wasm_component.admitted_fabric_effect_world]

#[derive(Clone, Debug, PartialEq, Eq)]
pub(in super::super) struct LiveVerificationReceipt {
    pub(in super::super) scenario: &'static str,
    pub(in super::super) initial_state: String,
    pub(in super::super) planted_fault: &'static str,
    pub(in super::super) retained_receipt_ref: String,
    pub(in super::super) pass_predicate: &'static str,
    pub(in super::super) is_passed: bool,
}

pub(in super::super) struct LiveVerificationInput {
    pub(in super::super) scenario: &'static str,
    pub(in super::super) initial_state: String,
    pub(in super::super) planted_fault: &'static str,
    pub(in super::super) pass_predicate: &'static str,
    pub(in super::super) is_passed: bool,
}

impl LiveVerificationReceipt {
    pub(in super::super) fn record(input: LiveVerificationInput) -> Self {
        let canonical = molten_preserves_core::build::record("c4-live-verification-receipt-v1", vec![
            molten_preserves_core::build::string(input.scenario),
            molten_preserves_core::build::string(&input.initial_state),
            molten_preserves_core::build::string(input.planted_fault),
            molten_preserves_core::build::string(input.pass_predicate),
            molten_preserves_core::build::bool_value(molten_preserves_core::build::BooleanAtom::from(input.is_passed)),
        ]);
        let retained_receipt_ref = molten_preserves_core::identity::ContentRef::of_value(&canonical).into_string();
        Self {
            scenario: input.scenario,
            initial_state: input.initial_state,
            planted_fault: input.planted_fault,
            retained_receipt_ref,
            pass_predicate: input.pass_predicate,
            is_passed: input.is_passed,
        }
    }
}

const SIX_INTERFACE_WAT: &str = r#"(component
  (type $time-iface (instance
    (type $err-cls-d (enum "permission-denied" "budget-exceeded" "stale-fence" "non-monotone-sequence" "session-poisoned" "invalid-payload" "deadline-exceeded" "uncertain-outcome" "host-fault"))
    (export "host-error-class" (type $err-cls (eq $err-cls-d)))
    (type $err-d (record (field "class" $err-cls) (field "code" string) (field "detail" string)))
    (export "host-error" (type $err (eq $err-d)))
    (export "logical-now" (func (result (result u64 (error $err)))))))
  (type $actor-iface (instance
    (type $err-cls-d (enum "permission-denied" "budget-exceeded" "stale-fence" "non-monotone-sequence" "session-poisoned" "invalid-payload" "deadline-exceeded" "uncertain-outcome" "host-fault"))
    (export "host-error-class" (type $err-cls (eq $err-cls-d)))
    (type $err-d (record (field "class" $err-cls) (field "code" string) (field "detail" string)))
    (export "host-error" (type $err (eq $err-d)))
    (export "self-id" (func (result (result string (error $err)))))))
  (type $state-iface (instance
    (type $err-cls-d (enum "permission-denied" "budget-exceeded" "stale-fence" "non-monotone-sequence" "session-poisoned" "invalid-payload" "deadline-exceeded" "uncertain-outcome" "host-fault"))
    (export "host-error-class" (type $err-cls (eq $err-cls-d)))
    (type $err-d (record (field "class" $err-cls) (field "code" string) (field "detail" string)))
    (export "host-error" (type $err (eq $err-d)))
    (export "put" (func (param "key" string) (param "value" (list u8)) (result (result string (error $err)))))))
  (type $blob-iface (instance
    (type $err-cls-d (enum "permission-denied" "budget-exceeded" "stale-fence" "non-monotone-sequence" "session-poisoned" "invalid-payload" "deadline-exceeded" "uncertain-outcome" "host-fault"))
    (export "host-error-class" (type $err-cls (eq $err-cls-d)))
    (type $err-d (record (field "class" $err-cls) (field "code" string) (field "detail" string)))
    (export "host-error" (type $err (eq $err-d)))
    (export "has" (func (param "object-ref" string) (result (result bool (error $err)))))))
  (type $dataspace-iface (instance
    (type $err-cls-d (enum "permission-denied" "budget-exceeded" "stale-fence" "non-monotone-sequence" "session-poisoned" "invalid-payload" "deadline-exceeded" "uncertain-outcome" "host-fault"))
    (export "host-error-class" (type $err-cls (eq $err-cls-d)))
    (type $err-d (record (field "class" $err-cls) (field "code" string) (field "detail" string)))
    (export "host-error" (type $err (eq $err-d)))
    (export "assert-fact" (func (param "assertion" (list u8)) (result (result string (error $err)))))))
  (type $telemetry-iface (instance
    (type $err-cls-d (enum "permission-denied" "budget-exceeded" "stale-fence" "non-monotone-sequence" "session-poisoned" "invalid-payload" "deadline-exceeded" "uncertain-outcome" "host-fault"))
    (export "host-error-class" (type $err-cls (eq $err-cls-d)))
    (type $err-d (record (field "class" $err-cls) (field "code" string) (field "detail" string)))
    (export "host-error" (type $err (eq $err-d)))
    (export "emit" (func (param "event-name" string) (param "attributes" (list u8)) (result (result (error $err)))))))
  (import "aspen:fabric/actor@1.0.0" (instance $actor (type $actor-iface)))
  (import "aspen:fabric/blob@1.0.0" (instance $blob (type $blob-iface)))
  (import "aspen:fabric/dataspace@1.0.0" (instance $dataspace (type $dataspace-iface)))
  (import "aspen:fabric/state@1.0.0" (instance $state (type $state-iface)))
  (import "aspen:fabric/telemetry@1.0.0" (instance $telemetry (type $telemetry-iface)))
  (import "aspen:fabric/time@1.0.0" (instance $time (type $time-iface)))
  (alias export $actor "self-id" (func $self-id))
  (alias export $blob "has" (func $blob-has))
  (alias export $dataspace "assert-fact" (func $assert-fact))
  (alias export $state "put" (func $state-put))
  (alias export $telemetry "emit" (func $telemetry-emit))
  (alias export $time "logical-now" (func $logical-now))
  (core module $mem-mod
    (memory (export "memory") 1 1)
    (data (i32.const 128) "count")
    (data (i32.const 160) "item1")
    (data (i32.const 192) "step")
    (global $heap (mut i32) (i32.const 8192))
    (func (export "cabi_realloc") (param i32 i32 i32 i32) (result i32)
      (local $ptr i32)
      global.get $heap local.set $ptr
      global.get $heap local.get 3 i32.add global.set $heap
      local.get $ptr))
  (core instance $mem-inst (instantiate $mem-mod))
  (alias core export $mem-inst "memory" (core memory $memory))
  (alias core export $mem-inst "cabi_realloc" (core func $realloc))
  (core func $c-self-id (canon lower (func $self-id) (memory $memory) (realloc $realloc)))
  (core func $c-logical-now (canon lower (func $logical-now) (memory $memory) (realloc $realloc)))
  (core func $c-state-put (canon lower (func $state-put) (memory $memory) (realloc $realloc)))
  (core func $c-blob-has (canon lower (func $blob-has) (memory $memory) (realloc $realloc)))
  (core func $c-assert-fact (canon lower (func $assert-fact) (memory $memory) (realloc $realloc)))
  (core func $c-telemetry-emit (canon lower (func $telemetry-emit) (memory $memory) (realloc $realloc)))
  (core module $guest
    (import "env" "memory" (memory 1 1))
    (import "env" "self_id" (func $self_id (param i32)))
    (import "env" "logical_now" (func $logical_now (param i32)))
    (import "env" "state_put" (func $state_put (param i32 i32 i32 i32 i32)))
    (import "env" "blob_has" (func $blob_has (param i32 i32 i32)))
    (import "env" "assert_fact" (func $assert_fact (param i32 i32 i32)))
    (import "env" "telemetry_emit" (func $telemetry_emit (param i32 i32 i32 i32 i32)))
    (func (export "invoke") (param $ptr i32) (param $len i32) (result i32)
      (call $self_id (i32.const 512))
      (call $logical_now (i32.const 640))
      (call $state_put (i32.const 128) (i32.const 5) (local.get $ptr) (local.get $len) (i32.const 768))
      (call $blob_has (i32.const 160) (i32.const 5) (i32.const 896))
      (call $assert_fact (local.get $ptr) (local.get $len) (i32.const 1024))
      (call $telemetry_emit (i32.const 192) (i32.const 4) (local.get $ptr) (local.get $len) (i32.const 1152))
      (i32.store8 (i32.const 2048) (i32.const 0))
      (i32.store (i32.const 2052) (local.get $ptr))
      (i32.store (i32.const 2056) (local.get $len))
      (i32.const 2048)))
  (core instance $guest-inst (instantiate $guest
    (with "env" (instance
      (export "memory" (memory $memory))
      (export "self_id" (func $c-self-id))
      (export "logical_now" (func $c-logical-now))
      (export "state_put" (func $c-state-put))
      (export "blob_has" (func $c-blob-has))
      (export "assert_fact" (func $c-assert-fact))
      (export "telemetry_emit" (func $c-telemetry-emit))))))
  (alias core export $guest-inst "invoke" (core func $invoke))
  (type $payload (list u8))
  (type $outcome (result $payload (error string)))
  (type $invoke-type (func (param "input" $payload) (result $outcome)))
  (func $invoke-lifted (type $invoke-type) (canon lift (core func $invoke) (memory $memory) (realloc $realloc)))
  (export "invoke" (func $invoke-lifted)))"#;

const FUEL_BURN_WAT: &str = r#"(component
  (core module $guest
    (memory (export "memory") 1 1)
    (func (export "cabi_realloc") (param i32 i32 i32 i32) (result i32) (i32.const 4096))
    (func (export "invoke") (param $ptr i32) (param $len i32) (result i32)
      (loop $spin (br $spin))
      (i32.const 2048)))
  (core instance $guest-inst (instantiate $guest))
  (alias core export $guest-inst "memory" (core memory $memory))
  (alias core export $guest-inst "cabi_realloc" (core func $realloc))
  (alias core export $guest-inst "invoke" (core func $invoke))
  (type $payload (list u8))
  (type $outcome (result $payload (error string)))
  (type $invoke-type (func (param "input" $payload) (result $outcome)))
  (func $invoke-lifted (type $invoke-type) (canon lift (core func $invoke) (memory $memory) (realloc $realloc)))
  (export "invoke" (func $invoke-lifted)))"#;

pub(in super::super) fn all_six_interfaces_module_bytes() -> Vec<u8> {
    wat::parse_str(SIX_INTERFACE_WAT).expect("six-interface compiled fabric component WAT")
}

pub(in super::super) fn fuel_burning_module_bytes() -> Vec<u8> {
    wat::parse_str(FUEL_BURN_WAT).expect("fuel-burning component WAT")
}
