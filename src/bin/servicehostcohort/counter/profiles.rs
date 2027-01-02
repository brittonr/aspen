pub(super) struct Selected {
    pub time: molten::fabric_time::Profile,
    pub membership: molten::fabric_membership::Profile,
    pub policy: molten::core_api::coordination_delivery::DispatchRule,
    pub descriptors: Vec<molten::fabric::FabricPortDescriptor>,
}

pub(super) fn build(
    context: &super::super::service::Context<'_>,
    operator: &super::super::operator::Authority,
    placement: &molten::addressable_actor::command::placement::Selection,
) -> molten::failures::Result<Selected> {
    let source = context.source;
    let time_ref = super::super::source::record(&source.root, "counter-live-time-selection-v1", vec![
        molten::codec::string(&source.validation.selected_output_validation_ref),
        molten::codec::string("live-logical-monotonic-128-timers-bounded-v1"),
    ])?;
    let time = molten::fabric_time::admit_profile(&time_descriptor(time_ref))?;
    super::super::source::retain(&source.root, &time.value)?;
    let membership_ref = super::super::source::record(&source.root, "counter-static-membership-selection-v1", vec![
        molten::codec::string(&placement.node_id),
        molten::codec::string(&placement.authority_ref),
        molten::codec::string(&source.validation.selected_output_validation_ref),
    ])?;
    let membership = molten::fabric_membership::profile(&molten::fabric_membership::MembershipSourceProfile {
        schema: molten::fabric_membership::MEMBERSHIP_SOURCE_PROFILE_SCHEMA.to_string(),
        profile_id: "counter-static-membership-v1".to_string(),
        profile_ref: membership_ref,
        provider_kind: molten::fabric_membership::MembershipProviderKind::Static,
        authority_strength: molten::fabric_membership::MembershipAuthorityStrength::OperatorDeclared,
        authority_scope: placement.node_id.clone(),
        max_view_age_ticks: 100,
        non_claims: molten::fabric_membership::REQUIRED_MEMBERSHIP_NON_CLAIMS.to_vec(),
    })?;
    super::super::source::retain(&source.root, &membership.value)?;
    let grant = |ability: &str| {
        operator.grant(&source.root, super::super::operator::GrantSpec {
            resource: &format!("molten://addressable-counter/{}", placement.service_id),
            ability,
            subject_ref: &placement.authority_ref,
        })
    };
    let policy = delivery_policy(DeliveryAuthorities {
        complete: grant("complete")?,
        expire: grant("expire")?,
        redrive: grant("redrive")?,
        retain: grant("retain")?,
    });
    molten::core_api::coordination_delivery::validate_dispatch_rule(&policy)
        .map_err(|issues| super::super::invalid(format!("counter delivery policy denied: {issues:?}")))?;
    let mut descriptors = delivery_descriptors(context);
    descriptors.extend(
        molten::fabric_time::port_descriptors(&time)
            .into_iter()
            .filter(|descriptor| descriptor.port_id == molten::fabric_time::FABRIC_TIMER_PORT_ID),
    );
    descriptors.extend(molten::fabric_membership::port_descriptors(&membership));
    for descriptor in &descriptors {
        let (_, value) = molten::fabric::canonical_port_descriptor(descriptor)?;
        super::super::source::retain(&source.root, &value)?;
    }
    debug_assert!(!descriptors.is_empty());
    debug_assert!(!time.profile_ref.is_empty());
    Ok(Selected {
        time,
        membership,
        policy,
        descriptors,
    })
}

pub(super) fn time_descriptor(reference: String) -> molten::fabric_time::TimeProfileDescriptor {
    molten::fabric_time::TimeProfileDescriptor {
        schema: molten::fabric_time::FABRIC_TIME_PROFILE_SCHEMA.to_string(),
        profile_id: "counter-live-time-v1".to_string(),
        profile_ref: reference,
        kind: molten::fabric_time::TimeProfileKind::Live,
        supported_domains: molten::fabric_time::REQUIRED_TIME_DOMAINS.to_vec(),
        max_span_ticks: 1_000_000_000_000,
        max_uncertainty_ticks: 1,
        max_timers: 128,
        max_runnables: 128,
        max_entropy_request_bytes: 1,
        max_entropy_total_bytes: 1,
        max_scheduler_concurrency: 1,
        max_scheduler_queue_depth: 128,
        fairness_bound_turns: None,
        scheduler_policy: molten::fabric_time::SchedulerPolicy {
            ordering: molten::fabric_time::SchedulerOrdering::Fifo,
            replay: molten::fabric_time::SchedulerReplayPolicy::RecordedChoiceRequired,
            overload: molten::fabric_time::SchedulerOverloadPolicy::Reject,
        },
        evidence_mode: molten::fabric_time::TimeEvidenceMode::SelectedSemanticBoundaries,
        non_claims: molten::fabric_time::REQUIRED_TIME_NON_CLAIMS.to_vec(),
    }
}

pub(super) struct ServicePair<'a> {
    pub(super) actor_member: &'a str,
    pub(super) actor_group: &'a molten::system_extension::RecoveryGroupDeclaration,
    pub(super) delivery_member: &'a str,
    pub(super) delivery_group: &'a molten::system_extension::RecoveryGroupDeclaration,
}

pub(super) fn build_services(
    context: &super::super::service::Context<'_>,
    selected: &mut Selected,
    delivery_policy_ref: &str,
    pair: ServicePair<'_>,
) -> molten::failures::Result<(
    molten::node_service_host::codec::ExtensionInput,
    molten::node_service_host::codec::ExtensionInput,
)> {
    let actor_descriptors = molten::fabric_membership::port_descriptors(&selected.membership);
    let actor_service = super::super::service::build_counter(
        context,
        super::super::service::CounterTarget {
            member: pair.actor_member,
            delivery_policy_ref,
        },
        pair.actor_group,
        actor_descriptors,
    )?;
    let delivery_service = super::super::service::build_counter(
        context,
        super::super::service::CounterTarget {
            member: pair.delivery_member,
            delivery_policy_ref,
        },
        pair.delivery_group,
        std::mem::take(&mut selected.descriptors),
    )?;
    debug_assert!(selected.descriptors.is_empty());
    debug_assert_ne!(actor_service.manifest.service_id, delivery_service.manifest.service_id);
    Ok((actor_service, delivery_service))
}

pub(super) struct DeliveryAuthorities {
    pub(super) complete: String,
    pub(super) expire: String,
    pub(super) redrive: String,
    pub(super) retain: String,
}

pub(super) fn delivery_policy(
    authorities: DeliveryAuthorities,
) -> molten::core_api::coordination_delivery::DispatchRule {
    molten::core_api::coordination_delivery::DispatchRule {
        schema: molten::core_api::coordination_delivery::DELIVERY_POLICY_SCHEMA.to_string(),
        policy_id: "counter-durable-delivery-v1".to_string(),
        visibility_lease_ticks: 100,
        maximum_attempts: 2,
        retry_base_backoff_ticks: 5,
        retry_maximum_backoff_ticks: 5,
        retry_backoff: molten::core_api::coordination_delivery::DispatchBackoff::Fixed,
        ordering: molten::core_api::coordination_delivery::DispatchOrdering::StrictFifo,
        dead_letter_queue_id: "counter-dead-letter".to_string(),
        dead_letter_retention_ticks: 100,
        ready_max_items: 128,
        in_flight_max_items: 128,
        retry_max_items: 128,
        dead_letter_max_items: 128,
        metadata_limit_bytes: 1024,
        status_max_items: 128,
        completion_authority_ref: authorities.complete,
        expiry_authority_ref: authorities.expire,
        redrive_authority_ref: authorities.redrive,
        retention_authority_ref: authorities.retain,
        retryable_failure_classes: ["transient".to_string()].into_iter().collect(),
        poison_failure_classes: ["poison".to_string()].into_iter().collect(),
        poison_item_handling: molten::core_api::coordination_delivery::PoisonItemHandling::DeadLetter,
        non_claims: molten::core_api::coordination_delivery::required_dispatch_non_claims(),
    }
}

fn delivery_descriptors(context: &super::super::service::Context<'_>) -> Vec<molten::fabric::FabricPortDescriptor> {
    let specifications = [
        (
            molten::core_api::coordination_delivery::PORT_CONSISTENCY,
            molten::fabric::FabricPortClass::Consistency,
            molten::fabric::FabricAuthority::Consistency,
            molten::fabric::FabricResource::Concurrency,
        ),
        (
            molten::core_api::coordination_delivery::PORT_DURABLE_STATE,
            molten::fabric::FabricPortClass::DurableState,
            molten::fabric::FabricAuthority::DurableState,
            molten::fabric::FabricResource::StorageBytes,
        ),
        (
            molten::core_api::coordination_delivery::PORT_LOGICAL_TIME,
            molten::fabric::FabricPortClass::Time,
            molten::fabric::FabricAuthority::Time,
            molten::fabric::FabricResource::LogicalTime,
        ),
        (
            molten::core_api::coordination_delivery::PORT_RESOURCE,
            molten::fabric::FabricPortClass::Resources,
            molten::fabric::FabricAuthority::Resources,
            molten::fabric::FabricResource::QueueDepth,
        ),
        (
            molten::core_api::coordination_delivery::PORT_OBSERVABILITY,
            molten::fabric::FabricPortClass::Evidence,
            molten::fabric::FabricAuthority::Evidence,
            molten::fabric::FabricResource::Diagnostics,
        ),
    ];
    let descriptors: Vec<_> = specifications
        .into_iter()
        .map(|(port, class, authority, resource)| molten::fabric::FabricPortDescriptor {
            schema: molten::fabric::FABRIC_PORT_DESCRIPTOR_SCHEMA.to_string(),
            port_id: port.to_string(),
            version: "v1".to_string(),
            class,
            operation_classes: vec!["coordination-delivery".to_string()],
            input_schema_refs: vec![molten::codec::content_ref_from_bytes(
                molten::core_api::coordination_delivery::DELIVERY_REQUEST_SCHEMA.as_bytes(),
            )],
            output_schema_refs: vec![molten::codec::content_ref_from_bytes(
                molten::core_api::coordination_delivery::DELIVERY_STATE_SCHEMA.as_bytes(),
            )],
            authority_requirements: vec![authority],
            resource_requirements: vec![resource],
            determinism: molten::fabric::DeterminismClass::ExternalEffect,
            replay: molten::fabric::ReplayClass::RecordedEffectRequired,
            implementation_profile: "counter-existing-owner-delivery-v1".to_string(),
            conformance_refs: vec![context.source.validation.selected_output_validation_ref.clone()],
            non_claims: molten::fabric::REQUIRED_FABRIC_NON_CLAIMS.to_vec(),
            enabled: true,
        })
        .collect();
    debug_assert_eq!(descriptors.len(), specifications.len());
    debug_assert!(descriptors.iter().all(|descriptor| descriptor.enabled));
    descriptors
}

pub(super) fn admit(
    service: &molten::node_service_host::codec::ExtensionInput,
) -> molten::failures::Result<molten::system_extension::AdmittedManifest> {
    let tier = molten::fabric::canonical_extension_tier_admission(&service.tier)?;
    molten::system_extension::admit_manifest(&service.manifest, &service.descriptors, &tier, &[
        molten::system_extension::ExecutionProfile::NativeProcess,
    ])
}

pub(super) fn delivery_manifest(
    admitted: &molten::system_extension::AdmittedManifest,
    selected: &Selected,
) -> molten::failures::Result<molten::core_api::coordination_delivery::DispatchManifest> {
    let bindings = molten::core_api::coordination_delivery::REQUIRED_DELIVERY_PORTS
        .into_iter()
        .map(|port| {
            let key = molten::fabric::FabricPortKey {
                port_id: port.to_string(),
                version: "v1".to_string(),
            };
            let binding = admitted
                .binding_for(&key)
                .ok_or_else(|| super::super::invalid("counter delivery lacks exact host binding"))?;
            Ok((port.to_string(), binding.binding_ref.clone()))
        })
        .collect::<molten::failures::Result<_>>()?;
    let manifest = molten::core_api::coordination_delivery::DispatchManifest {
        schema: molten::core_api::coordination_delivery::DELIVERY_MANIFEST_SCHEMA.to_string(),
        extension_id: admitted.manifest().extension_id.clone(),
        service_id: admitted.manifest().service_id.clone(),
        service_generation: 1,
        implementation_ref: admitted.manifest().implementation_ref.clone(),
        time_profile_ref: selected.time.profile.profile_ref.clone(),
        policy_ref: molten::core_api::coordination_delivery::identify_dispatch_policy(&selected.policy),
        port_bindings: bindings,
        non_claims: molten::core_api::coordination_delivery::required_dispatch_non_claims(),
    };
    molten::core_api::coordination_delivery::validate_dispatch_manifest(&manifest, &selected.policy)
        .map_err(|issues| super::super::invalid(format!("counter delivery manifest denied: {issues:?}")))?;
    debug_assert_eq!(manifest.service_generation, 1);
    debug_assert!(!manifest.port_bindings.is_empty());
    Ok(manifest)
}
