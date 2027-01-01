//! Plan risk (4): the leader is the term's one active proposer and feeds the base engine `Propose`
//! in exactly its durable acceptance order. super::super::solo::A buffer that reorders breaks the
//! proposer promise, and every attempt it releases falls back instead of committing fast.

type Effect = crate::fabric_consistency::fastpath::shell::NodeEffect;
type Queued = crate::fabric_consistency::fastpath::shell::QueuedProposal;
type FallbackClass = molten_fastpath_core::acceleration::ledger::FallbackClass;
type Reason = molten_fastpath_core::quorate::FallbackReason;

const MAX_WORKLOAD: usize = 8;
const KEYS: u8 = 3;

/// super::super::solo::A buffer that claims to preserve order but releases each pair of proposals
/// reversed.
#[derive(Debug, Default)]
struct ReversingPairs {
    queue: Vec<Queued>,
}

impl crate::fabric_consistency::fastpath::shell::ProposalBuffer for ReversingPairs {
    fn preserves_order(&self) -> bool {
        true
    }

    fn push(&mut self, proposal: Queued) {
        self.queue.push(proposal);
    }

    fn release(&mut self) -> Vec<Queued> {
        if self.queue.len() < 2 {
            return Vec::new();
        }
        self.queue.drain(..).rev().collect()
    }
}

/// super::super::solo::A batching buffer that honestly declares it does not preserve proposal
/// order.
#[derive(Debug, Default)]
struct UnorderedBatch {
    inner: super::super::Fifo,
}

impl crate::fabric_consistency::fastpath::shell::ProposalBuffer for UnorderedBatch {
    fn preserves_order(&self) -> bool {
        false
    }

    fn push(&mut self, proposal: Queued) {
        crate::fabric_consistency::fastpath::shell::ProposalBuffer::push(&mut self.inner, proposal);
    }

    fn release(&mut self) -> Vec<Queued> {
        crate::fabric_consistency::fastpath::shell::ProposalBuffer::release(&mut self.inner)
    }
}

/// The client commands leader `super::super::solo::A` proposed, in proposal order.
fn client_proposals<P>(trio: &super::super::solo::Trio<P>) -> Vec<String> {
    let schema = super::super::command_schema();
    let proposal_of = |(id, effect): &(String, Effect)| {
        let Effect::Propose(proposal) = effect else {
            return None;
        };
        (id == super::super::solo::A && proposal.command_schema_ref == schema).then(|| proposal.command_ref.clone())
    };
    trio.effects.iter().filter_map(proposal_of).collect()
}

fn command_refs(operations: &[super::super::Operation]) -> Vec<String> {
    operations.iter().map(|operation| operation.command_ref.clone()).collect()
}

/// Submit two independent operations through leader `super::super::solo::A` of a resumed group.
fn two_submissions<P>(trio: &mut super::super::solo::Trio<P>) -> [super::super::Operation; 2]
where P: crate::fabric_consistency::fastpath::shell::ProposalBuffer + Default {
    trio.elect_and_resume(super::super::solo::A);
    let operations = [
        super::super::operation("session-a", 1),
        super::super::operation("session-a", 2),
    ];
    for (operation, key) in operations.iter().zip(["k1", "k2"]) {
        trio.submit(operation, key);
    }
    operations
}

/// Whatever the workload, conflicting or not, committed in between or not, the leader proposes
/// client commands in exactly its acceptance order and the base log holds that order.
// r[verify molten.consensus.fast_path_acceleration.recovery]
#[hegel::test(test_cases = 24)]
fn hegel_the_leader_proposes_in_acceptance_order(tc: hegel::TestCase) {
    let mut trio = super::super::solo::Trio::new();
    trio.elect_and_resume(super::super::solo::A);
    let count = tc.draw(hegel::generators::integers::<usize>().min_value(1).max_value(MAX_WORKLOAD));
    for sequence in 1..=count {
        let key = tc.draw(hegel::generators::integers::<u8>().min_value(0).max_value(KEYS - 1));
        let operation = super::super::operation("session-a", u64::try_from(sequence).expect("sequence"));
        trio.submit(&operation, &format!("k{key}"));
        if tc.draw(hegel::generators::booleans()) {
            trio.append_proposals();
            trio.commit_all();
        }
    }
    let accepted = trio.node(super::super::solo::A).accepted();
    assert_eq!(accepted.len(), count);
    assert_eq!(client_proposals(&trio), command_refs(&accepted), "receive order is proposal order");
    assert_eq!(trio.node(super::super::solo::A).counters().order_violations, 0);
    assert!(!trio.node(super::super::solo::A).is_order_broken());
    trio.append_proposals();
    trio.commit_all();
    assert_eq!(trio.committed_commands(), command_refs(&accepted), "and the base log's command order");
}

// r[verify molten.consensus.fast_path_acceleration.recovery]
#[test]
fn an_order_preserving_buffer_commits_fast_in_acceptance_order() {
    let mut trio = super::super::solo::Trio::new();
    let operations = two_submissions(&mut trio);
    assert_eq!(client_proposals(&trio), command_refs(&operations));
    assert_eq!(trio.node(super::super::solo::A).counters().fast_commits, 2);
    assert!(!trio.node(super::super::solo::A).is_order_broken());
}

// r[verify molten.consensus.fast_path_acceleration.recovery]
#[test]
fn a_buffer_that_reorders_breaks_the_proposer_promise_and_falls_back() {
    let mut trio = super::super::solo::Trio::<ReversingPairs>::build(super::super::MAX_TRACKED, &[]);
    let operations = two_submissions(&mut trio);
    let mut reversed = command_refs(&operations);
    reversed.reverse();
    assert_eq!(client_proposals(&trio), reversed, "the buffer released out of acceptance order");
    let leader = trio.node(super::super::solo::A);
    assert!(leader.is_order_broken(), "the release check caught it");
    assert_eq!(leader.counters().order_violations, 2, "both releases of the reversed pair are out of order");
    assert_eq!(leader.counters().fast_commits, 0, "no attempt behind a broken promise commits fast");
    assert_eq!(leader.counters().fallbacks, 2);
    trio.elect(super::super::solo::B);
    assert!(!super::super::closed_fallbacks(&trio).is_empty(), "the fallbacks are recorded when the view closes");
}

// r[verify molten.consensus.fast_path_acceleration.recovery]
#[test]
fn a_buffer_without_an_order_promise_falls_back_as_a_reordering_proposer() {
    let mut trio = super::super::solo::Trio::<UnorderedBatch>::build(super::super::MAX_TRACKED, &[]);
    let operations = two_submissions(&mut trio);
    assert_eq!(client_proposals(&trio), command_refs(&operations));
    assert_eq!(trio.node(super::super::solo::A).counters().fast_commits, 0);
    assert_eq!(trio.node(super::super::solo::A).counters().fallbacks, 2);
    trio.elect(super::super::solo::B);
    assert_eq!(super::super::closed_fallbacks(&trio), vec![FallbackClass::Attempt(Reason::ReorderingProposer)]);
}
