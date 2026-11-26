//! The closed cause vocabulary of a committed turn.
//!
//! The cause comes from the transition input. It is never derived from a wall clock, and an
//! unknown or absent cause fails validation.

use molten_preserves_core::build::record;
use molten_preserves_core::build::string;
use molten_preserves_core::build::u64_value;
use molten_preserves_core::model::PackedValue;

const CAUSE_LABEL: &str = "runtime-turn-cause-v1";

/// The largest external cause description, in bytes.
pub const MAX_CAUSE_DESCRIPTION_BYTES: usize = 256;

/// The release reason of a linked task.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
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
}

/// The closed cause vocabulary of a committed turn.
// r[impl molten.runtime_spine.turn_causality]
#[derive(Debug, Clone, PartialEq, Eq)]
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
}

impl RuntimeTurnCause {
    pub const fn as_str(&self) -> &'static str {
        match self {
            Self::PriorTurn { .. } => "prior-turn",
            Self::Cleanup => "cleanup",
            Self::LinkedTaskRelease { .. } => "linked-task-release",
            Self::PeriodicActivation { .. } => "periodic-activation",
            Self::Delay { .. } => "delay",
            Self::External { .. } => "external",
        }
    }

    /// The external cause for an input outside the runtime model.
    pub fn external(description: &str) -> Self {
        Self::External {
            description: description.to_string(),
        }
    }

    /// The canonical cause record.
    pub fn to_value(&self) -> PackedValue {
        let mut fields = vec![string(self.as_str())];
        match self {
            Self::PriorTurn { turn_ref } => fields.push(string(turn_ref)),
            Self::Cleanup => {}
            Self::LinkedTaskRelease { task_ref, reason } => {
                fields.push(string(task_ref));
                fields.push(string(reason.as_str()));
            }
            Self::PeriodicActivation { period_ticks } => fields.push(u64_value(*period_ticks)),
            Self::Delay {
                causing_turn_ref,
                amount_ticks,
            } => {
                fields.push(string(causing_turn_ref));
                fields.push(u64_value(*amount_ticks));
            }
            Self::External { description } => fields.push(string(description)),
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
        if fields.len() != arity {
            let field_count = fields.len();
            return Err(RuntimeCauseIssue::MalformedCause(format!(
                "the {kind} cause has {field_count} fields, expected {arity}"
            )));
        }
        decode_cause(kind, fields)
    }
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
