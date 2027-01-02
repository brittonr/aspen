//! One live Raft send round across peers. Each peer's envelopes go out in order in that peer's own
//! task, concurrently across peers. A peer's dial is bounded apart from the local endpoint bind
//! and from its exchange, so a stopped peer costs a round at most the dial bound while a connected
//! peer keeps the whole transport timeout. A peer whose dials failed twice in a row is skipped
//! until its redial time and then dialled again.

use super::*;

/// Divides the transport timeout into the dial bound of a live Raft send round.
pub const REPLICA_DIAL_TIMEOUT_DIVISOR: u32 = 4;

/// Consecutive failed dials after which a peer is skipped until its redial time. One failed dial,
/// for example a live peer whose serial ingress was busy, never skips the next round.
pub const REPLICA_SKIP_AFTER_FAILED_DIALS: u32 = 2;

/// Bounds of one live Raft send round, all derived from the admitted transport timeout.
///
/// A skipped follower hears its leader again within `redial_after + dial` plus one heartbeat
/// period, so that sum must stay below the minimum election timeout. Reliability admission
/// checks it (`admit_failover`); an explicit cohort's election minimum exceeds twice the send
/// bound plus the heartbeat, which implies it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ReplicaSendBounds {
    /// One peer's whole chain of envelopes in a round, frames included: the transport timeout.
    pub exchange: std::time::Duration,
    /// Connecting to one envelope's peer and authenticating it, after the local endpoint bind:
    /// the transport timeout divided by [`REPLICA_DIAL_TIMEOUT_DIVISOR`].
    pub dial: std::time::Duration,
    /// How long a peer is skipped once [`REPLICA_SKIP_AFTER_FAILED_DIALS`] of its dials failed in
    /// a row: the transport timeout.
    pub redial_after: std::time::Duration,
}

impl ReplicaSendBounds {
    // r[impl molten.consensus.raft_unreachable_peer_send_bound]
    pub fn from_transport_timeout(timeout: std::time::Duration) -> crate::failures::Result<Self> {
        if timeout.is_zero() {
            return Err(crate::failures::Failure::invalid_harness("live Raft Iroh transport timeout must be positive"));
        }
        let dial = timeout / REPLICA_DIAL_TIMEOUT_DIVISOR;
        if dial.is_zero() {
            return Err(crate::failures::Failure::invalid_harness(
                "live Raft Iroh transport timeout leaves no dial bound",
            ));
        }
        Ok(Self {
            exchange: timeout,
            dial,
            redial_after: timeout,
        })
    }
}

/// How one envelope reaches its peer: a local bind, a dial, then an exchange over the dialled
/// connection.
pub(in crate::fabric_consistency::raft) trait PeerLink:
    Clone + Send + Sync + 'static
{
    type Peer: Clone + std::fmt::Debug + Send + Sync + 'static;
    type Bound: Send + Sync + 'static;
    type Dialed: Send + 'static;

    fn bind(&self, timeout: std::time::Duration) -> impl Future<Output = crate::failures::Result<Self::Bound>> + Send;

    fn dial(
        bound: &Self::Bound,
        peer: Self::Peer,
        message: &ReplicaMessage,
        timeout: std::time::Duration,
    ) -> impl Future<Output = crate::failures::Result<Self::Dialed>> + Send;

    fn exchange(
        dialed: Self::Dialed,
        message: &ReplicaMessage,
        timeout: std::time::Duration,
    ) -> impl Future<Output = crate::failures::Result<String>> + Send;
}

/// One peer's envelopes of a round, in round order, each with its position in the round.
type PeerChain<P> = Vec<(usize, P, ReplicaMessage)>;

/// The admitted peers of one transport and the round bounds; each peer's count of consecutive
/// failed dials, and for each skipped peer the timer that ends its redial interval.
#[derive(Debug)]
pub(in crate::fabric_consistency::raft) struct PeerFanout<L: PeerLink> {
    link: L,
    peers: std::collections::BTreeMap<String, L::Peer>,
    bounds: ReplicaSendBounds,
    failed_dials: std::collections::BTreeMap<String, u32>,
    redials: std::collections::BTreeMap<String, std::pin::Pin<Box<tokio::time::Sleep>>>,
}

/// What a peer's chain learned about its reachability: the outcome of its last dial, if any.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[octet::sealed_enum]
enum DialRecord {
    /// No dial ran: the chain was empty, cut, or the local bind failed.
    NotDialled,
    Completed,
    Failed,
}

struct ChainOutcome {
    peer: String,
    delivered: Vec<(usize, crate::failures::Result<String>)>,
    dial: DialRecord,
}

impl<L: PeerLink> PeerFanout<L> {
    pub(in crate::fabric_consistency::raft) const fn new(
        link: L,
        peers: std::collections::BTreeMap<String, L::Peer>,
        bounds: ReplicaSendBounds,
    ) -> Self {
        Self {
            link,
            peers,
            bounds,
            failed_dials: std::collections::BTreeMap::new(),
            redials: std::collections::BTreeMap::new(),
        }
    }

    /// One result per envelope in round order. A peer's chain ends within the exchange bound and
    /// each of its dials within the dial bound; an envelope its chain never reached fails as a
    /// timeout, and an envelope to a peer awaiting its redial fails without a dial.
    // r[impl molten.consensus.raft_replication_and_recovery_liveness]
    // r[impl molten.consensus.raft_unreachable_peer_send_bound]
    pub(in crate::fabric_consistency::raft) async fn send(
        &mut self,
        envelopes: &[&ReplicaMessageEnvelope],
    ) -> Vec<crate::failures::Result<String>> {
        self.release_due_redials().await;
        let mut results = Vec::with_capacity(envelopes.len());
        let mut chains = std::collections::BTreeMap::<String, PeerChain<L::Peer>>::new();
        for (position, envelope) in envelopes.iter().enumerate() {
            match self.prepare(envelope) {
                Ok((peer, message)) => {
                    chains.entry(envelope.to.clone()).or_default().push((position, peer, message));
                    results.push(None);
                }
                Err(failure) => results.push(Some(Err(failure))),
            }
        }
        let mut tasks = tokio::task::JoinSet::new();
        for (peer, chain) in chains {
            tasks.spawn(deliver_chain(self.link.clone(), peer, chain, self.bounds));
        }
        while let Some(joined) = tasks.join_next().await {
            let Ok(outcome) = joined else { continue };
            self.note_reachability(&outcome);
            for (position, result) in outcome.delivered {
                if let Some(slot) = results.get_mut(position) {
                    *slot = Some(result);
                }
            }
        }
        let out: Vec<_> =
            results.into_iter().map(|result| result.unwrap_or_else(|| Err(unreached_failure()))).collect();
        debug_assert_eq!(out.len(), envelopes.len());
        debug_assert!(tasks.is_empty());
        out
    }

    /// Release every skipped peer whose redial interval has ended, so this round dials it again.
    async fn release_due_redials(&mut self) {
        std::future::poll_fn(|context| {
            self.redials.retain(|_, redial| redial.as_mut().poll(context).is_pending());
            std::task::Poll::Ready(())
        })
        .await;
    }

    fn prepare(&self, envelope: &ReplicaMessageEnvelope) -> crate::failures::Result<(L::Peer, ReplicaMessage)> {
        let message = replica_message(envelope)?;
        let peer = self.peers.get(&envelope.to).cloned().ok_or_else(|| {
            crate::failures::Failure::invalid_harness("live Raft Iroh transport has no admitted endpoint for peer")
        })?;
        if self.redials.contains_key(&envelope.to) {
            return Err(crate::failures::Failure::classified(
                crate::failures::FailureClass::TransportFailure,
                "live Raft peer skipped until its redial time: its last dials failed",
            ));
        }
        Ok((peer, message))
    }

    /// A completed dial resets the peer's failure count; a failed one adds to it and, at
    /// [`REPLICA_SKIP_AFTER_FAILED_DIALS`], skips the peer for one redial interval. A local bind
    /// failure says nothing about the peer.
    fn note_reachability(&mut self, outcome: &ChainOutcome) {
        match outcome.dial {
            DialRecord::NotDialled => {}
            DialRecord::Completed => {
                self.failed_dials.remove(&outcome.peer);
                self.redials.remove(&outcome.peer);
            }
            DialRecord::Failed => {
                let failures = self.failed_dials.entry(outcome.peer.clone()).or_default();
                *failures = failures.saturating_add(1);
                if *failures >= REPLICA_SKIP_AFTER_FAILED_DIALS {
                    let redial = Box::pin(tokio::time::sleep(self.bounds.redial_after));
                    self.redials.insert(outcome.peer.clone(), redial);
                }
            }
        }
    }
}

impl<L: PeerLink> ReplicaTransportEffects for PeerFanout<L> {
    fn send_round<'a>(&'a mut self, envelopes: &'a [&'a ReplicaMessageEnvelope]) -> ReplicaSendRoundFuture<'a> {
        Box::pin(self.send(envelopes))
    }
}

/// Deliver one peer's envelopes in order until they are done or the exchange bound passes. After a
/// failed dial the chain's remaining envelopes fail without dialling the peer again.
async fn deliver_chain<L: PeerLink>(
    link: L,
    peer: String,
    chain: PeerChain<L::Peer>,
    bounds: ReplicaSendBounds,
) -> ChainOutcome {
    let mut outcome = ChainOutcome {
        peer,
        delivered: Vec::with_capacity(chain.len()),
        dial: DialRecord::NotDialled,
    };
    let deliveries = async {
        for (position, target, message) in chain {
            let result = if outcome.dial == DialRecord::Failed {
                Err(crate::failures::Failure::classified(
                    crate::failures::FailureClass::TransportFailure,
                    "live Raft peer skipped for the rest of the round: its dial failed",
                ))
            } else {
                deliver(&link, target, &message, bounds, &mut outcome.dial).await
            };
            outcome.delivered.push((position, result));
        }
    };
    let _within_exchange_bound = tokio::time::timeout(bounds.exchange, deliveries).await;
    debug_assert!(!outcome.peer.is_empty());
    debug_assert!(outcome.delivered.len() <= outcome.delivered.capacity());
    outcome
}

/// Bind locally within the exchange bound, dial within the dial bound, then exchange within the
/// chain's whole bound, recording how the dial ended.
async fn deliver<L: PeerLink>(
    link: &L,
    target: L::Peer,
    message: &ReplicaMessage,
    bounds: ReplicaSendBounds,
    record: &mut DialRecord,
) -> crate::failures::Result<String> {
    let bound = link.bind(bounds.exchange).await?;
    let dialed = tokio::time::timeout(bounds.dial, L::dial(&bound, target, message, bounds.exchange)).await;
    let dialed = dialed.unwrap_or_else(|_elapsed| {
        Err(crate::failures::Failure::classified(
            crate::failures::FailureClass::Timeout,
            "live Raft peer did not complete its dial within the round's dial bound",
        ))
    });
    *record = if dialed.is_ok() {
        DialRecord::Completed
    } else {
        DialRecord::Failed
    };
    L::exchange(dialed?, message, bounds.exchange).await
}

fn unreached_failure() -> crate::failures::Failure {
    crate::failures::Failure::classified(
        crate::failures::FailureClass::Timeout,
        "live Raft send round ended before this envelope reached its peer",
    )
}
