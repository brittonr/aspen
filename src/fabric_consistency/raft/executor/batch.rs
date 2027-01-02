use super::*;

struct IntentAdmission {
    is_guarded: bool,
    has_prepend: bool,
    effect_count: usize,
    /// Whether the transition handles the replica's own election timeout.
    is_after_timeout: bool,
}

/// Completed observations and tolerated send failures of one fenced batch, in effect order.
struct Progress {
    completed: Vec<ReplicaEffectObservation>,
    transport_failures: Vec<ReplicaSendFailureObservation>,
}

/// An effect that failed in a way Raft cannot tolerate: its kind and diagnostic.
struct EffectFailure {
    kind: ReplicaEffectKind,
    diagnostic: String,
}

pub(super) async fn execute_planned_transition<P: LiveReplicaEffectPorts>(
    retained: &ReplicaState,
    planned: ReplicaTransition,
    ports: &mut P,
    is_after_timeout: bool,
) -> ReplicaExecutionOutcome {
    // Borrow the planned payloads: fencing must not duplicate commands or entries.
    let is_guarded = planned.effects.iter().any(effects::requires_durable_intent);
    let has_prepend = is_guarded && !matches!(planned.effects.first(), Some(ReplicaEffect::PersistHardState { .. }));
    let has_clear = is_guarded && !matches!(planned.next.rejoin, ReplicaRejoin::Recovering(_));
    let effect_count = planned
        .effects
        .len()
        .saturating_add(usize::from(has_prepend))
        .saturating_add(usize::from(has_clear));
    if effect_count > retained.profile.max_effects_per_step || u32::try_from(effect_count).is_err() {
        return ReplicaExecutionOutcome::Denied {
            retained: retained.clone(),
            diagnostic: "live Raft durable intent exceeds the admitted effect bound".to_string(),
        };
    }
    debug_assert!(effect_count <= retained.profile.max_effects_per_step);
    debug_assert!(effect_count >= planned.effects.len());
    execute_intents(retained, planned, ports, IntentAdmission {
        is_guarded,
        has_prepend,
        effect_count,
        is_after_timeout,
    })
    .await
}

/// Run the fenced batch in order. Every effect other than a send is an ordering barrier; the
/// consecutive sends between two barriers run as one round, concurrently across peers.
async fn execute_intents<P: LiveReplicaEffectPorts>(
    retained: &ReplicaState,
    planned: ReplicaTransition,
    ports: &mut P,
    admission: IntentAdmission,
) -> ReplicaExecutionOutcome {
    let mut progress = Progress {
        completed: Vec::with_capacity(admission.effect_count),
        transport_failures: Vec::with_capacity(admission.effect_count),
    };
    let mut index = 0;
    while index < admission.effect_count {
        let round = send_round_at(&planned, &admission, index);
        let executed = if round.is_empty() {
            let result = barrier_effect(retained, &planned, ports, &admission, index);
            progress.record(index, effect_kind_at(&planned, &admission, index), result).map(|()| 1)
        } else {
            let results = ports.send_round(&round).await;
            progress
                .record_round(
                    RoundSpan {
                        start: index,
                        len: round.len(),
                    },
                    results,
                )
                .map(|()| round.len())
        };
        match executed {
            Ok(count) => index = index.saturating_add(count),
            Err(failure) => {
                return ReplicaExecutionOutcome::Failed(Box::new(FailedReplicaTransition {
                    retained: effects::quarantine(retained),
                    planned: planned.next,
                    completed: progress.completed,
                    transport_failures: progress.transport_failures,
                    failed_kind: failure.kind,
                    diagnostic: failure.diagnostic,
                }));
            }
        }
    }
    debug_assert_eq!(index, admission.effect_count);
    debug_assert!(progress.completed.len() <= admission.effect_count);
    ReplicaExecutionOutcome::Applied(ExecutedReplicaTransition {
        next: planned.next,
        observations: progress.completed,
        transport_failures: progress.transport_failures,
    })
}

/// The planned effect at fenced position `index`; the prepended intent and the trailing clear
/// have none.
fn effect_at<'a>(
    planned: &'a ReplicaTransition,
    admission: &IntentAdmission,
    index: usize,
) -> Option<&'a ReplicaEffect> {
    index.checked_sub(usize::from(admission.has_prepend)).and_then(|offset| planned.effects.get(offset))
}

fn effect_kind_at(planned: &ReplicaTransition, admission: &IntentAdmission, index: usize) -> ReplicaEffectKind {
    effect_at(planned, admission, index).map_or(ReplicaEffectKind::PersistHardState, effects::effect_kind)
}

/// The envelopes of the consecutive sends starting at `index`; empty when that effect is a barrier.
fn send_round_at<'a>(
    planned: &'a ReplicaTransition,
    admission: &IntentAdmission,
    index: usize,
) -> Vec<&'a ReplicaMessageEnvelope> {
    (index..admission.effect_count)
        .map_while(|position| {
            let Some(ReplicaEffect::Send { envelope }) = effect_at(planned, admission, position) else {
                return None;
            };
            Some(envelope)
        })
        .collect()
}

fn barrier_effect<P: LiveReplicaEffectPorts>(
    retained: &ReplicaState,
    planned: &ReplicaTransition,
    ports: &mut P,
    admission: &IntentAdmission,
    index: usize,
) -> crate::failures::Result<String> {
    match effect_at(planned, admission, index) {
        Some(effect) => effects::execute_effect(
            ports,
            effect,
            HardStateRecovery::from(admission.is_guarded),
            &planned.next,
            admission.is_after_timeout,
        ),
        None if admission.has_prepend && index == 0 => {
            ports.persist_hard_state(retained.current_term, retained.voted_for.as_deref(), HardStateRecovery::Required)
        }
        None => ports.persist_hard_state(
            planned.next.current_term,
            planned.next.voted_for.as_deref(),
            HardStateRecovery::NotRequired,
        ),
    }
}

fn sequence_u32(index: usize, kind: ReplicaEffectKind) -> std::result::Result<u32, EffectFailure> {
    u32::try_from(index).map_err(|_| EffectFailure {
        kind,
        diagnostic: "live Raft effect sequence exceeds u32".to_string(),
    })
}

impl Progress {
    fn record(
        &mut self,
        index: usize,
        kind: ReplicaEffectKind,
        result: crate::failures::Result<String>,
    ) -> std::result::Result<(), EffectFailure> {
        // Admission checked the entire fenced batch fits the sequence domain.
        let sequence = sequence_u32(index, kind)?;
        let evidence_ref = result.map_err(|error| EffectFailure {
            kind,
            diagnostic: error.to_string(),
        })?;
        crate::codec::validate_content_ref(&evidence_ref).map_err(|error| EffectFailure {
            kind,
            diagnostic: format!("live Raft effect returned invalid evidence ref: {error}"),
        })?;
        self.completed.push(ReplicaEffectObservation {
            sequence,
            kind,
            evidence_ref,
        });
        Ok(())
    }

    /// Raft tolerates message loss: a failed send keeps the planned authority and later effects,
    /// especially timers, run without claiming its delivery.
    fn record_round(
        &mut self,
        span: RoundSpan,
        results: Vec<crate::failures::Result<String>>,
    ) -> std::result::Result<(), EffectFailure> {
        let mut results = results.into_iter();
        for offset in 0..span.len {
            let position = span.start.saturating_add(offset);
            let result = results.next().unwrap_or_else(|| {
                Err(crate::failures::Failure::invalid_harness(
                    "live Raft send round returned no result for an envelope",
                ))
            });
            match result {
                Ok(evidence_ref) => self.record(position, ReplicaEffectKind::Send, Ok(evidence_ref))?,
                Err(error) => self.transport_failures.push(ReplicaSendFailureObservation {
                    sequence: sequence_u32(position, ReplicaEffectKind::Send)?,
                    diagnostic: effects::bounded_transport_diagnostic(&error),
                }),
            }
        }
        Ok(())
    }
}

struct RoundSpan {
    start: usize,
    len: usize,
}
