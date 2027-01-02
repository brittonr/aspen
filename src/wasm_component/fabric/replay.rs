//! Zero-adapter, zero-grant offline replay engine for `molten.wasm.component.fabric.v1`,
//! halting immediately at the exact first divergence on any tampered or drifting effect log.
// r[impl molten.wasm_component.admitted_fabric_effect_world]
// r[impl molten.system_extension.fabric_component_execution]

/// Observed guest hostcall presented during zero-adapter offline replay.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StepInput {
    pub fence: molten_wasm_policy_core::fabric::session::Fence,
    pub sequence: u64,
    pub operation: molten_wasm_policy_core::fabric::Operation,
    pub request_bytes: Vec<u8>,
}

/// Verified outcome replayed from the persisted effect log without invoking any live adapter.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StepOutcome {
    Completed {
        entry: molten_wasm_policy_core::fabric::session::RecordedEffectEntry,
        response_bytes: Vec<u8>,
    },
    Uncertain {
        entry: molten_wasm_policy_core::fabric::session::RecordedEffectEntry,
    },
    Denied {
        class: molten_wasm_policy_core::fabric::DenialClass,
    },
}

/// Offline replay session holding zero live effect adapters and zero authority grants.
pub struct OfflineSession {
    active_fence: molten_wasm_policy_core::fabric::session::Fence,
    max_single_hostcall_bytes: u64,
    recorded_log: Vec<super::ports::PersistedEffectRecord>,
    cursor_index: usize,
}

impl OfflineSession {
    pub fn new(
        active_fence: molten_wasm_policy_core::fabric::session::Fence,
        limits: molten_wasm_policy_core::fabric::budget::Limits,
        recorded_log: Vec<super::ports::PersistedEffectRecord>,
    ) -> molten_wasm_policy_core::fabric::Result<Self> {
        limits.validate()?;
        Ok(Self {
            active_fence,
            max_single_hostcall_bytes: limits.max_single_hostcall_bytes,
            recorded_log,
            cursor_index: 0,
        })
    }

    pub const fn active_fence(&self) -> molten_wasm_policy_core::fabric::session::Fence {
        self.active_fence
    }

    pub const fn environment(&self) -> molten_wasm_policy_core::fabric::session::replay::Environment {
        molten_wasm_policy_core::fabric::session::replay::Environment {
            live_adapter_count: 0,
            authority_grant_count: 0,
        }
    }

    pub fn remaining_steps(&self) -> molten_wasm_policy_core::fabric::Result<u64> {
        let remaining = self.recorded_log.len().saturating_sub(self.cursor_index);
        u64::try_from(remaining).map_err(|_| {
            molten_wasm_policy_core::fabric::Denial::new(
                molten_wasm_policy_core::fabric::DenialClass::ReplayDivergence,
                "remaining offline replay count overflow",
            )
        })
    }

    /// Replays one hostcall step strictly from the persisted log, verifying canonical request
    /// and response integrity and halting at the exact first divergence.
    pub fn replay_step(&mut self, input: &StepInput) -> molten_wasm_policy_core::fabric::Result<StepOutcome> {
        let env = self.environment();
        let observed_request_ref = molten_wasm_policy_core::fabric::session::replay::validate_canonical_output(
            &input.request_bytes,
            self.max_single_hostcall_bytes,
        )?;
        let Some(recorded) = self.recorded_log.get(self.cursor_index) else {
            return Err(molten_wasm_policy_core::fabric::Denial::new(
                molten_wasm_policy_core::fabric::DenialClass::ReplayDivergence,
                format!(
                    "first divergence at sequence {} field sequence: replay emitted extra hostcall past log end",
                    input.sequence
                ),
            ));
        };
        let observed_outcome = reverify_recorded_outcome(recorded, self.max_single_hostcall_bytes)?;
        let observed_entry = molten_wasm_policy_core::fabric::session::RecordedEffectEntry {
            fence: input.fence,
            sequence: input.sequence,
            operation: input.operation,
            request_ref: observed_request_ref,
            outcome: observed_outcome,
        };
        molten_wasm_policy_core::fabric::session::replay::verify_offline_step(env, &recorded.entry, &observed_entry)?;
        let expected_request_ref =
            molten_preserves_core::identity::ContentRef::of_bytes(&recorded.request_bytes).into_string();
        if expected_request_ref != recorded.entry.request_ref {
            return Err(molten_wasm_policy_core::fabric::Denial::new(
                molten_wasm_policy_core::fabric::DenialClass::ReplayDivergence,
                format!(
                    "first divergence at sequence {} field request_ref: persisted request bytes were tampered",
                    recorded.entry.sequence
                ),
            ));
        }
        self.cursor_index = self.cursor_index.checked_add(1).ok_or_else(|| {
            molten_wasm_policy_core::fabric::Denial::new(
                molten_wasm_policy_core::fabric::DenialClass::ReplayDivergence,
                "offline replay cursor overflow",
            )
        })?;
        debug_assert!(self.cursor_index <= self.recorded_log.len());
        debug_assert_eq!(expected_request_ref, recorded.entry.request_ref);
        match &recorded.entry.outcome {
            molten_wasm_policy_core::fabric::session::HostcallOutcome::Completed { response_ref: _ } => {
                let bytes = recorded.response_bytes.clone().ok_or_else(|| {
                    molten_wasm_policy_core::fabric::Denial::new(
                        molten_wasm_policy_core::fabric::DenialClass::ReplayDivergence,
                        format!(
                            "first divergence at sequence {} field outcome: completed record missing response bytes",
                            recorded.entry.sequence
                        ),
                    )
                })?;
                Ok(StepOutcome::Completed {
                    entry: recorded.entry.clone(),
                    response_bytes: bytes,
                })
            }
            molten_wasm_policy_core::fabric::session::HostcallOutcome::Uncertain { reason: _ } => {
                Ok(StepOutcome::Uncertain {
                    entry: recorded.entry.clone(),
                })
            }
            molten_wasm_policy_core::fabric::session::HostcallOutcome::Denied { class } => {
                Ok(StepOutcome::Denied { class: *class })
            }
        }
    }

    /// Verifies that every recorded effect log entry was consumed during offline replay.
    pub fn verify_complete(&self) -> molten_wasm_policy_core::fabric::Result<()> {
        if self.cursor_index != self.recorded_log.len() {
            let next_sequence = self.recorded_log.get(self.cursor_index).map_or(0, |record| record.entry.sequence);
            return Err(molten_wasm_policy_core::fabric::Denial::new(
                molten_wasm_policy_core::fabric::DenialClass::ReplayDivergence,
                format!(
                    "first divergence at sequence {next_sequence} field sequence: unconsumed recorded entries remain"
                ),
            ));
        }
        Ok(())
    }
}

fn reverify_recorded_outcome(
    recorded: &super::ports::PersistedEffectRecord,
    max_single_hostcall_bytes: u64,
) -> molten_wasm_policy_core::fabric::Result<molten_wasm_policy_core::fabric::session::HostcallOutcome> {
    match &recorded.entry.outcome {
        molten_wasm_policy_core::fabric::session::HostcallOutcome::Completed { response_ref: _ } => {
            let Some(bytes) = recorded.response_bytes.as_deref() else {
                return Err(molten_wasm_policy_core::fabric::Denial::new(
                    molten_wasm_policy_core::fabric::DenialClass::ReplayDivergence,
                    format!(
                        "first divergence at sequence {} field outcome: missing persisted response bytes",
                        recorded.entry.sequence
                    ),
                ));
            };
            let recomputed_ref = molten_wasm_policy_core::fabric::session::replay::validate_canonical_output(
                bytes,
                max_single_hostcall_bytes,
            )
            .map_err(|_| {
                molten_wasm_policy_core::fabric::Denial::new(
                    molten_wasm_policy_core::fabric::DenialClass::ReplayDivergence,
                    format!(
                        "first divergence at sequence {} field outcome: tampered non-canonical response bytes",
                        recorded.entry.sequence
                    ),
                )
            })?;
            Ok(molten_wasm_policy_core::fabric::session::HostcallOutcome::Completed {
                response_ref: recomputed_ref,
            })
        }
        molten_wasm_policy_core::fabric::session::HostcallOutcome::Denied { class } => {
            Ok(molten_wasm_policy_core::fabric::session::HostcallOutcome::Denied { class: *class })
        }
        molten_wasm_policy_core::fabric::session::HostcallOutcome::Uncertain { reason } => {
            Ok(molten_wasm_policy_core::fabric::session::HostcallOutcome::Uncertain { reason: *reason })
        }
    }
}
