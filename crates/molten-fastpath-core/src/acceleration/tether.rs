//! Dual-path identity binding and normalized extension outcomes.
//!
//! The fast and original paths of one operation carry one canonical identity: command, client
//! session and sequence, group, extension generation, application schema, policy/authority/
//! resource cohort, engine epoch, and fencing epoch. Which path won, its proposer, and its views
//! stay engine-private; the extension receives only an [`ExtensionDelivery`], applied at most once
//! through the session-keyed [`crate::quorate::ApplicationLedger`].

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct CanonicalOperation {
    pub identity: crate::quorate::OperationIdentity,
    pub fencing_epoch: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PathKind {
    Fast,
    Original,
}

/// One path's submission of an operation. Every field beside `operation` is engine-private.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PathSubmission {
    pub path: PathKind,
    pub operation: CanonicalOperation,
    pub proposer_id: alloc::string::String,
    pub acceleration_view: u64,
    pub base_view: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NormalizedOutcome {
    Committed,
    Denied,
    Retryable,
    Cancelled,
    Uncertain,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PathResult {
    pub submission: PathSubmission,
    pub outcome: NormalizedOutcome,
}

/// All an extension observes of an operation's fate: no path, proposer, view, or quorum.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExtensionDelivery {
    pub operation: crate::quorate::OperationIdentity,
    pub outcome: NormalizedOutcome,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
#[octet::sealed_enum]
pub enum DualPathIssue {
    /// The named canonical identity field differs between the paths.
    FieldMismatch(&'static str),
    /// A submission arrived on the other path's role.
    PathRole,
    /// The session operation was already applied with a different identity.
    ConflictingSessionRetry,
}

impl core::fmt::Display for DualPathIssue {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::FieldMismatch(field) => write!(formatter, "field-mismatch:{field}"),
            Self::PathRole => formatter.write_str("path-role"),
            Self::ConflictingSessionRetry => formatter.write_str("conflicting-session-retry"),
        }
    }
}

impl core::error::Error for DualPathIssue {}

/// Bind the fast and original submissions of one operation to their shared canonical identity.
// r[impl molten.consensus.fast_path_acceleration.dual_path]
pub fn bind_dual_path(fast: &PathSubmission, original: &PathSubmission) -> Result<CanonicalOperation, DualPathIssue> {
    if fast.path != PathKind::Fast || original.path != PathKind::Original {
        return Err(DualPathIssue::PathRole);
    }
    match first_mismatch(&fast.operation, &original.operation) {
        Some(field) => Err(DualPathIssue::FieldMismatch(field)),
        None => Ok(fast.operation.clone()),
    }
}

/// Converge one path's result into the extension's view of the bound operation.
///
/// A commit from either path is delivered once and later results of that operation are
/// suppressed. A fast-path result that is not a commit stays engine-private, because the original
/// path still carries the operation; an original-path result is delivered as normalized.
// r[impl molten.consensus.fast_path_acceleration.dual_path]
pub fn converge_path_result(
    ledger: &mut crate::quorate::ApplicationLedger,
    bound: &CanonicalOperation,
    result: &PathResult,
) -> Result<Option<ExtensionDelivery>, DualPathIssue> {
    if let Some(field) = first_mismatch(bound, &result.submission.operation) {
        return Err(DualPathIssue::FieldMismatch(field));
    }
    match ledger.applied_session_operation(&bound.identity) {
        Some(applied) if *applied != bound.identity => return Err(DualPathIssue::ConflictingSessionRetry),
        Some(_) => return Ok(None),
        None => {}
    }
    match (result.submission.path, result.outcome) {
        (_, NormalizedOutcome::Committed) => {
            ledger.converge(&bound.identity).map_err(|_| DualPathIssue::ConflictingSessionRetry)?;
            Ok(Some(deliver(bound, NormalizedOutcome::Committed)))
        }
        (PathKind::Fast, _) => Ok(None),
        (PathKind::Original, outcome) => Ok(Some(deliver(bound, outcome))),
    }
}

fn deliver(bound: &CanonicalOperation, outcome: NormalizedOutcome) -> ExtensionDelivery {
    ExtensionDelivery {
        operation: bound.identity.clone(),
        outcome,
    }
}

fn first_mismatch(left: &CanonicalOperation, right: &CanonicalOperation) -> Option<&'static str> {
    let (left_identity, right_identity) = (&left.identity, &right.identity);
    [
        ("command", left_identity.command_ref == right_identity.command_ref),
        ("session", left_identity.session_ref == right_identity.session_ref),
        ("session sequence", left_identity.session_sequence == right_identity.session_sequence),
        ("group", left_identity.group_ref == right_identity.group_ref),
        ("extension generation", left_identity.extension_generation == right_identity.extension_generation),
        ("application schema", left_identity.application_schema_ref == right_identity.application_schema_ref),
        ("policy", left_identity.policy_ref == right_identity.policy_ref),
        ("authority", left_identity.authority_ref == right_identity.authority_ref),
        ("resource", left_identity.resource_ref == right_identity.resource_ref),
        ("engine epoch", left_identity.engine_epoch == right_identity.engine_epoch),
        ("fencing epoch", left.fencing_epoch == right.fencing_epoch),
    ]
    .into_iter()
    .find(|(_, is_equal)| !is_equal)
    .map(|(field, _)| field)
}
