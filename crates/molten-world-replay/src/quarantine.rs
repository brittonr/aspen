//! World-replay quarantine capsule assessment linking `ClusterActorRouter`
//! `QuarantineReplayCapsule` emissions directly into `molten-world-replay`.

use std::fmt;

use preserves::IOValue;

/// Canonical schema identifier for `ClusterActorRouter` quarantine replay capsules.
pub const QUARANTINE_CAPSULE_SCHEMA_V1: &str = "aspen.actor-quarantine-replay-capsule.v1";
/// Canonical Preserves record label for `ClusterActorRouter` quarantine replay capsules.
pub const QUARANTINE_CAPSULE_RECORD_LABEL: &str = "actor-quarantine-replay-capsule-v1";
/// Domain-separation tag for sealed quarantine assessment digests.
pub const QUARANTINE_ASSESSMENT_DOMAIN_V1: &str = "aspen.world-replay-quarantine-assessment.v1";
const CAPSULE_ARITY: usize = 16;

/// Causal divergence stage identified when replaying a quarantine capsule against a baseline.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum QuarantineDivergenceStage {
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

impl QuarantineDivergenceStage {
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
pub enum QuarantineReplayError {
    MalformedCapsule(String),
    UnsupportedSchema(String),
    InvalidRef { field: &'static str, value: String },
    EmptyField(&'static str),
}

impl fmt::Display for QuarantineReplayError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::MalformedCapsule(msg) => write!(f, "malformed quarantine replay capsule: {msg}"),
            Self::UnsupportedSchema(schema) => write!(f, "unsupported quarantine capsule schema '{schema}'"),
            Self::InvalidRef { field, value } => write!(f, "invalid blake3 ref in {field}: '{value}'"),
            Self::EmptyField(field) => write!(f, "quarantine capsule field {field} must be non-empty"),
        }
    }
}

impl std::error::Error for QuarantineReplayError {}

/// Expected causal-chain digests supplied by world replay for first-divergence pinpointing.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct WorldReplayExpectedTurn {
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
pub struct QuarantineReplayAssessment {
    pub capsule_ref: String,
    pub actor_id: String,
    pub node_id: String,
    pub placement_epoch: u64,
    pub failed_seq: u64,
    pub reason_kind: String,
    pub reason_detail: String,
    pub first_divergence: QuarantineDivergenceStage,
    pub expected_state_ref: String,
    pub actual_state_ref: String,
    pub safe_to_resume: bool,
    pub assessment_digest: String,
}

/// Validates and assesses a canonical `actor-quarantine-replay-capsule-v1` record emitted by
/// `ClusterActorRouter` against a world-replay expected turn baseline.
pub fn assess_quarantine_replay_capsule(
    capsule_value: &IOValue,
    expected: &WorldReplayExpectedTurn,
) -> Result<QuarantineReplayAssessment, QuarantineReplayError> {
    validate_expected(expected)?;
    let capsule_ref = molten_preserves_shell::canonical_hash(capsule_value)
        .map_err(|e| QuarantineReplayError::MalformedCapsule(e.to_string()))?;
    let fields = capsule_value
        .collect_simple_record(QUARANTINE_CAPSULE_RECORD_LABEL, Some(CAPSULE_ARITY))
        .ok_or_else(|| QuarantineReplayError::MalformedCapsule("expected 16-field quarantine capsule record".into()))?;

    let schema = read_string(&fields[0], "schema")?;
    if schema != QUARANTINE_CAPSULE_SCHEMA_V1 {
        return Err(QuarantineReplayError::UnsupportedSchema(schema));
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
    let first_divergence = [
        (expected.input_ref != input_ref, QuarantineDivergenceStage::Input),
        (expected.effect_request_ref != effect_request_ref, QuarantineDivergenceStage::EffectRequest),
        (expected.effect_response_ref != effect_response_ref, QuarantineDivergenceStage::EffectResponse),
        (expected.policy_decision_ref != policy_decision_ref, QuarantineDivergenceStage::PolicyDecision),
        (expected.action_ref != action_ref, QuarantineDivergenceStage::Action),
        (expected.receipt_ref != receipt_ref, QuarantineDivergenceStage::Receipt),
        (expected.output_ref != output_ref, QuarantineDivergenceStage::Output),
        (is_state_hash_diverged, QuarantineDivergenceStage::StateHash),
    ]
    .into_iter()
    .find_map(|(is_diverged, stage)| is_diverged.then_some(stage))
    .unwrap_or(QuarantineDivergenceStage::None);

    let assessment_digest = compute_assessment_digest(&AssessmentDigestInput {
        capsule_ref: &capsule_ref,
        actor_id: &actor_id,
        node_id: &node_id,
        placement_epoch,
        failed_seq,
        reason_kind: &reason_kind,
        first_divergence,
    });

    Ok(QuarantineReplayAssessment {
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

struct AssessmentDigestInput<'a> {
    capsule_ref: &'a str,
    actor_id: &'a str,
    node_id: &'a str,
    placement_epoch: u64,
    failed_seq: u64,
    reason_kind: &'a str,
    first_divergence: QuarantineDivergenceStage,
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

fn validate_expected(expected: &WorldReplayExpectedTurn) -> Result<(), QuarantineReplayError> {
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
            return Err(QuarantineReplayError::InvalidRef {
                field,
                value: value.clone(),
            });
        }
    }
    Ok(())
}

fn read_string(value: &preserves::Value<IOValue>, field: &'static str) -> Result<String, QuarantineReplayError> {
    value
        .as_string()
        .map(|s| s.as_ref().to_string())
        .ok_or_else(|| QuarantineReplayError::MalformedCapsule(format!("expected string for {field}")))
}

fn read_non_empty(value: &preserves::Value<IOValue>, field: &'static str) -> Result<String, QuarantineReplayError> {
    let text = read_string(value, field)?;
    if text.is_empty() {
        return Err(QuarantineReplayError::EmptyField(field));
    }
    Ok(text)
}

fn read_u64(value: &preserves::Value<IOValue>, field: &'static str) -> Result<u64, QuarantineReplayError> {
    value
        .as_u64()
        .and_then(Result::ok)
        .ok_or_else(|| QuarantineReplayError::MalformedCapsule(format!("expected u64 for {field}")))
}

fn read_ref(value: &preserves::Value<IOValue>, field: &'static str) -> Result<String, QuarantineReplayError> {
    let text = read_string(value, field)?;
    if molten_preserves_shell::validate_content_ref(&text).is_err() {
        return Err(QuarantineReplayError::InvalidRef { field, value: text });
    }
    Ok(text)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn digest(tag: &[u8]) -> String {
        format!("blake3:{}", blake3::hash(tag).to_hex())
    }

    #[test]
    fn world_replay_assesses_quarantine_capsule_and_blocks_automatic_resume() {
        let expected = WorldReplayExpectedTurn {
            input_ref: digest(b"input"),
            effect_request_ref: digest(b"eff-req"),
            effect_response_ref: digest(b"eff-resp"),
            policy_decision_ref: digest(b"policy"),
            action_ref: digest(b"action"),
            receipt_ref: digest(b"receipt"),
            output_ref: digest(b"output"),
            after_state_ref: digest(b"state-expected"),
        };

        let capsule = molten_preserves_shell::record(QUARANTINE_CAPSULE_RECORD_LABEL, vec![
            molten_preserves_shell::string(QUARANTINE_CAPSULE_SCHEMA_V1),
            molten_preserves_shell::string("actor-ledger"),
            molten_preserves_shell::string("node-c"),
            molten_preserves_shell::u64_value(2),
            molten_preserves_shell::u64_value(4),
            molten_preserves_shell::string("replay-divergence"),
            molten_preserves_shell::string("failover replay diverged"),
            molten_preserves_shell::string(&expected.after_state_ref),
            molten_preserves_shell::string(digest(b"state-corrupt")),
            molten_preserves_shell::string(&expected.input_ref),
            molten_preserves_shell::string(&expected.effect_request_ref),
            molten_preserves_shell::string(&expected.effect_response_ref),
            molten_preserves_shell::string(&expected.policy_decision_ref),
            molten_preserves_shell::string(&expected.action_ref),
            molten_preserves_shell::string(&expected.receipt_ref),
            molten_preserves_shell::string(&expected.output_ref),
        ]);

        let assessment = assess_quarantine_replay_capsule(&capsule, &expected).unwrap();
        assert_eq!(assessment.first_divergence, QuarantineDivergenceStage::StateHash);
        assert!(!assessment.safe_to_resume);
        assert!(assessment.assessment_digest.starts_with("blake3:"));

        // Deterministic re-assessment yields identical digest.
        let assessment2 = assess_quarantine_replay_capsule(&capsule, &expected).unwrap();
        assert_eq!(assessment, assessment2);

        // Forged capsule claiming expected_state_ref == actual_state_ref != trusted baseline fails closed.
        let forged_ref = digest(b"forged-state");
        let forged = molten_preserves_shell::record(QUARANTINE_CAPSULE_RECORD_LABEL, vec![
            molten_preserves_shell::string(QUARANTINE_CAPSULE_SCHEMA_V1),
            molten_preserves_shell::string("actor-ledger"),
            molten_preserves_shell::string("node-c"),
            molten_preserves_shell::u64_value(2),
            molten_preserves_shell::u64_value(5),
            molten_preserves_shell::string("replay-divergence"),
            molten_preserves_shell::string("forged"),
            molten_preserves_shell::string(&forged_ref),
            molten_preserves_shell::string(&forged_ref),
            molten_preserves_shell::string(&expected.input_ref),
            molten_preserves_shell::string(&expected.effect_request_ref),
            molten_preserves_shell::string(&expected.effect_response_ref),
            molten_preserves_shell::string(&expected.policy_decision_ref),
            molten_preserves_shell::string(&expected.action_ref),
            molten_preserves_shell::string(&expected.receipt_ref),
            molten_preserves_shell::string(&expected.output_ref),
        ]);
        let wire = molten_preserves_shell::canonical_bytes(&forged).unwrap();
        let decoded = molten_preserves_shell::parse_canonical_bytes(&wire).unwrap();
        let forged_assessment = assess_quarantine_replay_capsule(&decoded, &expected).unwrap();
        assert_eq!(forged_assessment.first_divergence, QuarantineDivergenceStage::StateHash);
        assert!(!forged_assessment.safe_to_resume);
    }
}
