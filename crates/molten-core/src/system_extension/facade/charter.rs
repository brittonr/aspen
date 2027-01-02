#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

pub const FACADE_MANIFEST_SCHEMA: &str = "molten.system-extension.facade-manifest.v1";
pub const MAX_FACADE_PHASES: usize = 32;
pub const MAX_FACADE_POSTPONEMENT_BOUND: u64 = 1_024;
pub const MAX_FACADE_STATE_TIMEOUT_TICKS: u64 = 1_000_000;

/// The library-level facade profile over the system-extension interface.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum FacadeProfile {
    Service,
    StateMachine,
    Task,
}

impl FacadeProfile {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Service => "service",
            Self::StateMachine => "state-machine",
            Self::Task => "task",
        }
    }
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "service" => Some(Self::Service),
            "state-machine" => Some(Self::StateMachine),
            "task" => Some(Self::Task),
            _ => None,
        }
    }
}

/// How a state timeout is fenced. A facade never admits an unfenced timer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum TimeoutFencing {
    IncarnationAndPhase,
}

impl TimeoutFencing {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::IncarnationAndPhase => "incarnation-and-phase",
        }
    }
}

/// One phase of a state-machine facade.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FacadePhaseEntry {
    pub phase: String,
    pub legal_events: Vec<String>,
    pub postponable_events: Vec<String>,
    pub postponement_bound: Option<u64>,
    pub state_timeout_ticks: Option<u64>,
    pub timeout_fencing: Option<TimeoutFencing>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FacadeManifestInput {
    pub schema: String,
    pub extension_manifest_ref: String,
    pub service_id: String,
    pub profile: FacadeProfile,
    pub event_schema_ref: String,
    pub state_schema_ref: String,
    pub reply_schema_ref: String,
    pub completion_schema_ref: Option<String>,
    pub phase_table: Vec<FacadePhaseEntry>,
    pub max_concurrency: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AdmittedFacadeManifest {
    pub extension_manifest_ref: String,
    pub service_id: String,
    pub profile: FacadeProfile,
    pub event_schema_ref: String,
    pub state_schema_ref: String,
    pub reply_schema_ref: String,
    pub completion_schema_ref: Option<String>,
    pub phase_table: Vec<FacadePhaseEntry>,
    pub max_concurrency: u64,
}

impl AdmittedFacadeManifest {
    pub fn phase_entry(&self, phase: &str) -> Option<&FacadePhaseEntry> {
        self.phase_table.iter().find(|entry| entry.phase == phase)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FacadeAdmissionIssue {
    SchemaMismatch { actual: String },
    MissingRef { field: &'static str },
    MalformedRef { field: &'static str, value: String },
    MalformedToken { field: &'static str, value: String },
    EmptyServiceId,
    MissingPhaseTable,
    TooManyPhases { actual: usize, maximum: usize },
    DuplicatePhase { phase: String },
    EmptyPhase { phase: String },
    UnknownPhaseEvent { phase: String, event: String },
    DuplicatePhaseEvent { phase: String, event: String },
    UnboundedPostponement { phase: String },
    PostponementBoundTooLarge { phase: String, bound: u64 },
    UnfencedStateTimeout { phase: String },
    StateTimeoutTooLarge { phase: String, ticks: u64 },
    MissingTaskCompletionSchema,
    UnexpectedTaskCompletionSchema,
    UnexpectedPhaseTable,
    ConcurrencyLimitBelowOne,
}

// r[impl molten.system_extension.service_facades]
pub fn admit_facade_manifest(input: &FacadeManifestInput) -> Result<AdmittedFacadeManifest, Vec<FacadeAdmissionIssue>> {
    let mut issues = Vec::new();
    if input.schema != FACADE_MANIFEST_SCHEMA {
        issues.push(FacadeAdmissionIssue::SchemaMismatch {
            actual: input.schema.clone(),
        });
    }
    if input.service_id.trim().is_empty() {
        issues.push(FacadeAdmissionIssue::EmptyServiceId);
    }
    validate_manifest_refs(input, &mut issues);
    if input.max_concurrency < 1 {
        issues.push(FacadeAdmissionIssue::ConcurrencyLimitBelowOne);
    }
    validate_phase_table(input, &mut issues);
    if !issues.is_empty() {
        return Err(issues);
    }
    debug_assert_eq!(input.schema, FACADE_MANIFEST_SCHEMA);
    debug_assert!(input.max_concurrency >= 1);
    Ok(AdmittedFacadeManifest {
        extension_manifest_ref: input.extension_manifest_ref.clone(),
        service_id: input.service_id.clone(),
        profile: input.profile,
        event_schema_ref: input.event_schema_ref.clone(),
        state_schema_ref: input.state_schema_ref.clone(),
        reply_schema_ref: input.reply_schema_ref.clone(),
        completion_schema_ref: input.completion_schema_ref.clone(),
        phase_table: input.phase_table.clone(),
        max_concurrency: input.max_concurrency,
    })
}

fn validate_manifest_refs(input: &FacadeManifestInput, issues: &mut Vec<FacadeAdmissionIssue>) {
    let before = issues.len();
    for (field, value, needs_token) in [
        ("extension-manifest-ref", &input.extension_manifest_ref, false),
        ("event-schema-ref", &input.event_schema_ref, true),
        ("state-schema-ref", &input.state_schema_ref, true),
        ("reply-schema-ref", &input.reply_schema_ref, true),
    ] {
        if value.is_empty() {
            issues.push(FacadeAdmissionIssue::MissingRef { field });
        } else if !super::super::valid_ref(value) {
            issues.push(FacadeAdmissionIssue::MalformedRef {
                field,
                value: value.clone(),
            });
        }
        if needs_token && !value.is_empty() && !super::super::valid_token(value) {
            issues.push(FacadeAdmissionIssue::MalformedToken {
                field,
                value: value.clone(),
            });
        }
    }
    let is_task = input.profile == FacadeProfile::Task;
    if is_task && input.completion_schema_ref.is_none() {
        issues.push(FacadeAdmissionIssue::MissingTaskCompletionSchema);
    }
    if !is_task && input.completion_schema_ref.is_some() {
        issues.push(FacadeAdmissionIssue::UnexpectedTaskCompletionSchema);
    }
    if let Some(completion_schema_ref) = &input.completion_schema_ref
        && !super::super::valid_ref(completion_schema_ref)
    {
        issues.push(FacadeAdmissionIssue::MalformedRef {
            field: "completion-schema-ref",
            value: completion_schema_ref.clone(),
        });
    }
    debug_assert!(issues.len() >= before);
    debug_assert!(issues.len() > before || is_task == input.completion_schema_ref.is_some());
}

fn validate_phase_table(input: &FacadeManifestInput, issues: &mut Vec<FacadeAdmissionIssue>) {
    let before = issues.len();
    if input.profile != FacadeProfile::StateMachine {
        if !input.phase_table.is_empty() {
            issues.push(FacadeAdmissionIssue::UnexpectedPhaseTable);
        }
        return;
    }
    if input.phase_table.is_empty() {
        issues.push(FacadeAdmissionIssue::MissingPhaseTable);
        return;
    }
    if input.phase_table.len() > MAX_FACADE_PHASES {
        issues.push(FacadeAdmissionIssue::TooManyPhases {
            actual: input.phase_table.len(),
            maximum: MAX_FACADE_PHASES,
        });
        return;
    }
    let mut seen_phases = alloc::collections::BTreeSet::new();
    if let Some(phase) =
        input.phase_table.iter().map(|entry| entry.phase.as_str()).find(|phase| !seen_phases.insert(*phase))
    {
        issues.push(FacadeAdmissionIssue::DuplicatePhase {
            phase: phase.to_string(),
        });
    }
    for entry in &input.phase_table {
        validate_phase_entry(entry, issues);
    }
    debug_assert!(issues.len() >= before);
    debug_assert!(input.phase_table.len() <= MAX_FACADE_PHASES);
}

fn validate_phase_entry(entry: &FacadePhaseEntry, issues: &mut Vec<FacadeAdmissionIssue>) {
    let before = issues.len();
    if entry.phase.trim().is_empty() {
        issues.push(FacadeAdmissionIssue::EmptyPhase {
            phase: entry.phase.clone(),
        });
        return;
    }
    let total_events = entry.legal_events.len().saturating_add(entry.postponable_events.len());
    if total_events > super::super::MAX_SYSTEM_EXTENSION_ITEMS {
        issues.push(FacadeAdmissionIssue::TooManyPhases {
            actual: total_events,
            maximum: super::super::MAX_SYSTEM_EXTENSION_ITEMS,
        });
    }
    for event in entry.legal_events.iter().chain(entry.postponable_events.iter()) {
        if event.trim().is_empty() {
            issues.push(FacadeAdmissionIssue::UnknownPhaseEvent {
                phase: entry.phase.clone(),
                event: event.clone(),
            });
        }
    }
    let mut seen: Vec<&str> = entry.legal_events.iter().map(String::as_str).collect();
    for event in &entry.postponable_events {
        if seen.contains(&event.as_str()) {
            issues.push(FacadeAdmissionIssue::DuplicatePhaseEvent {
                phase: entry.phase.clone(),
                event: event.clone(),
            });
        }
        seen.push(event.as_str());
    }
    validate_phase_limits(entry, issues);
    debug_assert!(issues.len() >= before);
    debug_assert_eq!(seen.len(), total_events);
}

fn validate_phase_limits(entry: &FacadePhaseEntry, issues: &mut Vec<FacadeAdmissionIssue>) {
    let before = issues.len();
    match (entry.postponable_events.is_empty(), entry.postponement_bound) {
        (false, None) | (true, Some(_)) => {
            issues.push(FacadeAdmissionIssue::UnboundedPostponement {
                phase: entry.phase.clone(),
            });
        }
        (false, Some(bound)) if bound > MAX_FACADE_POSTPONEMENT_BOUND => {
            issues.push(FacadeAdmissionIssue::PostponementBoundTooLarge {
                phase: entry.phase.clone(),
                bound,
            });
        }
        _ => {}
    }
    match (entry.state_timeout_ticks, entry.timeout_fencing) {
        (Some(ticks), Some(TimeoutFencing::IncarnationAndPhase)) if ticks > MAX_FACADE_STATE_TIMEOUT_TICKS => {
            issues.push(FacadeAdmissionIssue::StateTimeoutTooLarge {
                phase: entry.phase.clone(),
                ticks,
            });
        }
        (Some(_), None) | (None, Some(_)) => {
            issues.push(FacadeAdmissionIssue::UnfencedStateTimeout {
                phase: entry.phase.clone(),
            });
        }
        _ => {}
    }
    debug_assert!(issues.len() >= before);
    debug_assert!(issues.len() > before || entry.state_timeout_ticks.is_some() == entry.timeout_fencing.is_some());
}
