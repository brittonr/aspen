//! Admission of a recorded stale-epoch replay transcript as fencing evidence.

const REPLAYS: [super::Kind; 3] = [
    super::Kind::SameTermReplay,
    super::Kind::FailoverReplay,
    super::Kind::RestartReplay,
];

// r[impl molten.testing.live_cohort_campaign]
pub fn validate(
    transcript: &super::Transcript,
    endpoints: &std::collections::BTreeSet<String>,
) -> Result<(), super::super::super::Denial> {
    let deny = |reason: &str| Err(super::super::super::Denial::new(format!("replay:{reason}")));
    if transcript.schema != super::SCHEMA {
        return deny("schema");
    }
    let is_ordered = transcript
        .steps
        .windows(2)
        .all(|pair| pair[0].kind <= pair[1].kind && pair[0].at_ns <= pair[1].at_ns);
    if !is_ordered {
        return deny("step-order");
    }
    let Some(captured) = last_committed(transcript, super::Kind::Capture) else {
        return deny("no-committed-capture");
    };
    let captured_term = fence(captured).ok_or_else(|| super::super::super::Denial::new("replay:capture-unsigned"))?;
    for kind in REPLAYS {
        let replays: Vec<&super::Step> = transcript.steps.iter().filter(|step| step.kind == kind).collect();
        if replays.is_empty() || !replays.iter().all(|step| is_denied_resend(step, captured)) {
            return deny(&format!("{kind:?}-not-denied"));
        }
    }
    for kind in [super::Kind::FailoverStop, super::Kind::Restart] {
        if !transcript.steps.iter().any(|step| step.kind == kind && step.exit == Some(0)) {
            return deny(&format!("{kind:?}-failed"));
        }
    }
    let failover = last_committed(transcript, super::Kind::FailoverRetry).and_then(fence);
    let Some(failover_term) = failover.filter(|term| *term > captured_term) else {
        return deny("failover-not-in-later-term");
    };
    let retry = last_committed(transcript, super::Kind::ResignedRetry);
    let is_fresh = retry.is_some_and(|retry| nonce(retry) != nonce(captured) && fence(retry) >= Some(failover_term));
    if !is_fresh {
        return deny("resigned-retry");
    }
    if !transcript.after.is_serving(endpoints) {
        return deny("cohort-not-serving-after");
    }
    debug_assert!(failover_term > captured_term);
    debug_assert_eq!(transcript.schema, super::SCHEMA);
    Ok(())
}

/// The signed request of the last `ok` step of `kind`.
fn last_committed(
    transcript: &super::Transcript,
    kind: super::Kind,
) -> Option<&crate::live_reliability::protocol::Request> {
    transcript
        .steps
        .iter()
        .rev()
        .filter(|step| step.kind == kind)
        .find(|step| {
            step.response
                .as_ref()
                .is_some_and(|response| response.outcome == crate::live_reliability::protocol::Outcome::Ok)
        })
        .and_then(|step| step.request.as_ref())
}

/// The captured request verbatim, denied before any effect by a node that judged it. A follower's
/// routing denial judged nothing, so it does not show the replay fenced.
fn is_denied_resend(step: &super::Step, captured: &crate::live_reliability::protocol::Request) -> bool {
    step.request.as_ref() == Some(captured)
        && step.response.as_ref().is_some_and(|response| {
            response.outcome == crate::live_reliability::protocol::Outcome::Fail
                && response.pre_effect_denial
                && !crate::live_reliability::protocol::is_routing_denial(response)
        })
}

fn fence(request: &crate::live_reliability::protocol::Request) -> Option<u64> {
    request.authorization.as_ref().map(|authorization| authorization.fence_term)
}

fn nonce(request: &crate::live_reliability::protocol::Request) -> Option<[u8; 32]> {
    request.authorization.as_ref().map(|authorization| authorization.nonce)
}
