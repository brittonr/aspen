//! Fencing-token installation for lock and election claims, with its refusals.

struct ClaimSpec<'a> {
    service: &'a str,
    key: &'a str,
    token: u64,
}

fn claim(spec: ClaimSpec<'_>) -> crate::committed::ControlTokenClaim {
    crate::committed::ControlTokenClaim {
        service: spec.service.to_owned(),
        key: spec.key.to_owned(),
        owner: "owner".to_owned(),
        token: spec.token,
        lease_epoch: spec.token,
        lease_expires_at: 70,
    }
}

// r[verify molten.coordination.no_std_coordination_and_registry_kernel]
#[test]
fn lock_and_election_claims_install_the_entry_carrying_the_bound_token_ref() {
    let mut state = crate::committed::ControlState::default();
    crate::tokens::install_token_claim(
        &mut state,
        &claim(ClaimSpec {
            service: crate::vocab::SERVICE_LOCK,
            key: "resource:a",
            token: 4,
        }),
        &super::support::content_ref('4'),
    )
    .expect("lock");
    crate::tokens::install_token_claim(
        &mut state,
        &claim(ClaimSpec {
            service: crate::vocab::SERVICE_ELECTION,
            key: "election:a",
            token: 5,
        }),
        &super::support::content_ref('5'),
    )
    .expect("election");
    let lock = &state.locks["resource:a"];
    assert_eq!(lock.owner, "owner");
    assert_eq!(lock.token, 4);
    assert_eq!(lock.lease_epoch, 4);
    assert_eq!(lock.lease_expires_at, 70);
    assert_eq!(lock.token_ref, super::support::content_ref('4'));
    let election = &state.elections["election:a"];
    assert_eq!(election.leader, "owner");
    assert_eq!(election.token, 5);
    assert_eq!(election.token_ref, super::support::content_ref('5'));
}

// r[verify molten.coordination.no_std_coordination_and_registry_kernel]
#[test]
fn claims_for_tokenless_services_or_current_holders_are_refused() {
    let mut state = super::support::leased_state(super::support::LeaseExpiries {
        now: 0,
        lock_expiry: 10,
        election_expiry: 10,
    });
    let unchanged = state.clone();
    let error = crate::tokens::install_token_claim(
        &mut state,
        &claim(ClaimSpec {
            service: crate::vocab::SERVICE_QUEUE,
            key: "queue:a",
            token: 6,
        }),
        &super::support::content_ref('6'),
    )
    .expect_err("queue issues no token");
    assert_eq!(error.to_string(), "coordination service queue issues no fencing token");
    assert_eq!(state, unchanged);
    let error = crate::tokens::install_token_claim(
        &mut state,
        &claim(ClaimSpec {
            service: crate::vocab::SERVICE_LOCK,
            key: "resource:lock",
            token: 6,
        }),
        &super::support::content_ref('6'),
    )
    .expect_err("displacing claim");
    assert_eq!(error, crate::denial::ControlError::DisplacedHolder {
        service: crate::vocab::SERVICE_LOCK.to_owned(),
        key: "resource:lock".to_owned(),
    });
    assert_eq!(error.to_string(), "coordination lock token claim for resource:lock would displace a current holder");
}
