//! The closed cause vocabulary of a committed turn.
//!
//! The cause comes from the transition input. It is never derived from a wall clock, and an
//! unknown or absent cause fails validation.

use molten_preserves_core::build::*;
use molten_preserves_core::model::*;

use super::provenance::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

const CAUSE_LABEL: &str = "runtime-turn-cause-v1";

/// The largest external cause description, in bytes.
pub const MAX_CAUSE_DESCRIPTION_BYTES: usize = 256;

/// The release reason of a linked task.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum TaskReleaseReason {
    Cancelled,
    Normal,
}

impl TaskReleaseReason {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Cancelled => "cancelled",
            Self::Normal => "normal",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "cancelled" => Some(Self::Cancelled),
            "normal" => Some(Self::Normal),
            _ => None,
        }
    }
}

/// Why a turn cause was refused.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RuntimeCauseIssue {
    MalformedCause(String),
    UnknownCause(String),
    UnknownReleaseReason(String),
    DescriptionTooLong { actual: usize, maximum: usize },
    EmptyActorIncarnation,
    ActorIncarnationTooLong { maximum: u32 },
    MalformedActorIncarnation(String),
    InvalidCausalParentRefLength { expected: u32 },
    MalformedCausalParentRef(String),
    ZeroCausalParentRef,
    EmptyCausalIndex,
    NestedCausalIndex,
    InvalidW3cTraceParent,
}

/// The closed cause vocabulary of a committed turn.
// r[impl molten.runtime_spine.turn_causality]
// r[impl molten.runtime_spine.causal_index_and_live_capsule_capture]
#[derive(Debug, Clone, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum RuntimeTurnCause {
    /// The turn that released this work, by turn ref.
    PriorTurn { turn_ref: String },
    /// The automatic retraction of an owner's outstanding assertions.
    Cleanup,
    /// A linked task released by ref, with the reason it ended.
    LinkedTaskRelease {
        task_ref: String,
        reason: TaskReleaseReason,
    },
    /// A declared periodic activation.
    PeriodicActivation { period_ticks: u64 },
    /// A delayed turn, naming the causing turn and the amount that expired.
    Delay {
        causing_turn_ref: String,
        amount_ticks: u64,
    },
    /// An input outside the runtime model, with a bounded description.
    External { description: String },
    /// Any closed turn cause bound to an actor incarnation and/or cross-node `CausalParentRef`.
    Indexed(Box<IndexedTurnCause>),
}

impl RuntimeTurnCause {
    pub fn as_str(&self) -> &'static str {
        base_cause_str(self.base_cause())
    }

    /// The external cause for an input outside the runtime model.
    pub fn external(description: &str) -> Self {
        Self::External {
            description: description.to_string(),
        }
    }

    /// Bind optional actor incarnation and cross-node causal parent metadata onto this cause.
    pub fn with_causal_index(
        self,
        actor_incarnation: Option<ActorIncarnation>,
        causal_parent_ref: Option<CausalParentRef>,
    ) -> Result<Self, RuntimeCauseIssue> {
        let base = match self {
            Self::Indexed(indexed) => indexed.base_cause().clone(),
            other => other,
        };
        let index = TurnCausalIndex {
            actor_incarnation,
            causal_parent_ref,
        };
        if index.is_empty() {
            return Ok(base);
        }
        Ok(Self::Indexed(Box::new(IndexedTurnCause::new(base, index)?)))
    }

    /// Attach or replace the actor incarnation identity on this cause.
    pub fn with_actor_incarnation(self, actor_incarnation: ActorIncarnation) -> Result<Self, RuntimeCauseIssue> {
        let existing_parent = self.causal_parent_ref();
        self.with_causal_index(Some(actor_incarnation), existing_parent)
    }

    /// Attach or replace the cross-node causal parent ref on this cause.
    pub fn with_causal_parent_ref(self, causal_parent_ref: CausalParentRef) -> Result<Self, RuntimeCauseIssue> {
        let existing_incarnation = self.actor_incarnation().cloned();
        self.with_causal_index(existing_incarnation, Some(causal_parent_ref))
    }

    /// Underlying closed cause without causal index metadata.
    pub fn base_cause(&self) -> &Self {
        match self {
            Self::Indexed(indexed) => indexed.base_cause(),
            other => other,
        }
    }

    /// Optional actor incarnation bound to this cause.
    pub fn actor_incarnation(&self) -> Option<&ActorIncarnation> {
        self.causal_index().and_then(|index| index.actor_incarnation.as_ref())
    }

    /// Optional cross-node 32-byte causal parent reference bound to this cause.
    pub fn causal_parent_ref(&self) -> Option<CausalParentRef> {
        self.causal_index().and_then(|index| index.causal_parent_ref)
    }

    /// Optional causal index bundle attached to this cause.
    pub fn causal_index(&self) -> Option<&TurnCausalIndex> {
        match self {
            Self::Indexed(indexed) => Some(indexed.index()),
            Self::PriorTurn { .. }
            | Self::Cleanup
            | Self::LinkedTaskRelease { .. }
            | Self::PeriodicActivation { .. }
            | Self::Delay { .. }
            | Self::External { .. } => None,
        }
    }

    /// The canonical cause record.
    pub fn to_value(&self) -> PackedValue {
        let mut fields = base_cause_fields(self.base_cause());
        if let Some(incarnation) = self.actor_incarnation() {
            fields.push(incarnation.to_value());
        }
        if let Some(parent_ref) = self.causal_parent_ref() {
            fields.push(parent_ref.to_value());
        }
        record(CAUSE_LABEL, fields)
    }

    /// Decode one cause record. An absent or unknown cause is refused.
    pub fn from_value(value: &PackedValue) -> Result<Self, RuntimeCauseIssue> {
        let fields = crate::packed::symbol_record_any(value, CAUSE_LABEL)
            .ok_or_else(|| malformed("the turn cause record is malformed"))?;
        let kind = fields
            .first()
            .and_then(PackedValue::as_str)
            .ok_or_else(|| malformed("the turn cause kind is unreadable"))?;
        let arity = cause_arity(kind)?;
        if fields.len() < arity {
            let field_count = fields.len();
            return Err(RuntimeCauseIssue::MalformedCause(format!(
                "the {kind} cause has {field_count} fields, expected {arity}"
            )));
        }
        let base = decode_cause(kind, &fields[..arity])?;
        if fields.len() == arity {
            return Ok(base);
        }
        let index = decode_trailing_causal_index(&fields[arity..])?;
        debug_assert!(fields.len() > arity);
        debug_assert!(!index.is_empty());
        Ok(Self::Indexed(Box::new(IndexedTurnCause::new(base, index)?)))
    }
}

fn base_cause_str(cause: &RuntimeTurnCause) -> &'static str {
    match cause {
        RuntimeTurnCause::PriorTurn { .. } => "prior-turn",
        RuntimeTurnCause::Cleanup => "cleanup",
        RuntimeTurnCause::LinkedTaskRelease { .. } => "linked-task-release",
        RuntimeTurnCause::PeriodicActivation { .. } => "periodic-activation",
        RuntimeTurnCause::Delay { .. } => "delay",
        RuntimeTurnCause::External { .. } | RuntimeTurnCause::Indexed(_) => "external",
    }
}

fn base_cause_fields(cause: &RuntimeTurnCause) -> Vec<PackedValue> {
    let mut fields = vec![string(base_cause_str(cause))];
    match cause {
        RuntimeTurnCause::PriorTurn { turn_ref } => fields.push(string(turn_ref)),
        RuntimeTurnCause::Cleanup | RuntimeTurnCause::Indexed(_) => {}
        RuntimeTurnCause::LinkedTaskRelease { task_ref, reason } => {
            fields.extend([string(task_ref), string(reason.as_str())]);
        }
        RuntimeTurnCause::PeriodicActivation { period_ticks } => fields.push(u64_value(*period_ticks)),
        RuntimeTurnCause::Delay {
            causing_turn_ref,
            amount_ticks,
        } => fields.extend([string(causing_turn_ref), u64_value(*amount_ticks)]),
        RuntimeTurnCause::External { description } => fields.push(string(description)),
    }
    fields
}

fn malformed(message: &str) -> RuntimeCauseIssue {
    RuntimeCauseIssue::MalformedCause(message.to_string())
}

fn cause_arity(kind: &str) -> Result<usize, RuntimeCauseIssue> {
    match kind {
        "prior-turn" | "periodic-activation" | "external" => Ok(2),
        "cleanup" => Ok(1),
        "linked-task-release" | "delay" => Ok(3),
        other => Err(RuntimeCauseIssue::UnknownCause(other.to_string())),
    }
}

fn argument(fields: &[PackedValue], index: usize) -> Result<String, RuntimeCauseIssue> {
    fields
        .get(index)
        .and_then(PackedValue::as_str)
        .map(str::to_string)
        .ok_or_else(|| malformed("the turn cause argument is unreadable"))
}

fn number(fields: &[PackedValue], index: usize) -> Result<u64, RuntimeCauseIssue> {
    fields
        .get(index)
        .and_then(crate::packed::as_u64)
        .and_then(Result::ok)
        .ok_or_else(|| malformed("the turn cause number is unreadable"))
}

fn decode_cause(kind: &str, fields: &[PackedValue]) -> Result<RuntimeTurnCause, RuntimeCauseIssue> {
    match kind {
        "prior-turn" => Ok(RuntimeTurnCause::PriorTurn {
            turn_ref: argument(fields, 1)?,
        }),
        "cleanup" => Ok(RuntimeTurnCause::Cleanup),
        "linked-task-release" => {
            let reason = argument(fields, 2)?;
            let reason = TaskReleaseReason::parse(&reason).ok_or(RuntimeCauseIssue::UnknownReleaseReason(reason))?;
            Ok(RuntimeTurnCause::LinkedTaskRelease {
                task_ref: argument(fields, 1)?,
                reason,
            })
        }
        "periodic-activation" => Ok(RuntimeTurnCause::PeriodicActivation {
            period_ticks: number(fields, 1)?,
        }),
        "delay" => Ok(RuntimeTurnCause::Delay {
            causing_turn_ref: argument(fields, 1)?,
            amount_ticks: number(fields, 2)?,
        }),
        "external" => external_cause(argument(fields, 1)?),
        other => Err(RuntimeCauseIssue::UnknownCause(other.to_string())),
    }
}

fn external_cause(description: String) -> Result<RuntimeTurnCause, RuntimeCauseIssue> {
    if description.len() > MAX_CAUSE_DESCRIPTION_BYTES {
        return Err(RuntimeCauseIssue::DescriptionTooLong {
            actual: description.len(),
            maximum: MAX_CAUSE_DESCRIPTION_BYTES,
        });
    }
    Ok(RuntimeTurnCause::External { description })
}
