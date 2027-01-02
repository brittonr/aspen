use crate::ports::ComputeBackendPort;

#[test]
fn actuator_rejects_exclusive_chip_double_claim_and_sets_device_env_vars() {
    let probed = super::probed_hybrid_host();
    let mut actuator = super::super::LiveHostActuator::from_probed(&probed, None, 100);

    let a1 = super::sample_allocation(
        super::AllocationTarget {
            id: "alloc-tt-1",
            view_id: "view:tenstorrent-0",
        },
        vec![molten_core::compute_capacity::Claim {
            pool_id: String::from("pool:tenstorrent-0"),
            quantity: 1,
        }],
        200,
    );
    let ev = actuator.activate(&a1).expect("first chip activation");
    assert!(ev.is_active);
    assert_eq!(ev.enforcement, molten_core::compute_capacity::EnforcementStrength::BackendFenced);
    assert!(actuator.is_resource_locked("pool:tenstorrent-0"));
    assert!(actuator.is_resource_locked("/dev/tenstorrent/0"));

    let plan = actuator.active_plan("alloc-tt-1").expect("active plan");
    assert_eq!(plan.env_vars.get("TT_VISIBLE_DEVICES").map(String::as_str), Some("0"));
    assert!(plan.to_json_string().contains("\"TT_VISIBLE_DEVICES\":\"0\""));

    // Second allocation attempting to double-book chip 0 MUST fail closed with no effect.
    let a2 = super::sample_allocation(
        super::AllocationTarget {
            id: "alloc-tt-2",
            view_id: "view:tenstorrent-0",
        },
        vec![molten_core::compute_capacity::Claim {
            pool_id: String::from("pool:tenstorrent-0"),
            quantity: 1,
        }],
        200,
    );
    let err = actuator.activate(&a2).expect_err("double-book must be rejected");
    assert!(!err.has_possible_effect);
    assert!(err.message.contains("already locked"));

    // Chip 1 is still free and can be booked independently.
    let a3 = super::sample_allocation(
        super::AllocationTarget {
            id: "alloc-tt-3",
            view_id: "view:tenstorrent-1",
        },
        vec![molten_core::compute_capacity::Claim {
            pool_id: String::from("pool:tenstorrent-1"),
            quantity: 1,
        }],
        200,
    );
    actuator.activate(&a3).expect("second chip succeeds");
    assert_eq!(
        actuator
            .active_plan("alloc-tt-3")
            .expect("plan 3")
            .env_vars
            .get("TT_VISIBLE_DEVICES")
            .map(String::as_str),
        Some("1")
    );
}

#[test]
fn actuator_rejects_duplicate_pool_claims_and_exclusive_device_bypass() {
    let probed = super::probed_hybrid_host();
    let mut actuator = super::super::LiveHostActuator::from_probed(&probed, None, 100);
    let gib = 1024 * 1024 * 1024_u64;

    // B1: Duplicate pool_id claims in a single allocation MUST fail closed.
    let dup = super::sample_allocation(
        super::AllocationTarget {
            id: "alloc-dup",
            view_id: "view:amd-gpu-0",
        },
        vec![
            molten_core::compute_capacity::Claim {
                pool_id: String::from("pool:amd-gpu-0-memory"),
                quantity: 10 * gib,
            },
            molten_core::compute_capacity::Claim {
                pool_id: String::from("pool:amd-gpu-0-memory"),
                quantity: 10 * gib,
            },
        ],
        200,
    );
    let dup_err = actuator.activate(&dup).expect_err("duplicate pool_id denied");
    assert!(!dup_err.has_possible_effect);
    assert!(dup_err.message.contains("duplicate pool_id"));

    // B4: Locking nvidia-0 chip MUST block a second reservation from claiming nvidia-0-vram!
    let nv_chip = super::sample_allocation(
        super::AllocationTarget {
            id: "alloc-nv-chip",
            view_id: "view:nvidia-0",
        },
        vec![molten_core::compute_capacity::Claim {
            pool_id: String::from("pool:nvidia-0-chip"),
            quantity: 1,
        }],
        200,
    );
    actuator.activate(&nv_chip).expect("lock nvidia-0 chip");
    let nv_vram_bypass = super::sample_allocation(
        super::AllocationTarget {
            id: "alloc-nv-vram-bypass",
            view_id: "view:nvidia-0",
        },
        vec![molten_core::compute_capacity::Claim {
            pool_id: String::from("pool:nvidia-0-vram"),
            quantity: 4 * gib,
        }],
        200,
    );
    let bypass_err = actuator
        .activate(&nv_vram_bypass)
        .expect_err("vram claim must not bypass exclusive /dev/nvidia0 lock");
    assert!(!bypass_err.has_possible_effect);
    assert!(bypass_err.message.contains("already locked"));
}

#[test]
fn actuator_rejects_vram_oversubscription_stale_leases_and_mismatched_re_activation() {
    let probed = super::probed_hybrid_host();
    let mut actuator = super::super::LiveHostActuator::from_probed(&probed, None, 100);

    let gib = 1024 * 1024 * 1024_u64;
    let a1 = super::sample_allocation(
        super::AllocationTarget {
            id: "alloc-gpu-1",
            view_id: "view:amd-gpu-0",
        },
        vec![molten_core::compute_capacity::Claim {
            pool_id: String::from("pool:amd-gpu-0-memory"),
            quantity: 10 * gib,
        }],
        200,
    );
    let ev1 = actuator.activate(&a1).expect("first 10 GiB");
    // Identical unexpired re-activation is idempotent.
    assert_eq!(actuator.activate(&a1).expect("idempotent re-activate"), ev1);

    // Mutated claims on same allocation_id/generation MUST fail closed.
    let mut mutated = a1.clone();
    mutated.claims[0].quantity = 2 * gib;
    assert!(actuator.activate(&mutated).is_err());

    // Advancing clock past valid_until makes idempotent re-activation fail closed.
    actuator.advance_clock(200).expect("advance clock");
    assert!(actuator.activate(&a1).is_err());

    // Backwards clock jump rejected fail-closed.
    assert!(actuator.advance_clock(199).is_err());
}
