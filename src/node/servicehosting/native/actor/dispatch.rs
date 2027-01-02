use super::*;

impl<A, P> crate::node_service_hosting::Host<A, super::super::Runtime<P, crate::system_extension::Durable>>
where
    A: AuthorityPort,
    P: crate::fabric_execution::ExecutionFabricPort,
{
    pub(crate) fn actor_delivery_acknowledge<C: crate::fabric_time::TimerClockAdapter>(
        &mut self,
        members: DeliveryMembers<'_>,
        bridge: &mut crate::addressable_actor::delivery::Bridge<C>,
        request: &molten_core::coordination_delivery::DispatchCall,
        commit: &crate::addressable_actor::delivery::Commit,
    ) -> crate::failures::Result<crate::addressable_actor::delivery::Acknowledgement> {
        bridge.acknowledge(
            &mut self.authority,
            self.runtime.service(members.delivery_member)?.host(),
            self.runtime.service(members.actor_member)?.host(),
            request,
            commit,
        )
    }

    pub(crate) fn actor_delivery_native_commit_preview(
        &self,
        target: IngressRef<'_>,
        logical_tick: u64,
    ) -> crate::failures::Result<crate::node_service_hosting::OperationRequest> {
        crate::codec::ContentRef::parse(target.ingress_request_ref)?;
        let current = self.actor_current(target.member, logical_tick)?;
        let input_ref =
            crate::codec::canonical_hash(&crate::codec::record("host-native-actor-commit-input-v1", vec![
                crate::system_extension::canonical_instance_record(&current)?.value,
                crate::codec::string(target.ingress_request_ref),
            ]))?;
        self.request(
            crate::node_service_hosting::OperationSpec {
                operation: "actor-native-commit",
                subject: target.member,
                input_ref: &input_ref,
            },
            logical_tick,
        )
    }

    pub(crate) fn actor_delivery_native_commit(
        &mut self,
        target: IngressRef<'_>,
        logical_tick: u64,
    ) -> crate::failures::Result<crate::addressable_actor::delivery::Commit> {
        self.actor_delivery_native_commit_optional(target, logical_tick)?.ok_or_else(|| {
            crate::failures::Failure::invalid_harness("native actor ingress has no completed durable operation")
        })
    }

    pub(crate) fn actor_delivery_native_commit_optional(
        &mut self,
        target: IngressRef<'_>,
        logical_tick: u64,
    ) -> crate::failures::Result<Option<crate::addressable_actor::delivery::Commit>> {
        let request = self.actor_delivery_native_commit_preview(target, logical_tick)?;
        self.admit(
            crate::node_service_hosting::OperationSpec {
                operation: &request.operation,
                subject: target.member,
                input_ref: &request.input_ref,
            },
            logical_tick,
        )?;
        crate::addressable_actor::delivery::Commit::observe_optional(
            self.runtime.service(target.member)?.host(),
            target.ingress_request_ref,
        )
    }
}
