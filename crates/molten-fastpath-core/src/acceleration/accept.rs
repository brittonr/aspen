//! Replica-side fast acceptance: one ordered acceptance log per acceleration view and base view.
//!
//! The log ports `Accept` and `Acknowledged` of `verification/tla/ConsensusFastPath.tla`. Every
//! command that reaches the replica takes the next command position, whether or not it is
//! acknowledged, because the log is the replica's proposal order and its recovery report. An
//! acknowledgement names the command's position and its whole view-local prefix, so a coordinator
//! counts only acknowledgements of one position behind one prefix. The bound conflict classifier
//! and the in-flight bound decide whether a command is acknowledged or withheld; they never skip a
//! position.
//!
//! Durability is a precondition of the API. [`AcceptanceLog::stage`] returns the
//! [`AcceptanceRecord`] the shell must write durably; only a [`PersistedAcceptance`] carrying that
//! exact record and the durability port's write reference reaches [`AcceptanceLog::accept`], the
//! sole producer of acknowledgements. Acknowledging before the write is durable would let a
//! restart drop a fast-committed command below the recovery threshold.

/// The replica, views, conflict contract, and in-flight bound of one acceptance log.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AcceptanceScope {
    pub replica_id: alloc::string::String,
    pub acceleration_view: u64,
    pub base_view: u64,
    pub contract: crate::acceleration::charter::ConflictClassifierContract,
    /// `ResourceEnvelope::max_inflight_fast_attempts`: a command is acknowledged only while fewer
    /// than this many accepted commands of the view are uncommitted.
    pub inflight_bound: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WithholdCause {
    Conflict,
    Fallback(crate::acceleration::charter::FallbackCause),
}

/// Whether the accepted command is fast-acknowledged; a withheld one still takes its position.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum AcknowledgementDecision {
    Acknowledge,
    Withhold(WithholdCause),
}

/// The record the shell must persist before the acceptance takes effect.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AcceptanceRecord {
    pub replica_id: alloc::string::String,
    pub acceleration_view: u64,
    pub base_view: u64,
    /// One-based command position: the installed recovered prefix, then the view-local order.
    pub position: usize,
    pub operation: crate::quorate::OperationIdentity,
    pub command: crate::acceleration::charter::BoundCommand,
    pub decision: AcknowledgementDecision,
}

/// The shell's statement that `record` is durable, with the durability port's write reference.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PersistedAcceptance {
    pub record: AcceptanceRecord,
    pub durability_ref: alloc::string::String,
}

/// A fast acknowledgement with the position and view-local prefix it acknowledges.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PositionedAcknowledgement {
    pub acknowledgement: crate::quorate::FastAcknowledgement,
    pub position: usize,
    pub prefix: alloc::vec::Vec<crate::quorate::OperationIdentity>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum Acceptance {
    Acknowledged(alloc::boxed::Box<PositionedAcknowledgement>),
    Withheld { position: usize, cause: WithholdCause },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
#[octet::sealed_enum]
pub enum AcceptanceIssue {
    AlreadyAccepted,
    CommandMismatch,
    /// The persisted acceptance carries no durability reference.
    NotDurable,
    /// A pause or install named a view that is not the next one.
    ViewMismatch,
    Paused,
    /// The persisted record is not the one the log stages now.
    StaleRecord,
}

impl core::fmt::Display for AcceptanceIssue {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        formatter.write_str(match self {
            Self::AlreadyAccepted => "already-accepted",
            Self::CommandMismatch => "command-mismatch",
            Self::NotDurable => "not-durable",
            Self::ViewMismatch => "view-mismatch",
            Self::Paused => "paused",
            Self::StaleRecord => "stale-record",
        })
    }
}

impl core::error::Error for AcceptanceIssue {}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Entry {
    operation: crate::quorate::OperationIdentity,
    command: crate::acceleration::charter::BoundCommand,
    is_committed: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AcceptanceLog {
    scope: AcceptanceScope,
    installed: alloc::vec::Vec<crate::quorate::OperationIdentity>,
    entries: alloc::vec::Vec<Entry>,
    is_paused: bool,
}

impl AcceptanceLog {
    /// Open the log of a normal view that starts from the installed recovered order.
    pub fn open(scope: AcceptanceScope, installed: alloc::vec::Vec<crate::quorate::OperationIdentity>) -> Self {
        Self {
            scope,
            installed,
            entries: alloc::vec::Vec::new(),
            is_paused: false,
        }
    }

    pub fn scope(&self) -> &AcceptanceScope {
        &self.scope
    }

    /// The whole acceptance order by command position.
    pub fn accepted(&self) -> alloc::vec::Vec<crate::quorate::OperationIdentity> {
        self.installed.iter().chain(self.entries.iter().map(|entry| &entry.operation)).cloned().collect()
    }

    /// The record the shell must persist before [`Self::accept`] admits `operation`.
    // r[impl molten.consensus.fast_path_acceleration.recovery]
    pub fn stage(
        &self,
        operation: &crate::quorate::OperationIdentity,
        command: &crate::acceleration::charter::BoundCommand,
    ) -> Result<AcceptanceRecord, AcceptanceIssue> {
        if self.is_paused {
            return Err(AcceptanceIssue::Paused);
        }
        if operation.command_ref != command.command_ref {
            return Err(AcceptanceIssue::CommandMismatch);
        }
        let is_known =
            self.installed.contains(operation) || self.entries.iter().any(|entry| entry.operation == *operation);
        if is_known {
            return Err(AcceptanceIssue::AlreadyAccepted);
        }
        Ok(AcceptanceRecord {
            replica_id: self.scope.replica_id.clone(),
            acceleration_view: self.scope.acceleration_view,
            base_view: self.scope.base_view,
            position: self.installed.len().saturating_add(self.entries.len()).saturating_add(1),
            operation: operation.clone(),
            command: command.clone(),
            decision: self.decide(command),
        })
    }

    /// Append a durably persisted record and acknowledge it unless its decision withholds.
    // r[impl molten.consensus.fast_path_acceleration.recovery]
    pub fn accept(&mut self, persisted: &PersistedAcceptance) -> Result<Acceptance, AcceptanceIssue> {
        let record = self.durable_record(persisted, true)?;
        let prefix = self.entries.iter().map(|entry| entry.operation.clone()).collect();
        self.push(record);
        Ok(match record.decision {
            AcknowledgementDecision::Withhold(cause) => Acceptance::Withheld {
                position: record.position,
                cause,
            },
            AcknowledgementDecision::Acknowledge => {
                Acceptance::Acknowledged(alloc::boxed::Box::new(PositionedAcknowledgement {
                    acknowledgement: crate::quorate::FastAcknowledgement {
                        replica_id: record.replica_id.clone(),
                        acceleration_view: record.acceleration_view,
                        base_view: record.base_view,
                        operation: record.operation.clone(),
                    },
                    position: record.position,
                    prefix,
                }))
            }
        })
    }

    /// Rebuild a log after a restart from its durable records in position order. Records keep
    /// their persisted decisions and produce no acknowledgement; commits are not durable here, so
    /// every restored command counts as uncommitted.
    pub fn restore(
        scope: AcceptanceScope,
        installed: alloc::vec::Vec<crate::quorate::OperationIdentity>,
        records: &[PersistedAcceptance],
    ) -> Result<Self, AcceptanceIssue> {
        let mut log = Self::open(scope, installed);
        for persisted in records {
            let record = log.durable_record(persisted, false)?;
            log.push(record);
        }
        Ok(log)
    }

    /// The persisted record, when it is durable and is the record the log stages now; a restored
    /// record keeps its persisted decision.
    fn durable_record<'a>(
        &self,
        persisted: &'a PersistedAcceptance,
        is_decision_checked: bool,
    ) -> Result<&'a AcceptanceRecord, AcceptanceIssue> {
        if persisted.durability_ref.trim().is_empty() {
            return Err(AcceptanceIssue::NotDurable);
        }
        let record = &persisted.record;
        let mut staged = self.stage(&record.operation, &record.command)?;
        if !is_decision_checked {
            staged.decision = record.decision;
        }
        if staged != *record {
            return Err(AcceptanceIssue::StaleRecord);
        }
        Ok(record)
    }

    fn push(&mut self, record: &AcceptanceRecord) {
        self.entries.push(Entry {
            operation: record.operation.clone(),
            command: record.command.clone(),
            is_committed: false,
        });
    }

    /// Release the in-flight slot and conflict scope of a command the group committed.
    pub fn observe_committed(&mut self, operation: &crate::quorate::OperationIdentity) {
        for entry in self.entries.iter_mut().filter(|entry| entry.operation == *operation) {
            entry.is_committed = true;
        }
    }

    /// Join `new_base_view`: stop accepting and report the whole acceptance order (`JoinView`).
    // r[impl molten.consensus.fast_path_acceleration.recovery]
    pub fn pause(
        &mut self,
        new_base_view: u64,
    ) -> Result<crate::acceleration::recover::RecoveryReport, AcceptanceIssue> {
        if new_base_view <= self.scope.base_view {
            return Err(AcceptanceIssue::ViewMismatch);
        }
        self.scope.base_view = new_base_view;
        self.is_paused = true;
        Ok(crate::acceleration::recover::RecoveryReport {
            replica_id: self.scope.replica_id.clone(),
            base_view: new_base_view,
            accepted: self.accepted(),
        })
    }

    /// Install the agreed recovered order and resume in the new view (`InstallView`).
    // r[impl molten.consensus.fast_path_acceleration.recovery]
    pub fn install(
        &mut self,
        acceleration_view: u64,
        recovered: alloc::vec::Vec<crate::quorate::OperationIdentity>,
    ) -> Result<(), AcceptanceIssue> {
        if !self.is_paused || acceleration_view != self.scope.base_view {
            return Err(AcceptanceIssue::ViewMismatch);
        }
        self.scope.acceleration_view = acceleration_view;
        self.installed = recovered;
        self.entries.clear();
        self.is_paused = false;
        Ok(())
    }

    /// The bound classifier against every uncommitted accepted command, which also withholds once
    /// the uncommitted window has reached the in-flight bound.
    fn decide(&self, command: &crate::acceleration::charter::BoundCommand) -> AcknowledgementDecision {
        let pending: alloc::vec::Vec<_> =
            self.entries.iter().filter(|entry| !entry.is_committed).map(|entry| entry.command.clone()).collect();
        let below_bound = self.scope.inflight_bound.saturating_sub(1);
        match crate::acceleration::charter::classify_inflight(&self.scope.contract, command, &pending, below_bound) {
            crate::acceleration::charter::BoundDecision::Independent => AcknowledgementDecision::Acknowledge,
            crate::acceleration::charter::BoundDecision::Conflict => {
                AcknowledgementDecision::Withhold(WithholdCause::Conflict)
            }
            crate::acceleration::charter::BoundDecision::Fallback(cause) => {
                AcknowledgementDecision::Withhold(WithholdCause::Fallback(cause))
            }
        }
    }
}
