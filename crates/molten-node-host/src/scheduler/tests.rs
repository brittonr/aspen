//! Unit test fixtures and suites for [`super::ComputeAgent`] and [`super::host_fs`].

#[path = "tests/hostfs.rs"]
mod hostfs;
#[path = "tests/agent.rs"]
mod worker;

struct SampleOfferSpec<'a> {
    host_id: &'a str,
    revision: u64,
    observed_at: u64,
}

fn sample_offer(spec: SampleOfferSpec<'_>) -> molten_core::compute_capacity::Offer {
    let SampleOfferSpec {
        host_id,
        revision,
        observed_at,
    } = spec;
    molten_core::compute_capacity::Offer {
        schema: String::from(molten_core::compute_capacity::OFFER_SCHEMA),
        host_id: String::from(host_id),
        host_incarnation: String::from("inc-1"),
        device_incarnation: String::from("dev-1"),
        provider_profile_ref: String::from("blake3:0000000000000000000000000000000000000000000000000000000000000001"),
        source_profile_ref: String::from("blake3:0000000000000000000000000000000000000000000000000000000000000002"),
        revision,
        topology_generation: 1,
        observed_at,
        observation_charge_cursor: None,
        expires_at: observed_at.saturating_add(10),
        health: molten_core::compute_capacity::Health::Healthy,
        label_authority: molten_core::fabric_membership::LabelAuthority::Measured,
        compatibility: molten_core::compute_capacity::Compatibility {
            backend: Some(String::from("tenstorrent")),
            runtime: Some(String::from("linux-native")),
            architecture: Some(String::from("x86_64-linux")),
            topology: Some(String::from("p150a-x2")),
            qualification_refs: vec![String::from(
                "blake3:0000000000000000000000000000000000000000000000000000000000000003",
            )],
        },
        pools: vec![molten_core::compute_capacity::Pool {
            id: String::from("pool:tenstorrent-0"),
            kind: molten_core::compute_capacity::PoolKind::Chips,
            authority_id: String::from("authority:britton-desktop"),
            total: 1,
            allocatable: 1,
            observed_used: Some(0),
            observed_free: Some(1),
            is_observation_debited: false,
        }],
        views: vec![molten_core::compute_capacity::View {
            id: String::from("view:tt-chip-0"),
            device_id: String::from("tenstorrent-0"),
            partition_id: None,
            granularity: molten_core::compute_capacity::Granularity::Chip,
            backing_pools: vec![String::from("pool:tenstorrent-0")],
            is_grouping_enforced: true,
        }],
    }
}
