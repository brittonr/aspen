//! World-replay quarantine capsule assessment linking `ClusterActorRouter`
//! `QuarantineReplayCapsule` emissions directly into `molten-world-replay`.

/// Canonical schema identifier for `ClusterActorRouter` quarantine replay capsules.
pub const QUARANTINE_CAPSULE_SCHEMA_V1: &str = "aspen.actor-quarantine-replay-capsule.v1";
/// Canonical Preserves record label for `ClusterActorRouter` quarantine replay capsules.
pub const QUARANTINE_CAPSULE_RECORD_LABEL: &str = "actor-quarantine-replay-capsule-v1";
/// Domain-separation tag for sealed quarantine assessment digests.
pub const QUARANTINE_ASSESSMENT_DOMAIN_V1: &str = "aspen.world-replay-quarantine-assessment.v1";
const CAPSULE_ARITY: usize = 16;

/// Causal divergence stage identified when replaying a quarantine capsule against a baseline.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[octet::sealed_enum]
pub enum IsolationDivergenceStage {
    None,
    Input,
    EffectRequest,
    EffectResponse,
    PolicyDecision,
    Action,
    Receipt,
    Output,
    StateHash,
}

impl IsolationDivergenceStage {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::Input => "input",
            Self::EffectRequest => "effect-request",
            Self::EffectResponse => "effect-response",
            Self::PolicyDecision => "policy-decision",
            Self::Action => "action",
            Self::Receipt => "receipt",
            Self::Output => "output",
            Self::StateHash => "state-hash",
        }
    }
}

/// Fail-closed validation errors when assessing a quarantine replay capsule.
#[derive(Clone, Debug, Eq, PartialEq)]
#[octet::sealed_enum]
pub enum IsolationPlaybackError {
    MalformedCapsule(String),
    UnsupportedSchema(String),
    InvalidRef { field: &'static str, value: String },
    EmptyField(&'static str),
}

impl std::fmt::Display for IsolationPlaybackError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::MalformedCapsule(msg) => write!(f, "malformed quarantine replay capsule: {msg}"),
            Self::UnsupportedSchema(schema) => write!(f, "unsupported quarantine capsule schema '{schema}'"),
            Self::InvalidRef { field, value } => write!(f, "invalid blake3 ref in {field}: '{value}'"),
            Self::EmptyField(field) => write!(f, "quarantine capsule field {field} must be non-empty"),
        }
    }
}

impl std::error::Error for IsolationPlaybackError {}

/// Expected causal-chain digests supplied by world replay for first-divergence pinpointing.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PlaybackExpectedTurn {
    pub input_ref: String,
    pub effect_request_ref: String,
    pub effect_response_ref: String,
    pub policy_decision_ref: String,
    pub action_ref: String,
    pub receipt_ref: String,
    pub output_ref: String,
    pub after_state_ref: String,
}

/// Sealed world-replay assessment of an automatic [`QUARANTINE_CAPSULE_SCHEMA_V1`] emission.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct IsolationPlaybackAssessment {
    pub capsule_ref: String,
    pub actor_id: String,
    pub node_id: String,
    pub placement_epoch: u64,
    pub failed_seq: u64,
    pub reason_kind: String,
    pub reason_detail: String,
    pub first_divergence: IsolationDivergenceStage,
    pub expected_state_ref: String,
    pub actual_state_ref: String,
    pub safe_to_resume: bool,
    pub assessment_digest: String,
}

/// Validates and assesses a canonical `actor-quarantine-replay-capsule-v1` record emitted by
/// `ClusterActorRouter` against a world-replay expected turn baseline.
pub fn assess_isolation_playback_capsule(
    capsule_value: &preserves::IOValue,
    expected: &PlaybackExpectedTurn,
) -> Result<IsolationPlaybackAssessment, IsolationPlaybackError> {
    validate_expected(expected)?;
    let capsule_ref = molten_preserves_shell::canonical_hash(capsule_value)
        .map_err(|e| IsolationPlaybackError::MalformedCapsule(e.to_string()))?;
    let fields = capsule_value
        .collect_simple_record(QUARANTINE_CAPSULE_RECORD_LABEL, Some(CAPSULE_ARITY))
        .ok_or_else(|| {
            IsolationPlaybackError::MalformedCapsule("expected 16-field quarantine capsule record".into())
        })?;

    let schema = read_string(&fields[0], "schema")?;
    if schema != QUARANTINE_CAPSULE_SCHEMA_V1 {
        return Err(IsolationPlaybackError::UnsupportedSchema(schema));
    }
    let actor_id = read_non_empty(&fields[1], "actor_id")?;
    let node_id = read_non_empty(&fields[2], "node_id")?;
    let placement_epoch = read_u64(&fields[3], "placement_epoch")?;
    let failed_seq = read_u64(&fields[4], "failed_seq")?;
    let reason_kind = read_non_empty(&fields[5], "reason_kind")?;
    let reason_detail = read_string(&fields[6], "reason_detail")?;

    let expected_state_ref = read_ref(&fields[7], "expected_state_ref")?;
    let actual_state_ref = read_ref(&fields[8], "actual_state_ref")?;
    let input_ref = read_ref(&fields[9], "input_ref")?;
    let effect_request_ref = read_ref(&fields[10], "effect_request_ref")?;
    let effect_response_ref = read_ref(&fields[11], "effect_response_ref")?;
    let policy_decision_ref = read_ref(&fields[12], "policy_decision_ref")?;
    let action_ref = read_ref(&fields[13], "action_ref")?;
    let receipt_ref = read_ref(&fields[14], "receipt_ref")?;
    let output_ref = read_ref(&fields[15], "output_ref")?;

    let is_state_hash_diverged = expected_state_ref != actual_state_ref
        || expected.after_state_ref != actual_state_ref
        || expected.after_state_ref != expected_state_ref;
    let first_divergence = detect_first_divergence(expected, is_state_hash_diverged, &[
        input_ref,
        effect_request_ref,
        effect_response_ref,
        policy_decision_ref,
        action_ref,
        receipt_ref,
        output_ref,
    ]);

    let assessment_digest = compute_assessment_digest(&AssessmentDigestInput {
        capsule_ref: &capsule_ref,
        actor_id: &actor_id,
        node_id: &node_id,
        placement_epoch,
        failed_seq,
        reason_kind: &reason_kind,
        first_divergence,
    });
    debug_assert_eq!(schema, QUARANTINE_CAPSULE_SCHEMA_V1);
    debug_assert!(!assessment_digest.is_empty());

    Ok(IsolationPlaybackAssessment {
        capsule_ref,
        actor_id,
        node_id,
        placement_epoch,
        failed_seq,
        reason_kind,
        reason_detail,
        first_divergence,
        expected_state_ref,
        actual_state_ref,
        safe_to_resume: false,
        assessment_digest,
    })
}

fn detect_first_divergence(
    expected: &PlaybackExpectedTurn,
    is_state_hash_diverged: bool,
    observed: &[String; 7],
) -> IsolationDivergenceStage {
    [
        (expected.input_ref != observed[0], IsolationDivergenceStage::Input),
        (expected.effect_request_ref != observed[1], IsolationDivergenceStage::EffectRequest),
        (expected.effect_response_ref != observed[2], IsolationDivergenceStage::EffectResponse),
        (expected.policy_decision_ref != observed[3], IsolationDivergenceStage::PolicyDecision),
        (expected.action_ref != observed[4], IsolationDivergenceStage::Action),
        (expected.receipt_ref != observed[5], IsolationDivergenceStage::Receipt),
        (expected.output_ref != observed[6], IsolationDivergenceStage::Output),
        (is_state_hash_diverged, IsolationDivergenceStage::StateHash),
    ]
    .into_iter()
    .find_map(|(is_diverged, stage)| is_diverged.then_some(stage))
    .unwrap_or(IsolationDivergenceStage::None)
}

struct AssessmentDigestInput<'a> {
    capsule_ref: &'a str,
    actor_id: &'a str,
    node_id: &'a str,
    placement_epoch: u64,
    failed_seq: u64,
    reason_kind: &'a str,
    first_divergence: IsolationDivergenceStage,
}

fn compute_assessment_digest(input: &AssessmentDigestInput<'_>) -> String {
    let mut hasher = blake3::Hasher::new();
    hasher.update(QUARANTINE_ASSESSMENT_DOMAIN_V1.as_bytes());
    hasher.update(b"\0");
    hasher.update(input.capsule_ref.as_bytes());
    hasher.update(b"\0");
    hasher.update(input.actor_id.as_bytes());
    hasher.update(b"\0");
    hasher.update(input.node_id.as_bytes());
    hasher.update(&input.placement_epoch.to_le_bytes());
    hasher.update(&input.failed_seq.to_le_bytes());
    hasher.update(input.reason_kind.as_bytes());
    hasher.update(b"\0");
    hasher.update(input.first_divergence.as_str().as_bytes());
    format!("blake3:{}", hasher.finalize().to_hex())
}

fn validate_expected(expected: &PlaybackExpectedTurn) -> Result<(), IsolationPlaybackError> {
    let checks = [
        ("expected.input_ref", &expected.input_ref),
        ("expected.effect_request_ref", &expected.effect_request_ref),
        ("expected.effect_response_ref", &expected.effect_response_ref),
        ("expected.policy_decision_ref", &expected.policy_decision_ref),
        ("expected.action_ref", &expected.action_ref),
        ("expected.receipt_ref", &expected.receipt_ref),
        ("expected.output_ref", &expected.output_ref),
        ("expected.after_state_ref", &expected.after_state_ref),
    ];
    for (field, value) in checks {
        if molten_preserves_shell::validate_content_ref(value).is_err() {
            return Err(IsolationPlaybackError::InvalidRef {
                field,
                value: value.clone(),
            });
        }
    }
    debug_assert_eq!(checks.len(), 8);
    debug_assert!(!expected.after_state_ref.is_empty());
    Ok(())
}

fn read_string(
    value: &preserves::Value<preserves::IOValue>,
    field: &'static str,
) -> Result<String, IsolationPlaybackError> {
    value
        .as_string()
        .map(|s| s.as_ref().to_string())
        .ok_or_else(|| IsolationPlaybackError::MalformedCapsule(format!("expected string for {field}")))
}

fn read_non_empty(
    value: &preserves::Value<preserves::IOValue>,
    field: &'static str,
) -> Result<String, IsolationPlaybackError> {
    let text = read_string(value, field)?;
    if text.is_empty() {
        return Err(IsolationPlaybackError::EmptyField(field));
    }
    Ok(text)
}

fn read_u64(value: &preserves::Value<preserves::IOValue>, field: &'static str) -> Result<u64, IsolationPlaybackError> {
    value
        .as_u64()
        .and_then(Result::ok)
        .ok_or_else(|| IsolationPlaybackError::MalformedCapsule(format!("expected u64 for {field}")))
}

fn read_ref(
    value: &preserves::Value<preserves::IOValue>,
    field: &'static str,
) -> Result<String, IsolationPlaybackError> {
    let text = read_string(value, field)?;
    if molten_preserves_shell::validate_content_ref(&text).is_err() {
        return Err(IsolationPlaybackError::InvalidRef { field, value: text });
    }
    Ok(text)
}

#[cfg(test)]
mod tests;
