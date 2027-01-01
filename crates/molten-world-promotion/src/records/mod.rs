mod grant;
mod identity;
mod material;
mod persistence;

pub use grant::*;
pub use identity::*;
pub use material::*;
use molten_core::world_promotion::*;
pub use persistence::*;

pub const WORLD_PROMOTION_PLAN_SCHEMA: &str = "molten.world-promotion-plan.v2";
pub const WORLD_PROMOTION_PLAN_SCHEMA_V1: &str = "molten.world-promotion-plan.v1";
pub const WORLD_RELEASE_RESERVATION_SCHEMA: &str = "molten.world-release-reservation.v1";
pub const WORLD_RELEASE_ATTEMPT_SCHEMA: &str = "molten.world-release-attempt.v2";
pub const WORLD_RELEASE_OBSERVATION_SCHEMA: &str = "molten.world-release-observation.v1";

const PROMOTION_PLAN_RECORD: &str = "world-promotion-plan";
const RESERVATION_RECORD: &str = "world-release-reservation";
const ATTEMPT_RECORD: &str = "world-release-attempt";
const OBSERVATION_RECORD: &str = "world-release-observation";
const RESERVATION_FIELD_COUNT: u64 = 11;
const ATTEMPT_FIELD_COUNT: u64 = 8;

pub type CanonicalWorldPromotionRecord = molten_preserves_shell::CanonicalPreservesRecord;

pub fn canonical_promotion_plan(
    plan: &WorldPromotionPlan,
) -> molten_node_host::error::Result<CanonicalWorldPromotionRecord> {
    require_non_claims(&plan.non_claims)?;
    canonical(molten_preserves_shell::record(PROMOTION_PLAN_RECORD, vec![
        molten_preserves_shell::string(WORLD_PROMOTION_PLAN_SCHEMA),
        named("plan-ref", string(plan.plan_ref.as_str())),
        named("operation-ref", string(plan.operation_ref.as_str())),
        named("request-ref", string(plan.identity.canonical_request_ref.as_str())),
        named("attempt-ref", string(plan.identity.attempt_ref.as_str())),
        named("generation", number(plan.identity.generation)),
        named("branch-id", string(plan.after.branch_id.as_str())),
        named("before-head", string(plan.before.head.as_str())),
        named("before-generation", number(plan.before.generation)),
        named("after-head", string(plan.after.head.as_str())),
        named("after-generation", number(plan.after.generation)),
        named(
            "reservations",
            sequence(
                plan.reservations.iter().map(|reservation| string(reservation.reservation_ref.as_str())).collect(),
            ),
        ),
        named("external-effects-completed", boolean(plan.external_effects_completed)),
        non_claims(),
    ]))
}

pub fn canonical_reservation(
    reservation: &WorldReleaseReservation,
) -> molten_node_host::error::Result<CanonicalWorldPromotionRecord> {
    canonical(molten_preserves_shell::record(RESERVATION_RECORD, vec![
        molten_preserves_shell::string(WORLD_RELEASE_RESERVATION_SCHEMA),
        named("reservation-ref", string(reservation.reservation_ref.as_str())),
        named("promotion-ref", string(reservation.promotion_ref.as_str())),
        named("operation-ref", string(reservation.operation_ref.as_str())),
        named("candidate-head", string(reservation.candidate_head.as_str())),
        named("intent-ref", string(reservation.intent_ref.as_str())),
        named("semantic-ref", string(reservation.semantic_ref.as_str())),
        named("handler-ref", string(reservation.handler_ref.as_str())),
        named("adapter-ref", string(reservation.adapter_ref.as_str())),
        named("generation", number(reservation.generation)),
        named("state", string(reservation.state.as_str())),
    ]))
}

pub fn parse_reservation(bytes: &[u8]) -> molten_node_host::error::Result<WorldReleaseReservation> {
    let decoded = molten_preserves_shell::strict_canonical_decode(bytes)?;
    let fields =
        molten_preserves_shell::simple_record_fields(&decoded.value, RESERVATION_RECORD, RESERVATION_FIELD_COUNT)?;
    require_schema(&fields[0], WORLD_RELEASE_RESERVATION_SCHEMA)?;
    let reservation = WorldReleaseReservation {
        reservation_ref: WorldReleaseReservationRef::new(content_ref(&fields[1], "reservation-ref")?)
            .map_err(reference_error)?,
        promotion_ref: WorldPromotionPlanRef::new(content_ref(&fields[2], "promotion-ref")?)
            .map_err(reference_error)?,
        operation_ref: WorldPromotionOperationRef::new(content_ref(&fields[3], "operation-ref")?)
            .map_err(reference_error)?,
        candidate_head: molten_core::world_commit::WorldCommitRef::new(content_ref(&fields[4], "candidate-head")?)
            .map_err(world_commit_error)?,
        intent_ref: WorldEffectIntentRef::new(content_ref(&fields[5], "intent-ref")?).map_err(reference_error)?,
        semantic_ref: WorldSemanticIntentRef::new(content_ref(&fields[6], "semantic-ref")?).map_err(reference_error)?,
        handler_ref: WorldPromotionHandlerRef::new(content_ref(&fields[7], "handler-ref")?).map_err(reference_error)?,
        adapter_ref: WorldPromotionAdapterRef::new(content_ref(&fields[8], "adapter-ref")?).map_err(reference_error)?,
        generation: u64_field(&fields[9], "generation")?,
        state: WorldReleaseState::parse(&string_field(&fields[10], "state")?)
            .ok_or_else(|| molten_node_host::error::Failure::invalid_harness("unsupported world release state"))?,
    };
    let canonical = canonical_reservation(&reservation)?;
    if canonical.bytes != decoded.canonical_bytes {
        return Err(molten_node_host::error::Failure::invalid_harness("world reservation bytes are not canonical"));
    }
    Ok(reservation)
}

pub fn canonical_attempt(
    record: &WorldAttemptRecord,
) -> molten_node_host::error::Result<CanonicalWorldPromotionRecord> {
    canonical_attempt_record(ATTEMPT_RECORD, WORLD_RELEASE_ATTEMPT_SCHEMA, record)
}

pub fn canonical_observation(
    record: &WorldAttemptRecord,
) -> molten_node_host::error::Result<CanonicalWorldPromotionRecord> {
    canonical_attempt_record(OBSERVATION_RECORD, WORLD_RELEASE_OBSERVATION_SCHEMA, record)
}

fn canonical_attempt_record(
    label: &'static str,
    schema: &'static str,
    record: &WorldAttemptRecord,
) -> molten_node_host::error::Result<CanonicalWorldPromotionRecord> {
    canonical(molten_preserves_shell::record(label, vec![
        molten_preserves_shell::string(schema),
        named("reservation-ref", string(record.reservation_ref.as_str())),
        named("attempt-ref", string(record.attempt_ref.as_str())),
        named("state", string(record.state.as_str())),
        named("observation-ref", optional(record.observation_ref.as_ref().map(WorldReleaseObservationRef::as_str))),
        named("outcome", string(record.outcome.as_str())),
        named("external-completion-proven", boolean(record.external_completion_proven)),
        non_claims(),
    ]))
}

pub fn parse_attempt(bytes: &[u8]) -> molten_node_host::error::Result<WorldAttemptRecord> {
    let decoded = molten_preserves_shell::strict_canonical_decode(bytes)?;
    let fields = molten_preserves_shell::simple_record_fields(&decoded.value, ATTEMPT_RECORD, ATTEMPT_FIELD_COUNT)?;
    require_schema(&fields[0], WORLD_RELEASE_ATTEMPT_SCHEMA)?;
    let non_claim_field = named_value(&fields[7], "non-claims")?;
    let non_claim_values =
        molten_preserves_shell::required_sequence_field(&non_claim_field, "world promotion non-claims")?;
    let parsed_non_claims = non_claim_values
        .iter()
        .map(|value| molten_preserves_shell::required_string_field(value, "world promotion non-claim"))
        .collect::<molten_node_host::error::Result<Vec<_>>>()?;
    require_non_claims(&parsed_non_claims)?;
    let record = WorldAttemptRecord {
        reservation_ref: WorldReleaseReservationRef::new(content_ref(&fields[1], "reservation-ref")?)
            .map_err(reference_error)?,
        attempt_ref: WorldReleaseAttemptRef::new(content_ref(&fields[2], "attempt-ref")?).map_err(reference_error)?,
        state: WorldReleaseState::parse(&string_field(&fields[3], "state")?)
            .ok_or_else(|| molten_node_host::error::Failure::invalid_harness("unsupported world attempt state"))?,
        observation_ref: molten_preserves_shell::optional_content_ref_string(
            &named_value(&fields[4], "observation-ref")?,
            "world attempt observation ref",
        )?
        .map(WorldReleaseObservationRef::new)
        .transpose()
        .map_err(reference_error)?,
        outcome: WorldAttemptOutcome::parse(&string_field(&fields[5], "outcome")?)
            .ok_or_else(|| molten_node_host::error::Failure::invalid_harness("unsupported world attempt outcome"))?,
        external_completion_proven: bool_field(&fields[6], "external-completion-proven")?,
    };
    let canonical = canonical_attempt(&record)?;
    if canonical.bytes != decoded.canonical_bytes {
        return Err(molten_node_host::error::Failure::invalid_harness("world attempt bytes are not canonical"));
    }
    Ok(record)
}

fn canonical(value: preserves::IOValue) -> molten_node_host::error::Result<CanonicalWorldPromotionRecord> {
    molten_preserves_shell::canonical_preserves_record(value)
}

// r[impl molten.world_promotion.non_claims]
fn require_non_claims(non_claims: &[String]) -> molten_node_host::error::Result<()> {
    if non_claims != promotion_non_claims() {
        return Err(molten_node_host::error::Failure::invalid_harness("world promotion non-claims are incomplete"));
    }
    Ok(())
}

fn require_schema(value: &preserves::Value<preserves::IOValue>, expected: &str) -> molten_node_host::error::Result<()> {
    let actual = molten_preserves_shell::required_string_field(value, "world promotion schema")?;
    if actual == expected {
        Ok(())
    } else {
        Err(molten_node_host::error::Failure::invalid_harness("unsupported world promotion schema"))
    }
}

fn content_ref(value: &preserves::Value<preserves::IOValue>, label: &str) -> molten_node_host::error::Result<String> {
    molten_preserves_shell::required_content_ref_string(&named_value(value, label)?, label)
}

fn string_field(value: &preserves::Value<preserves::IOValue>, label: &str) -> molten_node_host::error::Result<String> {
    molten_preserves_shell::required_string_field(&named_value(value, label)?, label)
}

fn u64_field(value: &preserves::Value<preserves::IOValue>, label: &str) -> molten_node_host::error::Result<u64> {
    named_value(value, label)?
        .as_u64()
        .ok_or_else(|| molten_node_host::error::Failure::invalid_harness(format!("expected u64 for {label}")))?
        .map_err(|_| molten_node_host::error::Failure::invalid_harness(format!("u64 out of range for {label}")))
}

fn bool_field(value: &preserves::Value<preserves::IOValue>, label: &str) -> molten_node_host::error::Result<bool> {
    let value = named_value(value, label)?;
    if value.collect_simple_record("true", Some(0)).is_some() {
        Ok(true)
    } else if value.collect_simple_record("false", Some(0)).is_some() {
        Ok(false)
    } else {
        Err(molten_node_host::error::Failure::invalid_harness(format!("expected boolean for {label}")))
    }
}

fn named_value(
    value: &preserves::Value<preserves::IOValue>,
    label: &str,
) -> molten_node_host::error::Result<preserves::Value<preserves::IOValue>> {
    let fields = value
        .collect_simple_record(label, Some(1))
        .ok_or_else(|| molten_node_host::error::Failure::invalid_harness(format!("expected <{label} VALUE>")))?;
    Ok(fields[0].clone())
}

fn named(label: &'static str, value: preserves::IOValue) -> preserves::IOValue {
    molten_preserves_shell::record(label, vec![value])
}

fn string(value: impl AsRef<str>) -> preserves::IOValue {
    molten_preserves_shell::string(value.as_ref())
}

fn number(value: u64) -> preserves::IOValue {
    molten_preserves_shell::u64_value(value)
}

fn sequence(values: Vec<preserves::IOValue>) -> preserves::IOValue {
    molten_preserves_shell::sequence(values)
}

fn boolean(value: bool) -> preserves::IOValue {
    molten_preserves_shell::record(if value { "true" } else { "false" }, Vec::new())
}

fn optional(value: Option<&str>) -> preserves::IOValue {
    molten_preserves_shell::optional_string_value(value)
}

fn non_claims() -> preserves::IOValue {
    named("non-claims", sequence(WORLD_PROMOTION_NON_CLAIMS.iter().map(string).collect()))
}

fn reference_error(error: WorldPromotionReferenceError) -> molten_node_host::error::Failure {
    molten_node_host::error::Failure::invalid_harness(format!("invalid world promotion reference: {error:?}"))
}

fn world_commit_error(error: molten_core::world_commit::WorldCommitReferenceError) -> molten_node_host::error::Failure {
    molten_node_host::error::Failure::invalid_harness(format!("invalid world commit reference: {error:?}"))
}
