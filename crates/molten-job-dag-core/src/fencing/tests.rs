use super::*;

struct LeaseWindow {
    lease_ticks: u64,
    now_tick: u64,
}

fn holder(owner_node: &'static str, fence: ClaimFenceToken) -> FencedHolder<'static> {
    FencedHolder {
        job_ref: "blake3:job-01",
        owner_node,
        fence,
    }
}

fn claim_req(owner_node: &'static str, fence: ClaimFenceToken, window: LeaseWindow) -> ClaimRequest<'static> {
    let worker_session = match owner_node {
        "worker-a" => "sess-a",
        "worker-b" => "sess-b",
        _ => "sess-c",
    };
    ClaimRequest {
        job_ref: "blake3:job-01",
        owner_node,
        worker_session,
        fence,
        lease_ticks: window.lease_ticks,
        now_tick: window.now_tick,
    }
}

fn verify_failover_and_stale_rejection(
    reg: &mut FencedOwnershipTable,
    fence1: ClaimFenceToken,
    fence2: ClaimFenceToken,
) {
    // Lease expires at tick 125 -> reclaim returns job to Queued while preserving high-water fence.
    let reclaimed = reg.reclaim_expired(125).expect("reclaim expired");
    assert_eq!(reclaimed, vec!["blake3:job-01".to_string()]);

    // Stale worker-a cannot reclaim with equal/lower fence1.
    assert_eq!(
        reg.claim_job(claim_req("worker-a", fence1, LeaseWindow {
            lease_ticks: 25,
            now_tick: 126
        })),
        Err(ClaimFenceError::StaleFenceToken {
            job_ref: "blake3:job-01".into(),
            high_water: fence1,
            presented: fence1,
        })
    );

    // Worker-b claims with strictly higher fence2 and starts execution.
    let c2 = reg
        .claim_job(claim_req("worker-b", fence2, LeaseWindow {
            lease_ticks: 30,
            now_tick: 126,
        }))
        .expect("worker-b takes over");
    assert_eq!(c2.attempt, 2);
    reg.start_job(holder("worker-b", fence2), 127).expect("worker-b starts");

    // Stale worker-a wakes up and tries to complete or fail the job with fence1 -> REJECTED!
    assert_eq!(
        reg.complete_job(CompleteClaimRequest {
            holder: holder("worker-a", fence1),
            receipt_ref: "blake3:stale-receipt",
            now_tick: 130,
        }),
        Err(ClaimFenceError::StaleFenceToken {
            job_ref: "blake3:job-01".into(),
            high_water: fence2,
            presented: fence1,
        })
    );
    assert_eq!(
        reg.fail_job(FailClaimRequest {
            holder: holder("worker-a", fence1),
            diagnostic: "stale failure",
            now_tick: 130,
        }),
        Err(ClaimFenceError::StaleFenceToken {
            job_ref: "blake3:job-01".into(),
            high_water: fence2,
            presented: fence1,
        })
    );
}

fn verify_completion_and_terminal_guards(
    reg: &mut FencedOwnershipTable,
    fence1: ClaimFenceToken,
    fence2: ClaimFenceToken,
) {
    // Active worker-b completes cleanly with fence2.
    let done = reg
        .complete_job(CompleteClaimRequest {
            holder: holder("worker-b", fence2),
            receipt_ref: "blake3:valid-receipt",
            now_tick: 135,
        })
        .expect("worker-b completes");
    assert_eq!(done.phase, OwnershipPhase::Completed);
    assert_eq!(done.last_receipt_ref.as_deref(), Some("blake3:valid-receipt"));
    let _packed = done.to_packed_value();

    // Further mutation after terminal Completed is rejected even with higher fence.
    let fence3 = ClaimFenceToken {
        term: 3,
        log_index: 20,
        sequence: 3,
    };
    assert_eq!(
        reg.claim_job(claim_req("worker-c", fence3, LeaseWindow {
            lease_ticks: 30,
            now_tick: 140
        })),
        Err(ClaimFenceError::JobTerminal {
            job_ref: "blake3:job-01".into(),
            phase: OwnershipPhase::Completed,
        })
    );

    // Rejected calls with now_tick = u64::MAX must NOT poison logical_tick.
    assert!(matches!(
        reg.complete_job(CompleteClaimRequest {
            holder: holder("worker-a", fence1),
            receipt_ref: "blake3:stale",
            now_tick: u64::MAX,
        }),
        Err(ClaimFenceError::JobTerminal { .. })
    ));
    assert!(matches!(
        reg.claim_job(claim_req("worker-c", fence3, LeaseWindow {
            lease_ticks: 30,
            now_tick: u64::MAX
        })),
        Err(ClaimFenceError::EmptyField("lease_ticks"))
    ));
    assert_eq!(reg.logical_tick(), 135);
}

#[test]
fn fenced_registry_rejects_stale_worker_after_failover_and_reclaim() {
    let mut reg = FencedOwnershipTable::new();
    reg.register_job("blake3:job-01").expect("register job");

    let fence1 = ClaimFenceToken {
        term: 1,
        log_index: 10,
        sequence: 1,
    };
    let fence2 = ClaimFenceToken {
        term: 2,
        log_index: 14,
        sequence: 2,
    };

    let c1 = reg
        .claim_job(claim_req("worker-a", fence1, LeaseWindow {
            lease_ticks: 25,
            now_tick: 100,
        }))
        .expect("worker-a claims job");
    assert_eq!(c1.attempt, 1);
    assert_eq!(c1.lease_until_tick, 125);
    reg.start_job(holder("worker-a", fence1), 102).expect("worker-a starts");

    // Concurrent claim before lease expiry fails.
    assert!(matches!(
        reg.claim_job(claim_req("worker-b", fence2, LeaseWindow {
            lease_ticks: 25,
            now_tick: 115
        })),
        Err(ClaimFenceError::AlreadyHeld { .. })
    ));

    verify_failover_and_stale_rejection(&mut reg, fence1, fence2);
    verify_completion_and_terminal_guards(&mut reg, fence1, fence2);
}
