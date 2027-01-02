//! Shell port traits and bounded in-memory durable log for `molten.wasm.component.fabric.v1`.
// r[impl molten.wasm_component.admitted_fabric_effect_world]
// r[impl molten.system_extension.fabric_component_execution]

pub mod host;

pub use host::InMemory;

const MAX_LOG_RECORDS: usize = 4_096;

/// Object-safe boxed host future used by `FabricHostPort`.
pub type HostFuture<'a, T> = std::pin::Pin<Box<dyn std::future::Future<Output = T> + Send + 'a>>;

/// Classified host port failure returned after reservation persistence.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum HostPortError {
    LostResultAfterSubmission { detail: String },
    ExecutionFault { detail: String },
    PersistenceFault { detail: String },
    Cancelled,
}

/// Canonical reservation persisted strictly BEFORE invoking any live shell port.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PersistedReservation {
    pub fence: molten_wasm_policy_core::fabric::session::Fence,
    pub sequence: u64,
    pub operation: molten_wasm_policy_core::fabric::Operation,
    pub resource: String,
    pub request_ref: String,
    pub request_bytes: Vec<u8>,
    pub effective_timeout_ms: u64,
}

/// Durable recorded effect entry paired with its canonical request/response payloads for replay.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PersistedEffectRecord {
    pub entry: molten_wasm_policy_core::fabric::session::RecordedEffectEntry,
    pub request_bytes: Vec<u8>,
    pub response_bytes: Option<Vec<u8>>,
}

/// Durable reservation and terminal/uncertain outcome persistence port.
pub trait EffectLogPort: Send + Sync {
    fn persist_reservation(&self, reservation: &PersistedReservation) -> Result<(), HostPortError>;
    fn persist_outcome(
        &self,
        entry: &molten_wasm_policy_core::fabric::session::RecordedEffectEntry,
        request_bytes: &[u8],
        response_bytes: Option<&[u8]>,
    ) -> Result<(), HostPortError>;
    fn reservations(&self) -> Vec<PersistedReservation>;
    fn records(&self) -> Vec<PersistedEffectRecord>;
}

/// Admitted hostcall dispatch passed to live Fabric capability ports.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HostDispatch {
    pub fence: molten_wasm_policy_core::fabric::session::Fence,
    pub sequence: u64,
    pub operation: molten_wasm_policy_core::fabric::Operation,
    pub resource: String,
    pub request_ref: String,
    pub request_bytes: Vec<u8>,
}

/// Async live Fabric capability port backing all six `aspen:fabric@1.0.0` interfaces.
pub trait FabricHostPort: Send + Sync {
    fn execute(&self, dispatch: HostDispatch) -> HostFuture<'_, Result<Vec<u8>, HostPortError>>;
}

struct InMemoryLogState {
    reservations: Vec<PersistedReservation>,
    records: Vec<PersistedEffectRecord>,
    is_reservation_fault_armed: bool,
    is_outcome_fault_armed: bool,
}

/// Bounded in-memory durable log for deterministic testing and local session hosting.
pub struct InMemoryEffectLog {
    state: std::sync::Mutex<InMemoryLogState>,
}

impl Default for InMemoryEffectLog {
    fn default() -> Self {
        Self::new()
    }
}

impl InMemoryEffectLog {
    pub fn new() -> Self {
        Self {
            state: std::sync::Mutex::new(InMemoryLogState {
                reservations: Vec::new(),
                records: Vec::new(),
                is_reservation_fault_armed: false,
                is_outcome_fault_armed: false,
            }),
        }
    }

    pub fn arm_reservation_fault(&self) {
        if let Ok(mut guard) = self.state.lock() {
            guard.is_reservation_fault_armed = true;
        }
    }

    pub fn arm_outcome_fault(&self) {
        if let Ok(mut guard) = self.state.lock() {
            guard.is_outcome_fault_armed = true;
        }
    }
}

impl EffectLogPort for InMemoryEffectLog {
    fn persist_reservation(&self, reservation: &PersistedReservation) -> Result<(), HostPortError> {
        let mut guard = self.state.lock().map_err(|_| HostPortError::PersistenceFault {
            detail: "effect log lock poisoned".to_string(),
        })?;
        if guard.is_reservation_fault_armed {
            guard.is_reservation_fault_armed = false;
            return Err(HostPortError::PersistenceFault {
                detail: "injected reservation persistence fault".to_string(),
            });
        }
        if guard.reservations.len() >= MAX_LOG_RECORDS {
            return Err(HostPortError::PersistenceFault {
                detail: "effect log reservation capacity exceeded".to_string(),
            });
        }
        guard.reservations.push(reservation.clone());
        Ok(())
    }

    fn persist_outcome(
        &self,
        entry: &molten_wasm_policy_core::fabric::session::RecordedEffectEntry,
        request_bytes: &[u8],
        response_bytes: Option<&[u8]>,
    ) -> Result<(), HostPortError> {
        let mut guard = self.state.lock().map_err(|_| HostPortError::PersistenceFault {
            detail: "effect log lock poisoned".to_string(),
        })?;
        if guard.is_outcome_fault_armed {
            guard.is_outcome_fault_armed = false;
            return Err(HostPortError::PersistenceFault {
                detail: "injected outcome persistence fault".to_string(),
            });
        }
        if guard.records.len() >= MAX_LOG_RECORDS {
            return Err(HostPortError::PersistenceFault {
                detail: "effect log outcome capacity exceeded".to_string(),
            });
        }
        guard.records.push(PersistedEffectRecord {
            entry: entry.clone(),
            request_bytes: request_bytes.to_vec(),
            response_bytes: response_bytes.map(|bytes| bytes.to_vec()),
        });
        debug_assert!(guard.records.len() <= MAX_LOG_RECORDS);
        debug_assert!(!guard.records.is_empty());
        Ok(())
    }

    fn reservations(&self) -> Vec<PersistedReservation> {
        self.state.lock().map(|guard| guard.reservations.clone()).unwrap_or_default()
    }

    fn records(&self) -> Vec<PersistedEffectRecord> {
        self.state.lock().map(|guard| guard.records.clone()).unwrap_or_default()
    }
}
