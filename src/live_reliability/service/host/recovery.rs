/// Per-sample public read deadline ceiling, matching the admitted client deadline bound.
const MAX_SAMPLE_DEADLINE_MS: u128 = 120_000;

pub(in super::super) async fn recover(
    host: &mut super::super::runner::runtime::Host,
    request: &super::super::super::protocol::Request,
) -> super::super::super::protocol::Response {
    let bounds = &host.admission.profile.recovery;
    let required = bounds.stable_membership_observations;
    let timeout = std::time::Duration::from_millis(request.deadline_ms.min(bounds.timeout_ms));
    let mut deadline = match crate::fabric_time::SupervisionDeadline::after(timeout) {
        Ok(deadline) => deadline,
        Err(error) => return super::super::super::protocol::uncertain(request, error.to_string()),
    };
    // Each recovery's samples take read refs no earlier recovery of this host used. A reused
    // ref meets an earlier recovery's read while that read is still pending at the leader and
    // is refused as retryable, and acknowledgements are keyed by ref, so a late one for the
    // earlier read would count toward this one.
    // r[impl molten.consensus.reliability_recovery_read_refs]
    let round = host.recovery_rounds;
    host.recovery_rounds = round.wrapping_add(1);
    let mut observed = None;
    for sample in 0..required {
        let remaining = match deadline.remaining() {
            Ok(remaining) if !remaining.is_zero() => remaining,
            Ok(_) => {
                return super::super::super::protocol::uncertain(request, "stable-membership-recovery-deadline".into());
            }
            Err(error) => return super::super::super::protocol::uncertain(request, error.to_string()),
        };
        let Ok(deadline_ms) = u64::try_from(remaining.as_millis().clamp(1, MAX_SAMPLE_DEADLINE_MS)) else {
            return super::super::super::protocol::uncertain(request, "stable-membership-recovery-deadline".into());
        };
        let mut probe = request.clone();
        probe.deadline_ms = deadline_ms;
        probe.operation = Some(sample_operation(SampleTarget {
            round,
            sample,
            process: &host.admission.profile.clients[0],
            object_key: host.replica.ports().application.handler().object_key(),
        }));
        let response = host.perform(&probe, false).await;
        if response.outcome != super::super::super::protocol::Outcome::Ok {
            return super::super::super::protocol::uncertain(request, "recovery-quorum-currentness-unavailable".into());
        }
        let state = host.replica.state();
        let current = (state.membership.membership_ref.clone(), state.profile.service_generation);
        if observed.as_ref().is_some_and(|previous| previous != &current) {
            return super::super::super::protocol::uncertain(request, "membership-changed-during-recovery".into());
        }
        observed = Some(current);
    }
    let Some((membership_ref, generation)) = observed else {
        return super::super::super::protocol::uncertain(request, "no-stable-membership-observations".into());
    };
    debug_assert!(required > 0);
    debug_assert!(!membership_ref.is_empty());
    super::super::super::protocol::response(
        request,
        super::super::super::protocol::Outcome::Ok,
        serde_json::json!({
            "ready":true, "stable_membership":true, "stable_membership_observations":required,
            "membership_ref":membership_ref, "generation":generation,
        }),
        None,
    )
}

#[derive(Clone, Copy)]
pub(in super::super) struct SampleTarget<'a> {
    pub(in super::super) round: u64,
    pub(in super::super) sample: u32,
    pub(in super::super) process: &'a str,
    pub(in super::super) object_key: &'a str,
}

/// The quorum read of sample `target.sample` of recovery `target.round`, as `target.process` on
/// `target.object_key`.
pub(in super::super) fn sample_operation(target: SampleTarget<'_>) -> serde_json::Value {
    serde_json::json!({
        "id":format!("recovery-{}-sample-{}", target.round, target.sample), "process":target.process,
        "function":"read", "object_key":target.object_key,
    })
}
