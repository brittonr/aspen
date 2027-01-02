//! Wasmtime 49 component store state and hostcall dispatch routing for `aspen:fabric@1.0.0`.
// r[impl molten.wasm_component.admitted_fabric_effect_world]
// r[impl molten.system_extension.fabric_component_execution]

mod bindings;

const HOSTCALL_DEFAULT_FUEL_COST: u64 = 100;

/// Store-owned execution mode inside one Wasmtime 49 `Store`.
#[octet::sealed_enum]
pub(super) enum ExecutionMode {
    Live {
        session: super::adapter::HostSession,
        next_sequence: u64,
        default_timeout_ms: u64,
    },
    OfflineReplay {
        replay: super::replay::OfflineSession,
        next_sequence: u64,
    },
}

/// Wasmtime 49 `Store` state holding fixed `StoreLimits` and the live or offline hostcall driver.
pub(super) struct StoreState {
    pub(super) limits: wasmtime::StoreLimits,
    pub(super) mode: ExecutionMode,
    pub(super) last_denial: Option<molten_wasm_policy_core::fabric::Denial>,
}

/// WIT `aspen:fabric/types@1.0.0#host-error-class` component enum mapping.
#[repr(u8)]
#[derive(
    Clone,
    Copy,
    Debug,
    PartialEq,
    Eq,
    wasmtime::component::ComponentType,
    wasmtime::component::Lower
)]
#[component(enum)]
pub(super) enum WitHostErrorClass {
    #[component(name = "permission-denied")]
    PermissionDenied,
    #[component(name = "budget-exceeded")]
    BudgetExceeded,
    #[component(name = "stale-fence")]
    StaleFence,
    #[component(name = "non-monotone-sequence")]
    NonMonotoneSequence,
    #[component(name = "session-poisoned")]
    SessionPoisoned,
    #[component(name = "invalid-payload")]
    InvalidPayload,
    #[component(name = "deadline-exceeded")]
    DeadlineExceeded,
    #[component(name = "uncertain-outcome")]
    UncertainOutcome,
    #[component(name = "host-fault")]
    HostFault,
}

/// WIT `aspen:fabric/types@1.0.0#host-error` record mapping.
#[derive(
    Clone,
    Debug,
    PartialEq,
    Eq,
    wasmtime::component::ComponentType,
    wasmtime::component::Lower
)]
#[component(record)]
pub(super) struct WitHostError {
    pub(super) class: WitHostErrorClass,
    pub(super) code: String,
    pub(super) detail: String,
}

pub(super) struct DispatchCallInput {
    pub(super) operation: molten_wasm_policy_core::fabric::Operation,
    pub(super) resource: String,
    pub(super) request_bytes: Vec<u8>,
    pub(super) timeout_override_ms: Option<u64>,
}

pub(super) fn bind_admitted_imports(
    linker: &mut wasmtime::component::Linker<StoreState>,
    admitted_imports: &[String],
) -> molten_wasm_policy_core::fabric::Result<()> {
    bindings::bind_admitted_imports(linker, admitted_imports)
}

pub(super) async fn dispatch_store_call(
    state: &mut StoreState,
    input: DispatchCallInput,
) -> Result<Vec<u8>, WitHostError> {
    match &mut state.mode {
        ExecutionMode::Live {
            session,
            next_sequence,
            default_timeout_ms,
        } => dispatch_live(session, next_sequence, *default_timeout_ms, input, &mut state.last_denial).await,
        ExecutionMode::OfflineReplay { replay, next_sequence } => {
            dispatch_offline(replay, next_sequence, input, &mut state.last_denial)
        }
    }
}

async fn dispatch_live(
    session: &mut super::adapter::HostSession,
    next_sequence: &mut u64,
    default_timeout_ms: u64,
    input: DispatchCallInput,
    last_denial: &mut Option<molten_wasm_policy_core::fabric::Denial>,
) -> Result<Vec<u8>, WitHostError> {
    let request_ref = molten_preserves_core::identity::ContentRef::of_bytes(&input.request_bytes).into_string();
    let sequence = *next_sequence;
    debug_assert!(!request_ref.is_empty());
    let request = super::adapter::HostcallRequest {
        fence: session.policy().active_fence(),
        sequence,
        operation: input.operation,
        resource: input.resource,
        request_bytes: input.request_bytes,
        declared_request_ref: request_ref,
        fuel_cost_units: HOSTCALL_DEFAULT_FUEL_COST,
        requested_timeout_ms: input.timeout_override_ms.unwrap_or(default_timeout_ms),
    };
    debug_assert_eq!(request.sequence, sequence);
    match session.invoke(&request).await {
        Ok(super::adapter::HostcallOutcome::Completed {
            entry: _,
            response_bytes,
        }) => {
            *next_sequence = sequence.saturating_add(1);
            Ok(response_bytes)
        }
        Ok(super::adapter::HostcallOutcome::Uncertain { entry }) => {
            *next_sequence = sequence.saturating_add(1);
            Err(WitHostError {
                class: WitHostErrorClass::UncertainOutcome,
                code: "uncertain-outcome".to_string(),
                detail: format!("hostcall sequence {} uncertain: {:?}", entry.sequence, entry.outcome),
            })
        }
        Err(denial) => {
            let wit_error = denial_to_wit_error(&denial);
            *last_denial = Some(denial);
            Err(wit_error)
        }
    }
}

fn dispatch_offline(
    replay: &mut super::replay::OfflineSession,
    next_sequence: &mut u64,
    input: DispatchCallInput,
    last_denial: &mut Option<molten_wasm_policy_core::fabric::Denial>,
) -> Result<Vec<u8>, WitHostError> {
    let sequence = *next_sequence;
    let step_input = super::replay::StepInput {
        fence: replay.active_fence(),
        sequence,
        operation: input.operation,
        request_bytes: input.request_bytes,
    };
    debug_assert_eq!(step_input.sequence, sequence);
    debug_assert_eq!(replay.environment().live_adapter_count, 0);
    match replay.replay_step(&step_input) {
        Ok(super::replay::StepOutcome::Completed {
            entry: _,
            response_bytes,
        }) => {
            *next_sequence = sequence.saturating_add(1);
            Ok(response_bytes)
        }
        Ok(super::replay::StepOutcome::Uncertain { entry }) => {
            *next_sequence = sequence.saturating_add(1);
            Err(WitHostError {
                class: WitHostErrorClass::UncertainOutcome,
                code: "uncertain-outcome".to_string(),
                detail: format!("replayed sequence {} uncertain: {:?}", entry.sequence, entry.outcome),
            })
        }
        Ok(super::replay::StepOutcome::Denied { class }) => Err(WitHostError {
            class: WitHostErrorClass::PermissionDenied,
            code: class.as_str().to_string(),
            detail: format!("replayed denial {}", class.as_str()),
        }),
        Err(denial) => {
            let wit_error = denial_to_wit_error(&denial);
            *last_denial = Some(denial);
            Err(wit_error)
        }
    }
}

pub(super) fn denial_to_wit_error(denial: &molten_wasm_policy_core::fabric::Denial) -> WitHostError {
    let class = match denial.class {
        molten_wasm_policy_core::fabric::DenialClass::AmbientWasiDenied
        | molten_wasm_policy_core::fabric::DenialClass::UndeclaredImport
        | molten_wasm_policy_core::fabric::DenialClass::InvalidImportSurface
        | molten_wasm_policy_core::fabric::DenialClass::CapabilityNotGranted
        | molten_wasm_policy_core::fabric::DenialClass::GrantRevoked
        | molten_wasm_policy_core::fabric::DenialClass::ResourceScopeMismatch
        | molten_wasm_policy_core::fabric::DenialClass::InvalidEvidenceRef => WitHostErrorClass::PermissionDenied,
        molten_wasm_policy_core::fabric::DenialClass::InvalidBudget
        | molten_wasm_policy_core::fabric::DenialClass::FuelExhausted
        | molten_wasm_policy_core::fabric::DenialClass::MemoryBudgetExceeded
        | molten_wasm_policy_core::fabric::DenialClass::HostcallByteBudgetExceeded
        | molten_wasm_policy_core::fabric::DenialClass::HostcallCountExceeded => WitHostErrorClass::BudgetExceeded,
        molten_wasm_policy_core::fabric::DenialClass::HostDeadlineExceeded => WitHostErrorClass::DeadlineExceeded,
        molten_wasm_policy_core::fabric::DenialClass::StaleFence => WitHostErrorClass::StaleFence,
        molten_wasm_policy_core::fabric::DenialClass::NonMonotoneSequence => WitHostErrorClass::NonMonotoneSequence,
        molten_wasm_policy_core::fabric::DenialClass::SessionPoisoned => WitHostErrorClass::SessionPoisoned,
        molten_wasm_policy_core::fabric::DenialClass::NonCanonicalPayload => WitHostErrorClass::InvalidPayload,
        molten_wasm_policy_core::fabric::DenialClass::ReservationInFlight
        | molten_wasm_policy_core::fabric::DenialClass::ReservationMismatch
        | molten_wasm_policy_core::fabric::DenialClass::InvalidProfile
        | molten_wasm_policy_core::fabric::DenialClass::ReplayEnvironmentUnsafe
        | molten_wasm_policy_core::fabric::DenialClass::ReplayDivergence => WitHostErrorClass::HostFault,
    };
    let code = denial.class.as_str().to_string();
    debug_assert!(!code.is_empty());
    debug_assert!(!denial.detail.is_empty());
    WitHostError {
        class,
        code,
        detail: denial.detail.clone(),
    }
}
