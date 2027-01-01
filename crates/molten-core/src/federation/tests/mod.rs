use super::*;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

mod runtime;

struct Scenario {
    bounds: PullBounds,
    peers: Vec<PeerHint>,
    inventory: InventoryObservation,
    local: Vec<InventoryEntry>,
}
impl Scenario {
    fn new() -> Self {
        let peer_ref = reference('1');
        let signer_ref = reference('2');
        Self {
            bounds: PullBounds {
                inventory_entries: 8,
                inventory_bytes: 4096,
                fetch_bytes: 1024,
                dag_nodes: 8,
                content_chunks: 8,
                concurrent_sessions: 2,
                query_cadence_ticks: 10,
                freshness: 20,
                session_ticks: 30,
                retries: 1,
                retained_status: 32,
            },
            peers: vec![PeerHint {
                peer_ref: peer_ref.clone(),
                signer_ref: signer_ref.clone(),
                source: LocatorSource::Static,
                observed_at: 1,
                expires_at: 100,
                available: true,
            }],
            inventory: InventoryObservation {
                peer_ref,
                signer_ref,
                generation: 1,
                issued_at: 10,
                expires_at: 30,
                encoded_bytes: 128,
                entries: vec![entry("a", '3')],
            },
            local: Vec::new(),
        }
    }
    fn input(&self) -> PullInput<'_> {
        PullInput {
            bounds: &self.bounds,
            configured: &self.peers,
            inventory: &self.inventory,
            local: &self.local,
            generation: 1,
            now: 20,
            last_query: None,
            resource_history: &[],
            active_sessions: 0,
            receiver_requested: true,
        }
    }
}
fn reference(digit: char) -> String {
    format!("blake3:{}", digit.to_string().repeat(64))
}
fn entry(name: &str, digit: char) -> InventoryEntry {
    InventoryEntry {
        name: name.to_string(),
        head_ref: reference(digit),
        ancestry_ref: reference('a'),
        policy_ref: reference('b'),
        bytes: 64,
        dag_nodes: 1,
        chunks: 1,
    }
}

// r[verify molten.federated_pull_runtime.conflict_boundary]
#[test]
fn divergence_is_reported_without_fetching_or_overwriting() {
    let mut scenario = Scenario::new();
    scenario.local.push(entry("a", '4'));
    let plan = plan_pull(&scenario.input()).unwrap();
    assert_eq!(plan.missing, Vec::<InventoryEntry>::new());
    assert_eq!(plan.conflicts, vec![Conflict {
        name: "a".to_string(),
        local_ref: reference('4'),
        remote: entry("a", '3')
    }]);
    assert_eq!(scenario.local, vec![entry("a", '4')]);
}

// r[verify molten.federated_pull_runtime.receiver_pull]
#[test]
fn only_receiver_requested_missing_content_is_planned() {
    let mut scenario = Scenario::new();
    scenario.inventory.entries.push(entry("b", '5'));
    scenario.local.push(entry("a", '3'));
    assert_eq!(plan_pull(&scenario.input()).unwrap().missing, vec![entry("b", '5')]);
    let mut input = scenario.input();
    input.receiver_requested = false;
    assert_eq!(plan_pull(&input), Err(PullIssue::Unsolicited));
}

// r[verify molten.federated_pull_runtime.discovery_hints]
#[test]
fn observed_locator_cannot_substitute_for_static_peer_admission() {
    let mut scenario = Scenario::new();
    scenario.peers[0].source = LocatorSource::Dht;
    assert_eq!(plan_pull(&scenario.input()), Err(PullIssue::UnknownPeer));
}

// r[verify molten.federated_pull_runtime.bounds_freshness]
#[test]
fn stale_partitioned_oversized_and_exhausted_work_is_denied() {
    let mut scenario = Scenario::new();
    scenario.inventory.expires_at = 19;
    assert_eq!(plan_pull(&scenario.input()), Err(PullIssue::Stale));
    scenario.inventory.expires_at = 30;
    scenario.peers[0].available = false;
    assert_eq!(plan_pull(&scenario.input()), Err(PullIssue::Unavailable));
    scenario.peers[0].available = true;
    scenario.inventory.encoded_bytes = 4097;
    assert_eq!(plan_pull(&scenario.input()), Err(PullIssue::Inventory));
    scenario.inventory.encoded_bytes = 128;
    scenario.bounds.fetch_bytes = 63;
    assert_eq!(plan_pull(&scenario.input()), Err(PullIssue::Resource));
}

// r[verify molten.federated_pull_runtime.bounds_freshness]
#[test]
fn restart_preserves_rate_and_generation_fences() {
    let scenario = Scenario::new();
    let mut input = scenario.input();
    input.last_query = Some(15);
    assert_eq!(plan_pull(&input), Err(PullIssue::RateLimited));
    input.last_query = Some(10);
    assert_eq!(plan_pull(&input).unwrap().missing, vec![entry("a", '3')]);
    input.generation = 2;
    assert_eq!(plan_pull(&input), Err(PullIssue::Generation));
}

fn planned_session(scenario: &Scenario) -> Session {
    Session {
        session_ref: reference('c'),
        generation: 1,
        plan: plan_pull(&scenario.input()).unwrap(),
        phase: SessionPhase::Planned,
        verified: Vec::new(),
        admitted: Vec::new(),
        committed: Vec::new(),
        evidence_refs: vec![reference('d')],
        attempts: 0,
    }
}
