use crate::content_replication::ContentPort;
use crate::content_replication::TransportPort;
use crate::dag_sync::DagContentVerificationPort;
use crate::dag_sync::DagTransportPort;

#[derive(Debug, Default)]
struct BridgeState {
    actions: std::collections::BTreeMap<String, Vec<molten_core::content_replication::Action>>,
    envelopes: std::collections::BTreeMap<String, crate::content_replication::TransferEnvelope>,
}

#[derive(Debug, Clone)]
pub struct WorldReplicationBridge {
    state: std::rc::Rc<std::cell::RefCell<BridgeState>>,
}

impl WorldReplicationBridge {
    pub fn new(plan: &molten_core::world_distribution::ReplicaReplicationPlan) -> crate::failures::Result<Self> {
        let mut actions = std::collections::BTreeMap::<String, Vec<molten_core::content_replication::Action>>::new();
        for action in transferable_actions(&plan.shared_plan) {
            actions.entry(action.content_ref.clone()).or_default().push(action.clone());
        }
        for candidates in actions.values_mut() {
            candidates.sort();
        }
        if actions.len() != plan.manifest.contents.len() {
            return Err(crate::failures::Failure::invalid_harness(
                "world replication bridge requires one transferable action set for every closure object",
            ));
        }
        Ok(Self {
            state: std::rc::Rc::new(std::cell::RefCell::new(BridgeState {
                actions,
                envelopes: std::collections::BTreeMap::new(),
            })),
        })
    }

    pub fn transport<'a, T>(&self, inner: &'a mut T) -> WorldReplicationTransport<'a, T>
    where T: TransportPort {
        WorldReplicationTransport {
            state: std::rc::Rc::clone(&self.state),
            inner,
        }
    }

    pub fn verification<'a, C>(&self, inner: &'a mut C) -> WorldReplicationVerification<'a, C>
    where C: ContentPort {
        WorldReplicationVerification {
            state: std::rc::Rc::clone(&self.state),
            inner,
        }
    }
}

pub struct WorldReplicationTransport<'a, T>
where T: TransportPort
{
    state: std::rc::Rc<std::cell::RefCell<BridgeState>>,
    inner: &'a mut T,
}

impl<T> DagTransportPort for WorldReplicationTransport<'_, T>
where T: TransportPort
{
    fn request(
        &mut self,
        request: &molten_core::dag_sync::GraphFetchRequest,
    ) -> crate::failures::Result<crate::dag_sync::DagTransferOutcome> {
        let action = select_action(&self.state.borrow(), request)?.clone();
        match self.inner.fetch(&action)? {
            crate::content_replication::TransferOutcome::Received(envelope) => {
                validate_transfer_envelope(&action, &envelope)?;
                self.state.borrow_mut().envelopes.insert(request.object_ref.as_str().to_string(), envelope.clone());
                Ok(crate::dag_sync::DagTransferOutcome::Received(crate::dag_sync::DagTransportEnvelope {
                    object_ref: request.object_ref.clone(),
                    assigned_peer: request.assigned_peer.clone(),
                    encoded_bytes: envelope.encoded_bytes,
                    transport_observation_ref: envelope.transfer_ref,
                }))
            }
            crate::content_replication::TransferOutcome::Cancelled(observation_ref) => {
                Ok(crate::dag_sync::DagTransferOutcome::Cancelled(observation_ref))
            }
            crate::content_replication::TransferOutcome::Uncertain(observation_ref)
            | crate::content_replication::TransferOutcome::Unavailable(observation_ref)
            | crate::content_replication::TransferOutcome::TimedOut(observation_ref) => {
                Ok(crate::dag_sync::DagTransferOutcome::Deferred(observation_ref))
            }
        }
    }
}

pub struct WorldReplicationVerification<'a, C>
where C: ContentPort
{
    state: std::rc::Rc<std::cell::RefCell<BridgeState>>,
    inner: &'a mut C,
}

impl<C> DagContentVerificationPort for WorldReplicationVerification<'_, C>
where C: ContentPort
{
    fn verify(
        &mut self,
        plan: &molten_core::dag_sync::GraphPullPlan,
        envelope: &crate::dag_sync::DagTransportEnvelope,
        _authority_ref: &str,
    ) -> crate::failures::Result<molten_core::dag_sync::GraphResponseObservation> {
        let transfer = self.state.borrow_mut().envelopes.remove(envelope.object_ref.as_str()).ok_or_else(|| {
            crate::failures::Failure::invalid_harness("world replication bridge has no matching transfer envelope")
        })?;
        let action = select_action_for_transfer(&self.state.borrow(), &transfer)?.clone();
        let verification = self.inner.verify(&action, &transfer)?;
        if verification.operation_id != action.operation_id
            || verification.replica.content_ref != action.content_ref
            || verification.replica.peer_id != action.target_peer
        {
            return Err(crate::failures::Failure::invalid_harness(
                "world replication verification observation drifted from the transfer action",
            ));
        }
        Ok(molten_core::dag_sync::GraphResponseObservation {
            epoch_ref: plan.epoch_ref.clone(),
            generation: plan.generation,
            object_ref: envelope.object_ref.clone(),
            assigned_peer: envelope.assigned_peer.clone(),
            identity_verified: verification.identity_verified,
            authorization_admitted: verification.authorization_admitted,
            encoded_bytes: transfer.encoded_bytes,
        })
    }
}

fn transferable_actions(
    plan: &molten_core::content_replication::Plan,
) -> impl Iterator<Item = &molten_core::content_replication::Action> {
    plan.actions.iter().filter(|action| {
        matches!(
            action.kind,
            molten_core::content_replication::ActionKind::Transfer
                | molten_core::content_replication::ActionKind::Repair
                | molten_core::content_replication::ActionKind::Handoff
        )
    })
}

fn select_action<'a>(
    state: &'a BridgeState,
    request: &molten_core::dag_sync::GraphFetchRequest,
) -> crate::failures::Result<&'a molten_core::content_replication::Action> {
    let candidates = state.actions.get(request.object_ref.as_str()).ok_or_else(|| {
        crate::failures::Failure::invalid_harness("DAG requested an object outside the world replication plan")
    })?;
    candidates
        .iter()
        .find(|action| request.assigned_peer.as_ref().is_none_or(|peer| peer.as_str() == action.target_peer))
        .ok_or_else(|| {
            crate::failures::Failure::invalid_harness("DAG peer assignment has no matching world replication action")
        })
}

fn select_action_for_transfer<'a>(
    state: &'a BridgeState,
    transfer: &crate::content_replication::TransferEnvelope,
) -> crate::failures::Result<&'a molten_core::content_replication::Action> {
    state
        .actions
        .get(transfer.content_ref.as_str())
        .and_then(|candidates| {
            candidates.iter().find(|action| {
                action.operation_id == transfer.operation_id && action.target_peer == transfer.target_peer
            })
        })
        .ok_or_else(|| {
            crate::failures::Failure::invalid_harness("transfer envelope has no matching world replication action")
        })
}

fn validate_transfer_envelope(
    action: &molten_core::content_replication::Action,
    envelope: &crate::content_replication::TransferEnvelope,
) -> crate::failures::Result<()> {
    let is_route_match = envelope.operation_id == action.operation_id
        && envelope.content_ref == action.content_ref
        && envelope.target_peer == action.target_peer;
    let is_payload_match =
        envelope.encoded_bytes == action.encoded_bytes && envelope.protected == action.preserve_protected_form;
    if !is_route_match || !is_payload_match {
        return Err(crate::failures::Failure::invalid_harness(
            "content replication returned a substituted or drifted world object envelope",
        ));
    }
    crate::codec::validate_content_ref(&envelope.transfer_ref)
        .map_err(|_| crate::failures::Failure::invalid_harness("world transfer observation ref is invalid"))?;
    Ok(())
}
