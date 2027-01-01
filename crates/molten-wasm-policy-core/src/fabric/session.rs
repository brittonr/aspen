//! Generation/incarnation fencing, monotone sequence validation, reservation-before-effect,
//! and permanent session poisoning for `molten.wasm.component.fabric.v1`.
// r[impl molten.wasm_component.admitted_fabric_effect_world]

pub mod replay;

/// Active lifecycle fence binding one component generation and runtime incarnation.
#[derive(
    Clone,
    Copy,
    Debug,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    Hash,
    serde::Serialize,
    serde::Deserialize
)]
pub struct Fence {
    pub generation: u64,
    pub incarnation: u64,
}

/// Explicit cause for permanently poisoning a guest session after reservation.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "kebab-case")]
#[octet::sealed_enum]
pub enum PoisonReason {
    PostReservationHostFailure,
    LostResultAfterSubmission,
    HostFutureDeadlineExceeded,
    OutcomePersistenceFailure,
    NonCanonicalHostResponse,
}

impl PoisonReason {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::PostReservationHostFailure => "post-reservation-host-failure",
            Self::LostResultAfterSubmission => "lost-result-after-submission",
            Self::HostFutureDeadlineExceeded => "host-future-deadline-exceeded",
            Self::OutcomePersistenceFailure => "outcome-persistence-failure",
            Self::NonCanonicalHostResponse => "non-canonical-host-response",
        }
    }
}

/// Deterministic state machine enforcing reservation-before-effect and permanent session poisoning.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum State {
    Active,
    Reserved {
        sequence: u64,
        request_ref: alloc::string::String,
        operation: super::operations::Operation,
    },
    Poisoned {
        sequence: u64,
        request_ref: alloc::string::String,
        reason: PoisonReason,
    },
}

/// Pre-effect admission request evaluated before any host port is invoked.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AdmissionRequest<'a> {
    pub fence: Fence,
    pub sequence: u64,
    pub operation: super::operations::Operation,
    pub resource: &'a str,
    pub request_bytes: &'a [u8],
    pub declared_request_ref: &'a str,
    pub fuel_cost: u64,
    pub requested_timeout_ms: u64,
}

/// Linear proof that a request passed pre-effect admission and reservation persistence.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReservationToken {
    pub fence: Fence,
    pub sequence: u64,
    pub operation: super::operations::Operation,
    pub request_ref: alloc::string::String,
    pub effective_timeout_ms: u64,
}

/// Terminal or uncertain hostcall outcome persisted before returning to guest or admitting replay.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum HostcallOutcome {
    Completed { response_ref: alloc::string::String },
    Denied { class: super::DenialClass },
    Uncertain { reason: PoisonReason },
}

/// Canonical effect log entry persisted by live execution and consumed by offline replay.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RecordedEffectEntry {
    pub fence: Fence,
    pub sequence: u64,
    pub operation: super::operations::Operation,
    pub request_ref: alloc::string::String,
    pub outcome: HostcallOutcome,
}

/// Pure policy engine for one `molten.wasm.component.fabric.v1` guest session.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Policy {
    active_fence: Fence,
    next_expected_sequence: u64,
    state: State,
    budget: super::budget::Ledger,
    capabilities: super::capabilities::Matrix,
}

impl Policy {
    pub fn new(active_fence: Fence, budget: super::budget::Ledger, capabilities: super::capabilities::Matrix) -> Self {
        Self {
            active_fence,
            next_expected_sequence: 0,
            state: State::Active,
            budget,
            capabilities,
        }
    }

    pub const fn active_fence(&self) -> Fence {
        self.active_fence
    }

    pub const fn next_expected_sequence(&self) -> u64 {
        self.next_expected_sequence
    }

    pub fn state(&self) -> &State {
        &self.state
    }

    pub const fn is_poisoned(&self) -> bool {
        matches!(self.state, State::Poisoned { .. })
    }

    pub const fn budget(&self) -> &super::budget::Ledger {
        &self.budget
    }

    /// Evaluates every pre-effect safety gate and transitions to `Reserved` before any host port
    /// runs.
    pub fn admit_and_reserve(&mut self, request: &AdmissionRequest<'_>) -> super::Result<ReservationToken> {
        self.ensure_ready_for_reservation()?;
        if request.fence != self.active_fence {
            return Err(super::Denial::new(
                super::DenialClass::StaleFence,
                alloc::format!(
                    "stale fence ({}, {}); active fence is ({}, {})",
                    request.fence.generation,
                    request.fence.incarnation,
                    self.active_fence.generation,
                    self.active_fence.incarnation
                ),
            ));
        }
        if request.sequence != self.next_expected_sequence {
            return Err(super::Denial::new(
                super::DenialClass::NonMonotoneSequence,
                alloc::format!("expected monotone sequence {}, got {}", self.next_expected_sequence, request.sequence),
            ));
        }
        let payload_len_bytes = u64::try_from(request.request_bytes.len()).map_err(|_| {
            super::Denial::new(super::DenialClass::HostcallByteBudgetExceeded, "request payload length overflow")
        })?;
        let computed_ref =
            replay::validate_canonical_output(request.request_bytes, self.budget.limits().max_single_hostcall_bytes)?;
        if computed_ref != request.declared_request_ref {
            return Err(super::Denial::new(
                super::DenialClass::NonCanonicalPayload,
                "declared request content ref does not match canonical request bytes",
            ));
        }
        let _grant = self.capabilities.admit(request.operation, request.resource)?;
        let effective_timeout_ms = self.budget.validate_host_deadline_ms(request.requested_timeout_ms)?;
        self.budget.commit_outbound_hostcall(request.fuel_cost, payload_len_bytes)?;
        self.state = State::Reserved {
            sequence: request.sequence,
            request_ref: computed_ref.clone(),
            operation: request.operation,
        };
        Ok(ReservationToken {
            fence: request.fence,
            sequence: request.sequence,
            operation: request.operation,
            request_ref: computed_ref,
            effective_timeout_ms,
        })
    }

    /// Commits a terminal canonical host response, or poisons the session if response validation
    /// fails.
    pub fn record_terminal_response(
        &mut self,
        token: ReservationToken,
        response_bytes: &[u8],
    ) -> super::Result<RecordedEffectEntry> {
        self.verify_active_reservation(&token)?;
        let response_len_bytes = u64::try_from(response_bytes.len()).map_err(|_| {
            super::Denial::new(super::DenialClass::HostcallByteBudgetExceeded, "response payload length overflow")
        })?;
        let response_ref =
            match replay::validate_canonical_output(response_bytes, self.budget.limits().max_single_hostcall_bytes) {
                Ok(reference) => reference,
                Err(denial) => {
                    self.next_expected_sequence = self.next_expected_sequence.saturating_add(1);
                    self.state = poisoned_outcome(token, PoisonReason::NonCanonicalHostResponse).0;
                    return Err(denial);
                }
            };
        if let Err(denial) = self.budget.commit_response_bytes(response_len_bytes) {
            self.next_expected_sequence = self.next_expected_sequence.saturating_add(1);
            self.state = poisoned_outcome(token, PoisonReason::PostReservationHostFailure).0;
            return Err(denial);
        }
        self.next_expected_sequence = self.next_expected_sequence.saturating_add(1);
        self.state = State::Active;
        Ok(RecordedEffectEntry {
            fence: token.fence,
            sequence: token.sequence,
            operation: token.operation,
            request_ref: token.request_ref,
            outcome: HostcallOutcome::Completed { response_ref },
        })
    }

    /// Poisons the session permanently after a post-reservation failure or lost result and projects
    /// `Uncertain` without silent retry.
    pub fn poison_after_reservation(
        &mut self,
        token: ReservationToken,
        reason: PoisonReason,
    ) -> super::Result<RecordedEffectEntry> {
        self.verify_active_reservation(&token)?;
        let (next_state, entry) = poisoned_outcome(token, reason);
        self.next_expected_sequence = self.next_expected_sequence.saturating_add(1);
        self.state = next_state;
        Ok(entry)
    }

    fn ensure_ready_for_reservation(&self) -> super::Result<()> {
        match &self.state {
            State::Active => Ok(()),
            State::Reserved { sequence, .. } => Err(super::Denial::new(
                super::DenialClass::ReservationInFlight,
                alloc::format!("sequence {sequence} reservation is still in flight"),
            )),
            State::Poisoned { sequence, reason, .. } => Err(super::Denial::new(
                super::DenialClass::SessionPoisoned,
                alloc::format!("session poisoned at sequence {sequence} ({}); silent retry denied", reason.as_str()),
            )),
        }
    }

    fn verify_active_reservation(&self, token: &ReservationToken) -> super::Result<()> {
        match &self.state {
            State::Reserved {
                sequence,
                request_ref,
                operation,
            } if *sequence == token.sequence
                && request_ref == &token.request_ref
                && *operation == token.operation
                && token.fence == self.active_fence =>
            {
                Ok(())
            }
            State::Poisoned { sequence, reason, .. } => Err(super::Denial::new(
                super::DenialClass::SessionPoisoned,
                alloc::format!("session already poisoned at sequence {sequence} ({})", reason.as_str()),
            )),
            State::Active | State::Reserved { .. } => Err(super::Denial::new(
                super::DenialClass::ReservationMismatch,
                "reservation token does not match the active in-flight reservation",
            )),
        }
    }
}

fn poisoned_outcome(token: ReservationToken, reason: PoisonReason) -> (State, RecordedEffectEntry) {
    let state = State::Poisoned {
        sequence: token.sequence,
        request_ref: token.request_ref.clone(),
        reason,
    };
    let entry = RecordedEffectEntry {
        fence: token.fence,
        sequence: token.sequence,
        operation: token.operation,
        request_ref: token.request_ref,
        outcome: HostcallOutcome::Uncertain { reason },
    };
    (state, entry)
}
