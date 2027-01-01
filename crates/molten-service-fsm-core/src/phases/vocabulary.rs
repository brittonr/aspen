//! The lifecycle vocabulary: entity kinds, states and actions, with their canonical names.

use crate::denial::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
#[octet::sealed_enum]
pub enum EntityKind {
    Actor,
    Service,
    Vat,
    Session,
    Handler,
    Job,
}

impl EntityKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Actor => "actor",
            Self::Service => "service",
            Self::Vat => "vat",
            Self::Session => "session",
            Self::Handler => "handler",
            Self::Job => "job",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
#[octet::sealed_enum]
pub enum State {
    Declared,
    Spawning,
    Starting,
    Ready,
    Degraded,
    Stopping,
    Stopped,
    Failed,
    Restarting,
    Cleaned,
}

impl State {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Declared => "declared",
            Self::Spawning => "spawning",
            Self::Starting => "starting",
            Self::Ready => "ready",
            Self::Degraded => "degraded",
            Self::Stopping => "stopping",
            Self::Stopped => "stopped",
            Self::Failed => "failed",
            Self::Restarting => "restarting",
            Self::Cleaned => "cleaned",
        }
    }

    pub fn from_as_str(value: &str) -> Option<Self> {
        match value {
            "declared" => Some(Self::Declared),
            "spawning" => Some(Self::Spawning),
            "starting" => Some(Self::Starting),
            "ready" => Some(Self::Ready),
            "degraded" => Some(Self::Degraded),
            "stopping" => Some(Self::Stopping),
            "stopped" => Some(Self::Stopped),
            "failed" => Some(Self::Failed),
            "restarting" => Some(Self::Restarting),
            "cleaned" => Some(Self::Cleaned),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
#[octet::sealed_enum]
pub enum Action {
    Spawn,
    Start,
    Ready,
    Degrade,
    Fail,
    Restart,
    Stop,
    Cleanup,
    SupervisorDecision,
}

impl Action {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Spawn => "spawn",
            Self::Start => "start",
            Self::Ready => "ready",
            Self::Degrade => "degrade",
            Self::Fail => "fail",
            Self::Restart => "restart",
            Self::Stop => "stop",
            Self::Cleanup => "cleanup",
            Self::SupervisorDecision => "supervisor-decision",
        }
    }
}

pub(crate) fn parse_entity_kind(value: &str) -> Result<EntityKind> {
    match value {
        "actor" => Ok(EntityKind::Actor),
        "service" => Ok(EntityKind::Service),
        "vat" => Ok(EntityKind::Vat),
        "session" => Ok(EntityKind::Session),
        "handler" => Ok(EntityKind::Handler),
        "job" => Ok(EntityKind::Job),
        _ => Err(ServiceFsmError::Lifecycle(format!("unknown lifecycle entity kind {value}"))),
    }
}

pub(crate) fn parse_state(value: &str) -> Result<State> {
    State::from_as_str(value).ok_or_else(|| ServiceFsmError::Lifecycle(format!("unknown lifecycle state {value}")))
}

pub(crate) fn parse_action(value: &str) -> Result<Action> {
    match value {
        "spawn" => Ok(Action::Spawn),
        "start" => Ok(Action::Start),
        "ready" => Ok(Action::Ready),
        "degrade" => Ok(Action::Degrade),
        "fail" => Ok(Action::Fail),
        "restart" => Ok(Action::Restart),
        "stop" => Ok(Action::Stop),
        "cleanup" => Ok(Action::Cleanup),
        "supervisor-decision" => Ok(Action::SupervisorDecision),
        _ => Err(ServiceFsmError::Lifecycle(format!("unknown lifecycle action {value}"))),
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum TurnFailureKind {
    Panic,
    Denial,
    ValidationFailure,
}

impl TurnFailureKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Panic => "panic",
            Self::Denial => "denial",
            Self::ValidationFailure => "validation-failure",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum RestartStrategy {
    Never,
    OneForOne,
    Bounded,
}

impl RestartStrategy {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Never => "never",
            Self::OneForOne => "one-for-one",
            Self::Bounded => "bounded",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum ServiceAssertionKind {
    Demand,
    Ready,
    Failure,
    Dependency,
    ExposedRef,
    Restart,
    Stop,
}

impl ServiceAssertionKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Demand => "demand",
            Self::Ready => "ready",
            Self::Failure => "failure",
            Self::Dependency => "dependency",
            Self::ExposedRef => "exposed-ref",
            Self::Restart => "restart",
            Self::Stop => "stop",
        }
    }
}
