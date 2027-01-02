//! Shell routing for the local dataspace adapter: the pure route plus its tracing events.

type Envelope = crate::Envelope;
type LocalDelivery = super::LocalDelivery;
type Result<T> = molten_node_host::error::Result<T>;

/// Routes envelopes through `LocalAdapter::route` and records the adapter's tracing events.
pub trait LocalAdapterRouting {
    fn route_envelope(&self, envelope: &Envelope) -> Result<Vec<LocalDelivery>>;
}

impl LocalAdapterRouting for super::LocalAdapter {
    #[cfg_attr(
        any(feature = "profiler", feature = "profiler-disabled"),
        flux_profiler::timed("molten_dataspace_route_envelope")
    )]
    fn route_envelope(&self, envelope: &Envelope) -> Result<Vec<LocalDelivery>> {
        let route = self.route(envelope)?;
        for route_match in &route.matches {
            tracing::event!(
                tracing::Level::DEBUG,
                adapter = "local-dataspace",
                actor = route_match.delivery.actor.as_str(),
                pattern_ref = route_match.pattern_ref.as_str(),
                subject_ref = route.subject_ref.as_str(),
                "runtime adapter pattern matched"
            );
        }
        tracing::event!(
            tracing::Level::DEBUG,
            adapter = "local-dataspace",
            decision = "route",
            subject_ref = route.subject_ref.as_str(),
            deliveries = route.matches.len(),
            "runtime adapter decision"
        );
        let expected_deliveries = route.matches.len();
        debug_assert!(!route.subject_ref.is_empty());
        let deliveries = route.into_deliveries();
        debug_assert_eq!(deliveries.len(), expected_deliveries);
        Ok(deliveries)
    }
}
