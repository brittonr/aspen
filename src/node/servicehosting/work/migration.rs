/// Explicitly migrate retained logical work; ordinary readmission never changes generation.
pub(in crate::node_service_hosting) fn readmit_migrated<
    A: super::super::AuthorityPort,
    R: super::super::RuntimePort,
>(
    host: &mut super::super::Host<A, R>,
    member: &str,
    input: &super::super::MigratedWorkInput,
    logical_tick: u64,
) -> crate::failures::Result<crate::system_extension::DeliveryClaim> {
    let group_id = host.member_group(member)?;
    host.available_group(&group_id, logical_tick)?;
    crate::system_extension::admit_callback_value(&input.payload, super::super::MAX_HOST_PAYLOAD_BYTES as u64)
        .map_err(|error| super::super::invalid(format!("migrated work payload denied: {error:?}")))?;
    let current = host
        .state
        .members
        .get(member)
        .ok_or_else(|| super::super::invalid("unknown migrated work member"))?;
    let work = host
        .state
        .work
        .get(&input.work_ref)
        .ok_or_else(|| super::super::invalid("unknown migrated logical work"))?;
    require_readmit_eligibility(member, current, work)?;
    let receipt = host.runtime.migration(super::super::MigrationQuery {
        member,
        migration_ref: &input.migration_ref,
    })?;
    validate_receipt(&receipt, current)?;
    let input_ref = input_ref(input)?;
    let admission_ref = host.admit(
        super::super::OperationSpec {
            operation: "readmit-migrated",
            subject: member,
            input_ref: &input_ref,
        },
        logical_tick,
    )?;
    let claim = super::claim_for(&host.state, super::ClaimSpec {
        member,
        work_ref: &input.work_ref,
        receipt: &admission_ref,
    })?;
    let mut next = host.state.clone();
    let work = next
        .work
        .get_mut(&input.work_ref)
        .ok_or_else(|| super::super::invalid("migrated work disappeared"))?;
    debug_assert!(!admission_ref.is_empty());
    work.migrations.push(super::super::WorkMigration {
        source: work.presentation.clone(),
        source_payload_ref: work.payload.value_ref.clone(),
        migration_ref: input.migration_ref.clone(),
        admission_ref,
    });
    work.presentation.generation = claim.generation;
    work.presentation.incarnation = claim.incarnation;
    work.payload = input.payload.clone();
    work.claim = Some(claim.clone());
    work.state = super::super::WorkState::Claimed;
    debug_assert_eq!(work.state, super::super::WorkState::Claimed);
    next.groups
        .get_mut(&group_id)
        .ok_or_else(|| super::super::invalid("unknown migrated work group"))?
        .last_tick = logical_tick;
    host.commit(next)?;
    Ok(claim)
}

fn require_readmit_eligibility(
    member: &str,
    current: &crate::system_extension::GuestInstanceRecord,
    work: &super::super::Work,
) -> crate::failures::Result<()> {
    let is_adjacent_durable = work.member == member
        && work.presentation.class == crate::system_extension::WorkClass::Durable
        && work.presentation.generation.checked_add(1) == Some(current.lifecycle.generation);
    let is_running_member =
        current.is_accepting_ingress && current.lifecycle.phase == crate::system_extension::LifecyclePhase::Running;
    let is_migratable = !matches!(work.state, super::super::WorkState::Unknown | super::super::WorkState::Completed)
        && work.migrations.len() < super::super::MAX_HOST_WORK_MIGRATIONS;
    if !is_adjacent_durable || !is_running_member || !is_migratable {
        return Err(super::super::invalid(
            "logical work is not eligible for an adjacent admitted generation migration",
        ));
    }
    Ok(())
}

fn validate_receipt(
    value: &preserves::IOValue,
    current: &crate::system_extension::GuestInstanceRecord,
) -> crate::failures::Result<()> {
    let fields = crate::codec::simple_record_fields(value, "system-extension-state-migration-v1", 11)?;
    if super::super::codec::text(&fields[0])? != crate::system_extension::SYSTEM_EXTENSION_STATE_MIGRATION_SCHEMA
        || text_field(&fields[1], "operation")? != "upgrade"
    {
        return Err(super::super::invalid("durable migration receipt does not bind the executing replacement"));
    }
    if text_field(&fields[2], "extension-id")? != current.extension_id
        || text_field(&fields[3], "service-id")? != current.service_id
    {
        return Err(super::super::invalid("durable migration receipt does not bind the executing replacement"));
    }
    if text_field(&fields[5], "next-manifest-ref")? != current.manifest_ref
        || number_field(&fields[9], "generation")? != current.lifecycle.generation.get()
    {
        return Err(super::super::invalid("durable migration receipt does not bind the executing replacement"));
    }
    Ok(())
}

fn text_field(value: &preserves::Value<preserves::IOValue>, label: &str) -> crate::failures::Result<String> {
    let value = crate::codec::value_to_iovalue(value);
    let fields = crate::codec::simple_record_fields(&value, label, 1)?;
    super::super::codec::text(&fields[0])
}

fn number_field(value: &preserves::Value<preserves::IOValue>, label: &str) -> crate::failures::Result<u64> {
    let value = crate::codec::value_to_iovalue(value);
    let fields = crate::codec::simple_record_fields(&value, label, 1)?;
    super::super::codec::number(&fields[0])
}

pub(in crate::node_service_hosting) fn input_ref(
    input: &super::super::MigratedWorkInput,
) -> crate::failures::Result<String> {
    crate::codec::canonical_hash(&crate::codec::record("host-migrated-work-input-v1", vec![
        crate::codec::string(&input.work_ref),
        crate::codec::string(&input.migration_ref),
        crate::codec::string(&input.payload.value_ref),
    ]))
}
