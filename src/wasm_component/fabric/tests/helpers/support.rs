//! Test fixtures, Mantle-bundled WAT components, and fault-injecting host ports for
//! `molten.wasm.component.fabric.v1`.

pub const FABRIC_WIT_BYTES: &[u8] = include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/wit/aspen-fabric/fabric.wit"));

pub struct Fixture {
    pub profile: molten_wasm_policy_core::fabric::profile::Runtime,
    pub component_bytes: Vec<u8>,
    pub bundle: super::super::super::super::evidence::MantleBundle,
    pub envelope: super::super::super::super::evidence::AdmissionEnvelope,
}

impl Fixture {
    pub fn new(component_bytes: Vec<u8>) -> Self {
        let profile = super::super::super::profile::supported().expect("fabric profile");
        let cohort_ref = super::super::super::profile::r#ref(&profile).expect("fabric profile ref");
        let component = super::super::super::super::evidence::MaterializedObjectIdentity::measure(&component_bytes)
            .expect("component");
        let wit = super::super::super::super::evidence::MaterializedObjectIdentity::measure(FABRIC_WIT_BYTES)
            .expect("fabric wit");
        let mut bundle = super::super::super::super::evidence::MantleBundle {
            schema_id: super::super::super::super::evidence::MANTLE_COMPONENT_BUNDLE_SCHEMA.to_string(),
            bundle_ref: String::new(),
            component,
            wit,
            artifact_kind: super::super::super::super::model::ArtifactKind::Component,
            consumer: super::super::super::super::model::Consumer::Actor,
            expected_profile_id: molten_wasm_policy_core::fabric::PROFILE_ID.to_string(),
            expected_cohort_ref: cohort_ref,
            build_cohort_ref: cref("fabric-mantle-build-cohort"),
            octet_report_ref: cref("fabric-octet-report"),
            stage_receipt_refs: vec![cref("fabric-mantle-stage")],
            embedded_admission_refs: Vec::new(),
            has_portable_bytes: true,
            has_precompiled_bytes: false,
        };
        bundle.bundle_ref = super::super::super::super::evidence::mantle_bundle_ref(&bundle);
        let envelope = super::super::super::super::evidence::AdmissionEnvelope {
            schema_id: super::super::super::super::evidence::COMPONENT_ADMISSION_ENVELOPE_SCHEMA.to_string(),
            bundle_ref: bundle.bundle_ref.clone(),
            valence_sidecar_refs: vec![cref("fabric-valence")],
            cairn_acceptance_refs: vec![cref("fabric-cairn")],
            policy_refs: vec![cref("fabric-policy")],
            authority_refs: vec![cref("fabric-authority")],
            resource_refs: vec![cref("fabric-resource")],
        };
        debug_assert!(!bundle.bundle_ref.is_empty());
        debug_assert_eq!(envelope.bundle_ref, bundle.bundle_ref);
        Self {
            profile,
            component_bytes,
            bundle,
            envelope,
        }
    }

    pub fn source(&self) -> super::super::super::admission::ArtifactSource<'_> {
        super::super::super::admission::ArtifactSource::Mantle {
            bundle: &self.bundle,
            envelope: &self.envelope,
            component_bytes: &self.component_bytes,
            wit_bytes: FABRIC_WIT_BYTES,
        }
    }
}

pub fn cref(seed: &str) -> String {
    molten_preserves_core::identity::ContentRef::of_bytes(seed.as_bytes()).into_string()
}

pub fn canonical_record(label: crate::codec::FieldLabel<'_>, field: &str) -> Vec<u8> {
    let value = molten_preserves_core::build::record(label.as_str(), vec![molten_preserves_core::build::string(field)]);
    molten_preserves_core::writer::encode_canonical(&value)
}

pub fn full_capability_matrix() -> molten_wasm_policy_core::fabric::capabilities::Matrix {
    let mut matrix = molten_wasm_policy_core::fabric::capabilities::Matrix::empty();
    for operation in molten_wasm_policy_core::fabric::Operation::ALL {
        matrix
            .grant(molten_wasm_policy_core::fabric::capabilities::Grant {
                operation,
                resource_scope: operation.interface().resource_prefix().to_string(),
                policy_ref: cref("fabric-policy"),
                authority_ref: cref("fabric-authority"),
                ucan_token_ref: cref(operation.ucan_ability()),
                is_revoked: false,
            })
            .expect("valid grant");
    }
    matrix
}

pub struct RequestSpec<'a> {
    pub fence: molten_wasm_policy_core::fabric::session::Fence,
    pub sequence: u64,
    pub operation: molten_wasm_policy_core::fabric::Operation,
    pub resource: &'a str,
    pub payload: &'a [u8],
    pub timeout_ms: u64,
}

pub fn make_request(spec: RequestSpec<'_>) -> super::super::super::adapter::HostcallRequest {
    super::super::super::adapter::HostcallRequest {
        fence: spec.fence,
        sequence: spec.sequence,
        operation: spec.operation,
        resource: spec.resource.to_string(),
        request_bytes: spec.payload.to_vec(),
        declared_request_ref: molten_preserves_core::identity::ContentRef::of_bytes(spec.payload).into_string(),
        fuel_cost_units: 100,
        requested_timeout_ms: spec.timeout_ms,
    }
}

/// Valid `aspen:fabric@1.0.0` component that imports `aspen:fabric/time@1.0.0#logical-now`,
/// invokes it during `invoke`, and echoes its canonical Preserves input.
pub fn time_calling_bytes() -> Vec<u8> {
    let wat = r#"(component
  (type $time-iface (instance
    (type $host-error-class-def (enum
      "permission-denied"
      "budget-exceeded"
      "stale-fence"
      "non-monotone-sequence"
      "session-poisoned"
      "invalid-payload"
      "deadline-exceeded"
      "uncertain-outcome"
      "host-fault"))
    (export "host-error-class" (type $host-error-class (eq $host-error-class-def)))
    (type $host-error-def (record
      (field "class" $host-error-class)
      (field "code" string)
      (field "detail" string)))
    (export "host-error" (type $host-error (eq $host-error-def)))
    (export "logical-now" (func (result (result u64 (error $host-error)))))))
  (import "aspen:fabric/time@1.0.0" (instance $time (type $time-iface)))
  (alias export $time "logical-now" (func $logical-now))
  (core module $mem-mod
    (memory (export "memory") 1 1)
    (global $heap (mut i32) (i32.const 4096))
    (func (export "cabi_realloc")
      (param i32 i32 i32 i32) (result i32)
      (local $ptr i32)
      global.get $heap
      local.set $ptr
      global.get $heap
      local.get 3
      i32.add
      global.set $heap
      local.get $ptr))
  (core instance $mem-inst (instantiate $mem-mod))
  (alias core export $mem-inst "memory" (core memory $memory))
  (alias core export $mem-inst "cabi_realloc" (core func $realloc))
  (core func $core-logical-now
    (canon lower (func $logical-now) (memory $memory) (realloc $realloc)))
  (core module $guest
    (import "env" "memory" (memory 1 1))
    (import "env" "logical_now" (func $now (param i32)))
    (func (export "invoke") (param $ptr i32) (param $len i32) (result i32)
      (call $now (i32.const 1024))
      (i32.store8 (i32.const 2048) (i32.const 0))
      (i32.store (i32.const 2052) (local.get $ptr))
      (i32.store (i32.const 2056) (local.get $len))
      (i32.const 2048)))
  (core instance $guest-inst (instantiate $guest
    (with "env" (instance
      (export "memory" (memory $memory))
      (export "logical_now" (func $core-logical-now))))))
  (alias core export $guest-inst "invoke" (core func $invoke))
  (type $payload (list u8))
  (type $outcome (result $payload (error string)))
  (type $invoke-type (func (param "input" $payload) (result $outcome)))
  (func $invoke-lifted
    (type $invoke-type)
    (canon lift (core func $invoke) (memory $memory) (realloc $realloc)))
  (export "invoke" (func $invoke-lifted)))"#;
    let bytes = wat::parse_str(wat).expect("fabric time-calling component WAT");
    debug_assert!(bytes.starts_with(b"\0asm"));
    debug_assert!(bytes.len() > 8);
    bytes
}

/// Component importing an ambient WASI interface (`wasi:clocks/wall-clock@0.2.6`).
pub fn ambient_wasi_bytes() -> Vec<u8> {
    let wat = r#"(component
  (import "wasi:clocks/wall-clock@0.2.6" (instance $wasi (export "now" (func (result u64)))))
  (core module $guest
    (memory (export "memory") 1 1)
    (func (export "cabi_realloc") (param i32 i32 i32 i32) (result i32) (i32.const 4096))
    (func (export "invoke") (param $ptr i32) (param $len i32) (result i32)
      (i32.store8 (i32.const 2048) (i32.const 0))
      (i32.store (i32.const 2052) (local.get $ptr))
      (i32.store (i32.const 2056) (local.get $len))
      (i32.const 2048)))
  (core instance $guest-inst (instantiate $guest))
  (alias core export $guest-inst "memory" (core memory $memory))
  (alias core export $guest-inst "cabi_realloc" (core func $realloc))
  (alias core export $guest-inst "invoke" (core func $invoke))
  (type $payload (list u8))
  (type $outcome (result $payload (error string)))
  (type $invoke-type (func (param "input" $payload) (result $outcome)))
  (func $invoke-lifted
    (type $invoke-type)
    (canon lift (core func $invoke) (memory $memory) (realloc $realloc)))
  (export "invoke" (func $invoke-lifted)))"#;
    let bytes = wat::parse_str(wat).expect("ambient WASI component WAT");
    debug_assert!(bytes.starts_with(b"\0asm"));
    debug_assert!(bytes.len() > 8);
    bytes
}

/// Host port whose future never resolves, proving independent host-future cancellation.
pub struct NeverReadyHostPort {
    pub invocations: std::sync::Arc<std::sync::atomic::AtomicU64>,
}

impl super::super::super::ports::FabricHostPort for NeverReadyHostPort {
    fn execute(
        &self,
        _dispatch: super::super::super::ports::HostDispatch,
    ) -> super::super::super::ports::HostFuture<'_, Result<Vec<u8>, super::super::super::ports::HostPortError>> {
        self.invocations.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        Box::pin(std::future::pending())
    }
}

/// Host port that simulates submission followed by a lost result.
pub struct LostResultHostPort {
    pub invocations: std::sync::Arc<std::sync::atomic::AtomicU64>,
}

impl super::super::super::ports::FabricHostPort for LostResultHostPort {
    fn execute(
        &self,
        _dispatch: super::super::super::ports::HostDispatch,
    ) -> super::super::super::ports::HostFuture<'_, Result<Vec<u8>, super::super::super::ports::HostPortError>> {
        self.invocations.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        Box::pin(async {
            Err(super::super::super::ports::HostPortError::LostResultAfterSubmission {
                detail: "peer dropped response after submission".to_string(),
            })
        })
    }
}
