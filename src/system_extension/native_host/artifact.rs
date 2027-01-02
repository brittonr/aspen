use super::super::*;
use super::*;

const ARTIFACT_INDEX_RECORD: &str = "native-host-artifact-index-v2";
const ARTIFACT_MEMBER_RECORD: &str = "native-host-artifact-member-v2";
const ARTIFACT_INDEX_SCHEMA: &str = "molten.system-extension.native-artifact-index.v2";
const MAX_ARTIFACT_MEMBERS: usize = 1_024;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
#[octet::sealed_enum]
pub enum Role {
    Executable,
    CallbackEnvelope,
    CallbackReceipt,
    ExecutionReceipt,
    InstanceState,
    SemanticState,
    ValuePublication,
    Effect,
    Checkpoint,
    LifecycleEvidence,
}

impl Role {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Executable => "executable",
            Self::CallbackEnvelope => "callback-envelope",
            Self::CallbackReceipt => "callback-receipt",
            Self::ExecutionReceipt => "execution-receipt",
            Self::InstanceState => "instance-state",
            Self::SemanticState => "semantic-state",
            Self::ValuePublication => "value-publication",
            Self::Effect => "effect",
            Self::Checkpoint => "checkpoint",
            Self::LifecycleEvidence => "lifecycle-evidence",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Member {
    pub role: Role,
    pub artifact_ref: String,
    pub parent_ref: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CanonicalIndex {
    pub index_ref: String,
    pub manifest_ref: String,
    pub members: Vec<Member>,
    pub non_claims: Vec<GuestDaemonNonClaim>,
    pub value: preserves::IOValue,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum IndexIssue {
    TooManyMembers { actual: usize, maximum: usize },
    DuplicateMember(String),
    MalformedRef { field: &'static str, value: String },
    MissingRole(Role),
    ParentNotIndexed { artifact_ref: String, parent_ref: String },
    IndexIdentityMismatch,
    MissingNonClaim(GuestDaemonNonClaim),
}

// r[impl molten.system_extension.native_host.validation]
pub fn build_index(
    instance: &GuestInstanceRecord,
    observations: &[InvocationObservation],
    callback_receipts: &[CallbackReceipt],
    effect_completions: &[EffectCompletion],
) -> crate::failures::Result<CanonicalIndex> {
    let state = canonical_instance_record(instance)?;
    let estimated = estimated_member_count(instance, observations, callback_receipts, effect_completions)?;
    let mut members = Vec::with_capacity(estimated);
    let manifest = ParentRef(&instance.manifest_ref);
    let state_parent = ParentRef(&state.record_ref);
    push_member(&mut members, Role::Executable, &instance.executable_ref, manifest);
    push_member(&mut members, Role::InstanceState, &state.record_ref, manifest);
    if let Some(state_ref) = &instance.state_ref {
        push_member(&mut members, Role::SemanticState, state_ref, state_parent);
    }
    if let Some(checkpoint_ref) = &instance.checkpoint_ref {
        push_member(&mut members, Role::Checkpoint, checkpoint_ref, state_parent);
    }
    for observation in observations {
        push_member(&mut members, Role::CallbackEnvelope, &observation.envelope_ref, manifest);
        if let Some(receipt_ref) = &observation.execution_receipt_ref {
            push_member(&mut members, Role::ExecutionReceipt, receipt_ref, ParentRef(&observation.envelope_ref));
        }
    }
    for receipt in callback_receipts {
        push_member(&mut members, Role::CallbackReceipt, &receipt.receipt_ref, manifest);
    }
    for completion in effect_completions {
        push_member(
            &mut members,
            Role::Effect,
            &completion.completion_ref,
            ParentRef(&completion.callback_receipt_ref),
        );
    }
    collect_operation_members(instance, state_parent, &mut members);
    members.sort_by(|left, right| (left.role, &left.artifact_ref).cmp(&(right.role, &right.artifact_ref)));
    let value = index_value(&instance.manifest_ref, &members, &REQUIRED_NATIVE_HOST_NON_CLAIMS);
    let index_ref = crate::codec::canonical_hash(&value)?;
    let index = CanonicalIndex {
        index_ref,
        manifest_ref: instance.manifest_ref.clone(),
        members,
        non_claims: REQUIRED_NATIVE_HOST_NON_CLAIMS.to_vec(),
        value,
    };
    verify_index(&index).map_err(|issues| {
        crate::failures::Failure::invalid_harness(format!("native artifact index denied: {issues:?}"))
    })?;
    debug_assert!(!index.index_ref.is_empty());
    debug_assert!(index.members.len() <= MAX_ARTIFACT_MEMBERS);
    Ok(index)
}

fn collect_operation_members(instance: &GuestInstanceRecord, state_parent: ParentRef<'_>, members: &mut Vec<Member>) {
    for operation in &instance.unresolved {
        let role = match operation.kind {
            GuestOperationKind::Effect => Some(Role::Effect),
            GuestOperationKind::ValuePublication => Some(Role::ValuePublication),
            GuestOperationKind::Callback | GuestOperationKind::Ingress => None,
        };
        if let Some(role) = role {
            push_member(members, role, &operation.operation_ref, state_parent);
        }
    }
    for operation in &instance.completed_operations {
        if operation.kind == GuestOperationKind::ValuePublication
            && let Some(terminal_ref) = &operation.terminal_ref
        {
            push_member(members, Role::ValuePublication, terminal_ref, state_parent);
        }
    }
    let mut represented_refs =
        members.iter().map(|member| member.artifact_ref.clone()).collect::<std::collections::BTreeSet<_>>();
    for evidence_ref in &instance.evidence_refs {
        if represented_refs.insert(evidence_ref.clone()) {
            push_member(members, Role::LifecycleEvidence, evidence_ref, state_parent);
        }
    }
    debug_assert!(!state_parent.0.is_empty());
    debug_assert!(members.len() >= represented_refs.len());
}

#[derive(Clone, Copy)]
struct ParentRef<'a>(&'a str);

fn push_member(members: &mut Vec<Member>, role: Role, artifact_ref: &str, parent: ParentRef<'_>) {
    members.push(Member {
        role,
        artifact_ref: artifact_ref.to_string(),
        parent_ref: parent.0.to_string(),
    });
}

/// An upper bound on index members: two per invocation, one per receipt, completion, operation, and
/// evidence ref, and four for the executable, instance state, semantic state, and checkpoint.
fn estimated_member_count(
    instance: &GuestInstanceRecord,
    observations: &[InvocationObservation],
    callback_receipts: &[CallbackReceipt],
    effect_completions: &[EffectCompletion],
) -> crate::failures::Result<usize> {
    observations
        .len()
        .checked_mul(2)
        .and_then(|value| value.checked_add(callback_receipts.len()))
        .and_then(|value| value.checked_add(effect_completions.len()))
        .and_then(|value| value.checked_add(instance.unresolved.len()))
        .and_then(|value| value.checked_add(instance.completed_operations.len()))
        .and_then(|value| value.checked_add(instance.evidence_refs.len()))
        .and_then(|value| value.checked_add(4))
        .ok_or_else(|| crate::failures::Failure::invalid_harness("native artifact index member count overflow"))
}

// r[impl molten.system_extension.native_host.validation]
pub fn verify_index(index: &CanonicalIndex) -> std::result::Result<(), Vec<IndexIssue>> {
    let mut issues = Vec::new();
    if index.members.len() > MAX_ARTIFACT_MEMBERS {
        issues.push(IndexIssue::TooManyMembers {
            actual: index.members.len(),
            maximum: MAX_ARTIFACT_MEMBERS,
        });
    }
    let mut members = std::collections::BTreeSet::new();
    let mut refs = std::collections::BTreeSet::new();
    issues.reserve(index.members.len());
    for member in &index.members {
        if !members.insert((member.role, member.artifact_ref.clone())) {
            issues.push(IndexIssue::DuplicateMember(member.artifact_ref.clone()));
        }
        refs.insert(member.artifact_ref.clone());
        validate_ref(crate::codec::FieldLabel("artifact-ref"), &member.artifact_ref, &mut issues);
        validate_ref(crate::codec::FieldLabel("parent-ref"), &member.parent_ref, &mut issues);
    }
    validate_ref(crate::codec::FieldLabel("manifest-ref"), &index.manifest_ref, &mut issues);
    issues.extend(
        [Role::Executable, Role::InstanceState]
            .into_iter()
            .filter(|role| !index.members.iter().any(|member| member.role == *role))
            .map(IndexIssue::MissingRole),
    );
    issues.extend(
        index
            .members
            .iter()
            .filter(|member| member.parent_ref != index.manifest_ref && !refs.contains(&member.parent_ref))
            .map(|member| IndexIssue::ParentNotIndexed {
                artifact_ref: member.artifact_ref.clone(),
                parent_ref: member.parent_ref.clone(),
            }),
    );
    issues.extend(
        REQUIRED_NATIVE_HOST_NON_CLAIMS
            .into_iter()
            .filter(|required| !index.non_claims.contains(required))
            .map(IndexIssue::MissingNonClaim),
    );
    let expected_value = index_value(&index.manifest_ref, &index.members, &index.non_claims);
    if crate::codec::canonical_hash(&expected_value).ok().as_deref() != Some(&index.index_ref)
        || expected_value != index.value
    {
        issues.push(IndexIssue::IndexIdentityMismatch);
    }
    if issues.is_empty() {
        debug_assert!(index.members.len() <= MAX_ARTIFACT_MEMBERS);
        debug_assert_eq!(expected_value, index.value);
        Ok(())
    } else {
        Err(issues)
    }
}

fn index_value(manifest_ref: &str, members: &[Member], non_claims: &[GuestDaemonNonClaim]) -> preserves::IOValue {
    crate::codec::record(ARTIFACT_INDEX_RECORD, vec![
        crate::codec::string(ARTIFACT_INDEX_SCHEMA),
        crate::codec::string(manifest_ref),
        crate::codec::sequence(
            members
                .iter()
                .map(|member| {
                    crate::codec::record(ARTIFACT_MEMBER_RECORD, vec![
                        crate::codec::string(member.role.as_str()),
                        crate::codec::string(&member.artifact_ref),
                        crate::codec::string(&member.parent_ref),
                    ])
                })
                .collect(),
        ),
        crate::codec::sequence(non_claims.iter().map(|claim| crate::codec::string(claim.as_str())).collect()),
    ])
}

fn validate_ref(
    field: crate::codec::FieldLabel<'static>,
    value: &str,
    issues: &mut impl crate::bounded::VecSink<IndexIssue>,
) {
    if crate::codec::ContentRef::parse(value).is_err() {
        issues.push_item(IndexIssue::MalformedRef {
            field: field.0,
            value: value.to_string(),
        });
    }
}
