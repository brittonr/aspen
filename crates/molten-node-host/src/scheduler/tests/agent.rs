#[test]
fn compute_agent_publishes_on_2s_cadence_and_reaps_expired_reservations() {
    let mut agent =
        super::super::ComputeAgent::new(super::super::ComputeAgentConfig::new("britton-desktop")).expect("agent");
    let sink = crate::observability::BufferedTelemetrySink::new(32);

    // First tick at t=1000ms publishes immediately.
    let out1 = agent
        .tick_publish(1_000, &sink, |now_s| {
            Ok(super::sample_offer(super::SampleOfferSpec {
                host_id: "britton-desktop",
                revision: 1,
                observed_at: now_s,
            }))
        })
        .expect("tick 1");
    assert_eq!(out1, super::super::ComputeOfferPublishOutcome::Published {
        revision: 1,
        pools: 1,
        views: 1,
    });

    // Tick at t=2500ms (< 3000ms) is skipped.
    let out2 = agent
        .tick_publish(2_500, &sink, |now_s| {
            Ok(super::sample_offer(super::SampleOfferSpec {
                host_id: "britton-desktop",
                revision: 2,
                observed_at: now_s,
            }))
        })
        .expect("tick 2");
    assert_eq!(out2, super::super::ComputeOfferPublishOutcome::Skipped { next_due_ms: 3_000 });

    // Insert a short-lived reservation expiring at epoch 3s.
    agent
        .ledger_mut()
        .record_reservation(molten_core::compute_capacity::Allocation {
            schema: String::from(molten_core::compute_capacity::RESERVATION_SCHEMA),
            id: String::from("alloc-1"),
            host_id: String::from("britton-desktop"),
            host_incarnation: String::from("inc-1"),
            device_incarnation: String::from("dev-1"),
            offer_revision: 1,
            topology_generation: 1,
            charge_cursor: 1,
            charge_at: 1,
            valid_until: 3,
            authority_ids: vec![String::from("authority:britton-desktop")],
            view_id: String::from("view:tt-chip-0"),
            granularity: molten_core::compute_capacity::Granularity::Chip,
            consumer_id: String::from("consumer-a"),
            operation_id: String::from("op-1"),
            attempt_id: String::from("att-1"),
            owner_generation: 1,
            grant_ref: String::from("grant-1"),
            claims: vec![molten_core::compute_capacity::Claim {
                pool_id: String::from("pool:tenstorrent-0"),
                quantity: 1,
            }],
            serving_allocation_id: None,
            kind: molten_core::compute_capacity::AllocationKind::Execution,
            status: molten_core::compute_capacity::ReservationStatus::Active,
            enforcement: molten_core::compute_capacity::EnforcementStrength::BackendFenced,
            activation_backend_ref: Some(String::from("act-1")),
        })
        .expect("record reservation");
    assert_eq!(agent.metrics().reservations_active, 1);

    // Tick at t=3000ms reaps expired reservation and publishes revision 2.
    let out3 = agent
        .tick_publish(3_000, &sink, |now_s| {
            Ok(super::sample_offer(super::SampleOfferSpec {
                host_id: "britton-desktop",
                revision: 2,
                observed_at: now_s,
            }))
        })
        .expect("tick 3");
    assert_eq!(out3, super::super::ComputeOfferPublishOutcome::Published {
        revision: 2,
        pools: 1,
        views: 1,
    });
    let m = agent.metrics();
    assert_eq!(m.offers_published_total, 2);
    assert_eq!(m.last_offer_revision, 2);
    assert_eq!(m.reservations_active, 0);
    assert_eq!(m.reservations_reaped_total, 1);
}

#[test]
fn compute_agent_rejects_mismatched_offer_machine_id() {
    let mut agent = super::super::ComputeAgent::new(super::super::ComputeAgentConfig::new("aspen1")).expect("agent");
    let sink = crate::observability::BufferedTelemetrySink::new(8);
    let err = agent.tick_publish(1_000, &sink, |now_s| {
        Ok(super::sample_offer(super::SampleOfferSpec {
            host_id: "aspen2",
            revision: 1,
            observed_at: now_s,
        }))
    });
    assert!(err.is_err());
    assert_eq!(agent.metrics().offers_published_total, 0);
}
