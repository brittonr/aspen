use super::*;

pub(super) struct MessageClaimRefs<'a> {
    pub(super) delivery_item_ref: &'a str,
    pub(super) delivery_token_ref: &'a str,
}

impl<'a, C: crate::fabric_time::TimerClockAdapter> super::super::Consumer<'a, C> {
    pub(super) fn validate_operation(
        &mut self,
        operation: &EntityOperation,
        work: Option<&crate::node_service_hosting::DeliveryInput>,
        acknowledgement: Option<&molten_core::coordination_delivery::DispatchCall>,
    ) -> crate::failures::Result<Option<crate::addressable_actor::delivery::Commit>> {
        match operation {
            EntityOperation::Wake {
                reason:
                    WakeReason::Message {
                        delivery_item_ref,
                        delivery_token_ref,
                    },
            } => {
                self.validate_message_claim(
                    MessageClaimRefs {
                        delivery_item_ref,
                        delivery_token_ref,
                    },
                    work,
                    acknowledgement,
                )?;
                Ok(None)
            }
            EntityOperation::CompleteDelivery { .. } => {
                self.validate_completion(operation, work, acknowledgement).map(Some)
            }
            EntityOperation::StartSucceeded { .. }
            | EntityOperation::IdleSleep { .. }
            | EntityOperation::BeginRecovery { .. }
            | EntityOperation::RecoverySucceeded { .. } => Ok(None),
            EntityOperation::Wake {
                reason: WakeReason::Timer { .. } | WakeReason::Connection { .. } | WakeReason::Operator { .. },
            }
            | EntityOperation::BeginDrain
            | EntityOperation::DrainSucceeded { .. }
            | EntityOperation::Stop
            | EntityOperation::Degrade { .. }
            | EntityOperation::RecoveryFailed { .. }
            | EntityOperation::RecordUnknownEffect { .. }
            | EntityOperation::ResolveUnknownEffect { .. } => {
                Err(super::super::invalid("operation is outside the bounded native counter profile"))
            }
        }
    }

    pub(super) fn validate_message_claim(
        &self,
        claim: MessageClaimRefs<'_>,
        work: Option<&crate::node_service_hosting::DeliveryInput>,
        acknowledgement: Option<&molten_core::coordination_delivery::DispatchCall>,
    ) -> crate::failures::Result<()> {
        let key = identify_entity_key(&self.configuration.actor_key);
        let work = work.ok_or_else(|| super::super::invalid("counter wake requires exact native retained work"))?;
        let ack =
            acknowledgement.ok_or_else(|| super::super::invalid("counter wake requires its coordination claim"))?;
        let molten_core::coordination_delivery::DispatchOperation::Acknowledge { token } = &ack.operation else {
            return Err(super::super::invalid("counter wake claim has no exact token"));
        };
        let is_work_match = work.member == key
            && work.presentation.work_ref == claim.delivery_item_ref
            && ack.queue_id == self.configuration.queue_id;
        let is_token_match = token.item_ref == claim.delivery_item_ref && token.token_ref == claim.delivery_token_ref;
        if !is_work_match || !is_token_match {
            return Err(super::super::invalid("counter wake differs from actual current delivery/native claim"));
        }
        if self
            .delivery
            .active_token(crate::addressable_actor::delivery::QueueItemRef {
                queue_id: &ack.queue_id,
                item_ref: claim.delivery_item_ref,
            })?
            .as_ref()
            != Some(token)
        {
            return Err(super::super::invalid("counter wake differs from actual current delivery/native claim"));
        }
        let input = crate::addressable_actor::counter::Add::decode(&work.ingress.payload.bytes)?;
        if input.actor_key_ref != key {
            return Err(super::super::invalid("counter payload targets wrong key"));
        }
        debug_assert_eq!(input.actor_key_ref, key);
        debug_assert_eq!(token.item_ref, claim.delivery_item_ref);
        Ok(())
    }

    pub(super) fn validate_completion(
        &mut self,
        operation: &EntityOperation,
        work: Option<&crate::node_service_hosting::DeliveryInput>,
        acknowledgement: Option<&molten_core::coordination_delivery::DispatchCall>,
    ) -> crate::failures::Result<crate::addressable_actor::delivery::Commit> {
        let EntityOperation::CompleteDelivery {
            delivery_item_ref,
            delivery_token_ref,
            semantic_event_ref,
            semantic_commit_ref,
        } = operation
        else {
            return Err(super::super::invalid("operation is not a native delivery completion"));
        };
        let key = identify_entity_key(&self.configuration.actor_key);
        let work = work.ok_or_else(|| super::super::invalid("counter completion requires original native ingress"))?;
        let ack =
            acknowledgement.ok_or_else(|| super::super::invalid("counter completion requires exact ack request"))?;
        let molten_core::coordination_delivery::DispatchOperation::Acknowledge { token } = &ack.operation else {
            return Err(super::super::invalid("counter completion has no acknowledgement token"));
        };
        let target = crate::node_service_hosting::native::actor::IngressRef {
            member: &key,
            ingress_request_ref: &work.ingress.request_ref,
        };
        self.signing.prepare(&self.owner.delivery_native_commit_preview(target, ack.logical_tick)?)?;
        let proof = self.owner.delivery_native_commit(target, ack.logical_tick)?;
        let input = crate::addressable_actor::counter::Add::decode(&work.ingress.payload.bytes)?;
        let state = crate::addressable_actor::counter::State::decode(&proof.state().bytes)?;
        let is_actor_match = work.member == key && input.actor_key_ref == key && state.actor_key_ref == key;
        let is_queue_match = ack.queue_id == self.configuration.queue_id
            && token.queue_id == ack.queue_id
            && token.token_ref == *delivery_token_ref;
        let is_item_match = token.item_ref == *delivery_item_ref
            && work.presentation.work_ref == *delivery_item_ref
            && delivery_item_ref == &work.ingress.payload.value_ref;
        let is_proof_match = proof.content_ref() == work.ingress.payload.value_ref
            && proof.event_ref() == semantic_event_ref
            && proof.commit_ref() == semantic_commit_ref;
        let is_recorded = state
            .completed
            .iter()
            .any(|done| done.request_id == input.request_id && done.increment == input.increment);
        let is_delivery_match = is_actor_match && is_queue_match && is_item_match;
        let is_semantic_match = is_proof_match && is_recorded;
        if !is_delivery_match || !is_semantic_match {
            return Err(super::super::invalid("counter semantic completion lacks exact durable native proof"));
        }
        debug_assert_eq!(proof.event_ref(), semantic_event_ref);
        debug_assert_eq!(proof.commit_ref(), semantic_commit_ref);
        Ok(proof)
    }
}
