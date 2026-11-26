//! Fencing-token installation for lock and election claims, with its refusals.

use super::support::content_ref;
use super::support::leased_state;
use crate::error::CoordinationError;
use crate::state::CoordinationState;
use crate::state::CoordinationTokenClaim;
use crate::tokens::install_token_claim;
use crate::vocab::SERVICE_ELECTION;
use crate::vocab::SERVICE_LOCK;
use crate::vocab::SERVICE_QUEUE;

fn claim(service: &str, key: &str, token: u64) -> CoordinationTokenClaim {
    CoordinationTokenClaim {
        service: service.to_owned(),
        key: key.to_owned(),
        owner: "owner".to_owned(),
        token,
        lease_epoch: token,
        lease_expires_at: 70,
    }
}

// r[verify molten.coordination.no_std_coordination_and_registry_kernel]
#[test]
fn lock_and_election_claims_install_the_entry_carrying_the_bound_token_ref() {
    let mut state = CoordinationState::default();
    install_token_claim(&mut state, &claim(SERVICE_LOCK, "resource:a", 4), &content_ref('4')).expect("lock");
    install_token_claim(&mut state, &claim(SERVICE_ELECTION, "election:a", 5), &content_ref('5')).expect("election");
    let lock = &state.locks["resource:a"];
    assert_eq!(lock.owner, "owner");
    assert_eq!(lock.token, 4);
    assert_eq!(lock.lease_epoch, 4);
    assert_eq!(lock.lease_expires_at, 70);
    assert_eq!(lock.token_ref, content_ref('4'));
    let election = &state.elections["election:a"];
    assert_eq!(election.leader, "owner");
    assert_eq!(election.token, 5);
    assert_eq!(election.token_ref, content_ref('5'));
}

// r[verify molten.coordination.no_std_coordination_and_registry_kernel]
#[test]
fn claims_for_tokenless_services_or_current_holders_are_refused() {
    let mut state = leased_state(0, 10, 10);
    let unchanged = state.clone();
    let error = install_token_claim(&mut state, &claim(SERVICE_QUEUE, "queue:a", 6), &content_ref('6'))
        .expect_err("queue issues no token");
    assert_eq!(error.to_string(), "coordination service queue issues no fencing token");
    assert_eq!(state, unchanged);
    let error = install_token_claim(&mut state, &claim(SERVICE_LOCK, "resource:lock", 6), &content_ref('6'))
        .expect_err("displacing claim");
    assert_eq!(error, CoordinationError::DisplacedHolder {
        service: SERVICE_LOCK.to_owned(),
        key: "resource:lock".to_owned(),
    });
    assert_eq!(error.to_string(), "coordination lock token claim for resource:lock would displace a current holder");
}
