//! Closed interface and operation vocabulary for the six `aspen:fabric@1.0.0` capability surfaces.
// r[impl molten.wasm_component.admitted_fabric_effect_world]

/// Closed set of six capability interfaces exposed by `aspen:fabric@1.0.0`.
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
#[serde(rename_all = "kebab-case")]
#[octet::sealed_enum]
pub enum Interface {
    Dataspace,
    Actor,
    State,
    Blob,
    Time,
    Telemetry,
}

impl Interface {
    pub const ALL: [Self; 6] = [
        Self::Dataspace,
        Self::Actor,
        Self::State,
        Self::Blob,
        Self::Time,
        Self::Telemetry,
    ];

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Dataspace => "dataspace",
            Self::Actor => "actor",
            Self::State => "state",
            Self::Blob => "blob",
            Self::Time => "time",
            Self::Telemetry => "telemetry",
        }
    }

    pub const fn wit_import(self) -> &'static str {
        match self {
            Self::Dataspace => "aspen:fabric/dataspace@1.0.0",
            Self::Actor => "aspen:fabric/actor@1.0.0",
            Self::State => "aspen:fabric/state@1.0.0",
            Self::Blob => "aspen:fabric/blob@1.0.0",
            Self::Time => "aspen:fabric/time@1.0.0",
            Self::Telemetry => "aspen:fabric/telemetry@1.0.0",
        }
    }

    pub const fn resource_prefix(self) -> &'static str {
        match self {
            Self::Dataspace => "molten://dataspace/",
            Self::Actor => "molten://actor/",
            Self::State => "molten://state/",
            Self::Blob => "molten://blob/",
            Self::Time => "molten://time/",
            Self::Telemetry => "molten://telemetry/",
        }
    }
}

/// Closed set of seventeen operations across the six `aspen:fabric@1.0.0` capability interfaces.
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
#[serde(rename_all = "kebab-case")]
#[octet::sealed_enum]
pub enum Operation {
    DataspaceAssert,
    DataspaceRetract,
    DataspaceQuery,
    ActorSend,
    ActorCall,
    ActorSelfId,
    StateGet,
    StatePut,
    StateDelete,
    StateCheckpointRoot,
    BlobGet,
    BlobPut,
    BlobHas,
    TimeLogicalNow,
    TimeScheduleTimer,
    TimeCancelTimer,
    TelemetryEmit,
}

impl Operation {
    pub const ALL: [Self; 17] = [
        Self::DataspaceAssert,
        Self::DataspaceRetract,
        Self::DataspaceQuery,
        Self::ActorSend,
        Self::ActorCall,
        Self::ActorSelfId,
        Self::StateGet,
        Self::StatePut,
        Self::StateDelete,
        Self::StateCheckpointRoot,
        Self::BlobGet,
        Self::BlobPut,
        Self::BlobHas,
        Self::TimeLogicalNow,
        Self::TimeScheduleTimer,
        Self::TimeCancelTimer,
        Self::TelemetryEmit,
    ];

    pub const fn interface(self) -> Interface {
        match self {
            Self::DataspaceAssert | Self::DataspaceRetract | Self::DataspaceQuery => Interface::Dataspace,
            Self::ActorSend | Self::ActorCall | Self::ActorSelfId => Interface::Actor,
            Self::StateGet | Self::StatePut | Self::StateDelete | Self::StateCheckpointRoot => Interface::State,
            Self::BlobGet | Self::BlobPut | Self::BlobHas => Interface::Blob,
            Self::TimeLogicalNow | Self::TimeScheduleTimer | Self::TimeCancelTimer => Interface::Time,
            Self::TelemetryEmit => Interface::Telemetry,
        }
    }

    pub const fn effect_id(self) -> &'static str {
        match self {
            Self::DataspaceAssert => "dataspace.assert",
            Self::DataspaceRetract => "dataspace.retract",
            Self::DataspaceQuery => "dataspace.query",
            Self::ActorSend => "actor.send",
            Self::ActorCall => "actor.call",
            Self::ActorSelfId => "actor.self-id",
            Self::StateGet => "state.get",
            Self::StatePut => "state.put",
            Self::StateDelete => "state.delete",
            Self::StateCheckpointRoot => "state.checkpoint-root",
            Self::BlobGet => "blob.get",
            Self::BlobPut => "blob.put",
            Self::BlobHas => "blob.has",
            Self::TimeLogicalNow => "time.logical-now",
            Self::TimeScheduleTimer => "time.schedule-timer",
            Self::TimeCancelTimer => "time.cancel-timer",
            Self::TelemetryEmit => "telemetry.emit",
        }
    }

    pub const fn ucan_ability(self) -> &'static str {
        match self {
            Self::DataspaceAssert => "dataspace/assert",
            Self::DataspaceRetract => "dataspace/retract",
            Self::DataspaceQuery => "dataspace/query",
            Self::ActorSend => "actor/send",
            Self::ActorCall => "actor/call",
            Self::ActorSelfId => "actor/self-id",
            Self::StateGet => "state/get",
            Self::StatePut => "state/put",
            Self::StateDelete => "state/delete",
            Self::StateCheckpointRoot => "state/checkpoint-root",
            Self::BlobGet => "blob/get",
            Self::BlobPut => "blob/put",
            Self::BlobHas => "blob/has",
            Self::TimeLogicalNow => "time/logical-now",
            Self::TimeScheduleTimer => "time/schedule-timer",
            Self::TimeCancelTimer => "time/cancel-timer",
            Self::TelemetryEmit => "telemetry/emit",
        }
    }

    pub const fn is_effectful(self) -> bool {
        match self {
            Self::DataspaceAssert
            | Self::DataspaceRetract
            | Self::ActorSend
            | Self::ActorCall
            | Self::StatePut
            | Self::StateDelete
            | Self::BlobPut
            | Self::TimeScheduleTimer
            | Self::TimeCancelTimer
            | Self::TelemetryEmit => true,
            Self::DataspaceQuery
            | Self::ActorSelfId
            | Self::StateGet
            | Self::StateCheckpointRoot
            | Self::BlobGet
            | Self::BlobHas
            | Self::TimeLogicalNow => false,
        }
    }

    pub fn parse_effect_id(effect_id: &str) -> Option<Self> {
        match effect_id {
            "dataspace.assert" => Some(Self::DataspaceAssert),
            "dataspace.retract" => Some(Self::DataspaceRetract),
            "dataspace.query" => Some(Self::DataspaceQuery),
            "actor.send" => Some(Self::ActorSend),
            "actor.call" => Some(Self::ActorCall),
            "actor.self-id" => Some(Self::ActorSelfId),
            "state.get" => Some(Self::StateGet),
            "state.put" => Some(Self::StatePut),
            "state.delete" => Some(Self::StateDelete),
            "state.checkpoint-root" => Some(Self::StateCheckpointRoot),
            "blob.get" => Some(Self::BlobGet),
            "blob.put" => Some(Self::BlobPut),
            "blob.has" => Some(Self::BlobHas),
            "time.logical-now" => Some(Self::TimeLogicalNow),
            "time.schedule-timer" => Some(Self::TimeScheduleTimer),
            "time.cancel-timer" => Some(Self::TimeCancelTimer),
            "telemetry.emit" => Some(Self::TelemetryEmit),
            _ => None,
        }
    }
}
