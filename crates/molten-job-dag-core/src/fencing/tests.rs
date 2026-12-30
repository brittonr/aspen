use super::*;

#[test]
fn fenced_job_registry_rejects_stale_worker_after_failover_and_reclaim() {
    let mut reg = FencedJobOwnershipRegistry::new();
    reg.register_job("blake3:job-01").expect("register job");

    let fence1 = JobFenceToken {
        term: 1,
        log_index: 10,
        sequence: 1,
    };
    let fence2 = JobFenceToken {
        term: 2,
        log_index: 14,
        sequence: 2,
    };

    let c1 = reg
        .claim_job(JobClaimRequest {
            job_ref: "blake3:job-01",
            owner_node: "worker-a",
            worker_session: "sess-a",
            fence: fence1,
            lease_ticks: 25,
            now_tick: 100,
        })
        .expect("worker-a claims job");
    assert_eq!(c1.attempt, 1);
    assert_eq!(c1.lease_until_tick, 125);
    reg.start_job("blake3:job-01", "worker-a", fence1, 102).expect("worker-a starts");

    // Concurrent claim before lease expiry fails.
    assert!(matches!(
        reg.claim_job(JobClaimRequest {
            job_ref: "blake3:job-01",
            owner_node: "worker-b",
            worker_session: "sess-b",
            fence: fence2,
            lease_ticks: 25,
            now_tick: 115,
        }),
        Err(JobFenceError::AlreadyHeld { .. })
    ));

    // Lease expires at tick 125 -> reclaim returns job to Queued while preserving high-water fence.
    let reclaimed = reg.reclaim_expired(125).expect("reclaim expired");
    assert_eq!(reclaimed, vec!["blake3:job-01".to_string()]);

    // Stale worker-a cannot reclaim with equal/lower fence1.
    assert_eq!(
        reg.claim_job(JobClaimRequest {
            job_ref: "blake3:job-01",
            owner_node: "worker-a",
            worker_session: "sess-a",
            fence: fence1,
            lease_ticks: 25,
            now_tick: 126,
        }),
        Err(JobFenceError::StaleFenceToken {
            job_ref: "blake3:job-01".into(),
            high_water: fence1,
            presented: fence1,
        })
    );

    // Worker-b claims with strictly higher fence2 and starts execution.
    let c2 = reg
        .claim_job(JobClaimRequest {
            job_ref: "blake3:job-01",
            owner_node: "worker-b",
            worker_session: "sess-b",
            fence: fence2,
            lease_ticks: 30,
            now_tick: 126,
        })
        .expect("worker-b takes over");
    assert_eq!(c2.attempt, 2);
    reg.start_job("blake3:job-01", "worker-b", fence2, 127).expect("worker-b starts");

    // Stale worker-a wakes up and tries to complete or fail the job with fence1 -> REJECTED!
    assert_eq!(
        reg.complete_job("blake3:job-01", "worker-a", fence1, "blake3:stale-receipt", 130),
        Err(JobFenceError::StaleFenceToken {
            job_ref: "blake3:job-01".into(),
            high_water: fence2,
            presented: fence1,
        })
    );
    assert_eq!(
        reg.fail_job("blake3:job-01", "worker-a", fence1, "stale failure", 130),
        Err(JobFenceError::StaleFenceToken {
            job_ref: "blake3:job-01".into(),
            high_water: fence2,
            presented: fence1,
        })
    );

    // Active worker-b completes cleanly with fence2.
    let done = reg
        .complete_job("blake3:job-01", "worker-b", fence2, "blake3:valid-receipt", 135)
        .expect("worker-b completes");
    assert_eq!(done.phase, JobOwnershipPhase::Completed);
    assert_eq!(done.last_receipt_ref.as_deref(), Some("blake3:valid-receipt"));
    let _packed = done.to_packed_value();

    // Further mutation after terminal Completed is rejected even with higher fence.
    let fence3 = JobFenceToken {
        term: 3,
        log_index: 20,
        sequence: 3,
    };
    assert_eq!(
        reg.claim_job(JobClaimRequest {
            job_ref: "blake3:job-01",
            owner_node: "worker-c",
            worker_session: "sess-c",
            fence: fence3,
            lease_ticks: 30,
            now_tick: 140,
        }),
        Err(JobFenceError::JobTerminal {
            job_ref: "blake3:job-01".into(),
            phase: JobOwnershipPhase::Completed,
        })
    );

    // Rejected calls with now_tick = u64::MAX must NOT poison logical_tick.
    assert!(matches!(
        reg.complete_job("blake3:job-01", "worker-a", fence1, "blake3:stale", u64::MAX),
        Err(JobFenceError::JobTerminal { .. })
    ));
    assert!(matches!(
        reg.claim_job(JobClaimRequest {
            job_ref: "blake3:job-01",
            owner_node: "worker-c",
            worker_session: "sess-c",
            fence: fence3,
            lease_ticks: 30,
            now_tick: u64::MAX,
        }),
        Err(JobFenceError::EmptyField("lease_ticks"))
    ));
    assert_eq!(reg.logical_tick(), 135);
}
