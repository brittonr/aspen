//! Per-interface low-level `aspen:fabric@1.0.0` hostcall port traits covering all 17 operations
//! across the 6 closed Fabric capability interfaces.
// r[impl molten.wasm_component.official_aspen_sdk]

/// Hard upper bound on `dataspace.query-facts` match count per hostcall.
pub const MAX_QUERY_MATCHES: u32 = 1_024;

/// Host binding for `aspen:fabric/dataspace@1.0.0`.
pub trait DataspacePort {
    fn dataspace_assert_fact(&mut self, assertion: &[u8]) -> Result<alloc::string::String, crate::fault::HostError>;
    fn dataspace_retract_fact(&mut self, assertion_ref: &str) -> Result<(), crate::fault::HostError>;
    fn dataspace_query_facts(
        &mut self,
        pattern: &[u8],
        max_matches: u32,
    ) -> Result<alloc::vec::Vec<alloc::vec::Vec<u8>>, crate::fault::HostError>;
}

/// Host binding for `aspen:fabric/actor@1.0.0`.
pub trait ActorPort {
    fn actor_send(&mut self, target: &str, message: &[u8]) -> Result<alloc::string::String, crate::fault::HostError>;
    fn actor_call(
        &mut self,
        target: &str,
        message: &[u8],
        timeout_ms: u64,
    ) -> Result<alloc::vec::Vec<u8>, crate::fault::HostError>;
    fn actor_self_id(&mut self) -> Result<alloc::string::String, crate::fault::HostError>;
}

/// Host binding for `aspen:fabric/state@1.0.0`.
pub trait StatePort {
    fn state_get(&mut self, key: &str) -> Result<Option<alloc::vec::Vec<u8>>, crate::fault::HostError>;
    fn state_put(&mut self, key: &str, value: &[u8]) -> Result<alloc::string::String, crate::fault::HostError>;
    fn state_delete(&mut self, key: &str) -> Result<bool, crate::fault::HostError>;
    fn state_checkpoint_root(&mut self) -> Result<alloc::string::String, crate::fault::HostError>;
}

/// Host binding for `aspen:fabric/blob@1.0.0`.
pub trait BlobPort {
    fn blob_get(&mut self, object_ref: &str) -> Result<alloc::vec::Vec<u8>, crate::fault::HostError>;
    fn blob_put(&mut self, bytes: &[u8]) -> Result<alloc::string::String, crate::fault::HostError>;
    fn blob_has(&mut self, object_ref: &str) -> Result<bool, crate::fault::HostError>;
}

/// Host binding for `aspen:fabric/time@1.0.0`.
pub trait TimePort {
    fn time_logical_now(&mut self) -> Result<u64, crate::fault::HostError>;
    fn time_schedule_timer(
        &mut self,
        delay_ms: u64,
        payload: &[u8],
    ) -> Result<alloc::string::String, crate::fault::HostError>;
    fn time_cancel_timer(&mut self, timer_ref: &str) -> Result<bool, crate::fault::HostError>;
}

/// Host binding for `aspen:fabric/telemetry@1.0.0`.
pub trait TelemetryPort {
    fn telemetry_emit(&mut self, event_name: &str, attributes: &[u8]) -> Result<(), crate::fault::HostError>;
}

/// Unified host capability bridge combining all six closed `aspen:fabric@1.0.0` interfaces.
pub trait FabricHost: DataspacePort + ActorPort + StatePort + BlobPort + TimePort + TelemetryPort {
    fn fence(&self) -> crate::fault::ExecutionFence;
}
