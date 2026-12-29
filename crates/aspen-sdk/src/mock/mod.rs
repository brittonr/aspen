//! Deterministic `#![no_std]` in-memory [`crate::bridge::FabricHost`] for guest unit and parity
//! testing.
// r[impl molten.wasm_component.official_aspen_sdk]

mod ports;

/// Maximum entries retained in each in-memory store table.
pub const MAX_IN_MEMORY_ENTRIES: usize = 1_024;
/// Maximum recorded outbound actor messages or telemetry events.
pub const MAX_IN_MEMORY_EVENTS: usize = 1_024;

/// Recorded outbound `actor.send` or `actor.call` envelope.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RecordedMessage {
    pub target: alloc::string::String,
    pub payload: alloc::vec::Vec<u8>,
    pub timeout_ms: Option<u64>,
}

/// Recorded `telemetry.emit` event.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RecordedTelemetry {
    pub event_name: alloc::string::String,
    pub attributes: alloc::vec::Vec<u8>,
}

/// Deterministic bounded in-memory implementation of all 17 `aspen:fabric@1.0.0` operations.
#[derive(Clone, Debug)]
pub struct InMemoryFabricHost {
    pub(crate) actor_id: alloc::string::String,
    pub(crate) fence: crate::fault::ExecutionFence,
    pub(crate) logical_now_ms: u64,
    pub(crate) assertions: alloc::collections::BTreeMap<alloc::string::String, alloc::vec::Vec<u8>>,
    pub(crate) kv_state: alloc::collections::BTreeMap<alloc::string::String, alloc::vec::Vec<u8>>,
    pub(crate) blobs: alloc::collections::BTreeMap<alloc::string::String, alloc::vec::Vec<u8>>,
    pub(crate) timers: alloc::collections::BTreeMap<alloc::string::String, (u64, alloc::vec::Vec<u8>)>,
    pub(crate) sent_messages: alloc::vec::Vec<RecordedMessage>,
    pub(crate) telemetry_events: alloc::vec::Vec<RecordedTelemetry>,
    pub(crate) canned_call_reply: Option<alloc::vec::Vec<u8>>,
    pub(crate) next_injected_fault: Option<crate::fault::HostError>,
}

impl InMemoryFabricHost {
    #[must_use]
    pub fn new(actor_id: impl Into<alloc::string::String>, logical_now_ms: u64) -> Self {
        Self {
            actor_id: actor_id.into(),
            fence: crate::fault::ExecutionFence {
                generation: 1,
                incarnation: 1,
                sequence: 0,
            },
            logical_now_ms,
            assertions: alloc::collections::BTreeMap::new(),
            kv_state: alloc::collections::BTreeMap::new(),
            blobs: alloc::collections::BTreeMap::new(),
            timers: alloc::collections::BTreeMap::new(),
            sent_messages: alloc::vec::Vec::new(),
            telemetry_events: alloc::vec::Vec::new(),
            canned_call_reply: None,
            next_injected_fault: None,
        }
    }

    pub fn set_call_reply(&mut self, canonical_reply: alloc::vec::Vec<u8>) {
        self.canned_call_reply = Some(canonical_reply);
    }

    pub fn inject_next_fault(&mut self, error: crate::fault::HostError) {
        self.next_injected_fault = Some(error);
    }

    pub fn advance_clock_ms(&mut self, delta_ms: u64) {
        self.logical_now_ms = self.logical_now_ms.saturating_add(delta_ms);
    }

    #[must_use]
    pub fn sent_messages(&self) -> &[RecordedMessage] {
        &self.sent_messages
    }

    #[must_use]
    pub fn telemetry_events(&self) -> &[RecordedTelemetry] {
        &self.telemetry_events
    }

    #[must_use]
    pub fn assertion_count(&self) -> u32 {
        self.assertions.keys().fold(0_u32, |acc, _| acc.saturating_add(1))
    }

    #[must_use]
    pub fn timer_count(&self) -> u32 {
        self.timers.keys().fold(0_u32, |acc, _| acc.saturating_add(1))
    }

    pub(crate) fn begin_call(&mut self) -> Result<(), crate::fault::HostError> {
        self.fence.sequence = self.fence.sequence.saturating_add(1);
        if let Some(fault) = self.next_injected_fault.take() {
            return Err(fault);
        }
        Ok(())
    }

    pub(crate) fn compute_state_root(&self) -> Result<alloc::string::String, crate::fault::HostError> {
        let mut digest = molten_preserves_core::identity::domain_ref("aspen-sdk.in-memory-state-root.v1", &[]);
        for (key, value) in &self.kv_state {
            let entry = molten_preserves_core::build::record("state-entry", alloc::vec![
                molten_preserves_core::build::string(digest.as_str()),
                molten_preserves_core::build::string(key),
                molten_preserves_core::model::PackedValue::ByteString(value.clone()),
            ]);
            digest = molten_preserves_core::identity::domain_value_ref("aspen-sdk.in-memory-state-root.v1", &entry);
        }
        Ok(digest.into_string())
    }
}
