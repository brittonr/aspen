pub(super) fn declaration_ref(
    declaration: &crate::system_extension::RecoveryGroupDeclaration,
) -> crate::failures::Result<String> {
    crate::codec::canonical_hash(&groupwire::declaration_value(declaration))
}

mod groupwire;
mod workwire;

pub(super) fn encode(state: &super::State) -> crate::failures::Result<preserves::IOValue> {
    validate_bounds(state)?;
    let groups = state.groups.values().map(groupwire::encode).collect::<crate::failures::Result<Vec<_>>>()?;
    let members = state
        .members
        .values()
        .map(|member| crate::system_extension::canonical_instance_record(member).map(|record| record.value))
        .collect::<crate::failures::Result<Vec<_>>>()?;
    let work = state.work.values().map(workwire::encode).collect();
    Ok(crate::codec::record("node-service-host-state-v1", vec![
        crate::codec::u64_value(state.revision),
        crate::codec::sequence(groups),
        crate::codec::sequence(members),
        crate::codec::sequence(work),
    ]))
}

pub(super) fn decode(bytes: &[u8]) -> crate::failures::Result<super::State> {
    let value = crate::codec::strict_canonical_decode(bytes)?.value;
    let fields = crate::codec::simple_record_fields(&value, "node-service-host-state-v1", 4)?;
    let mut state = super::State {
        revision: number(&fields[0])?,
        ..super::State::default()
    };
    for value in sequence(&fields[1], super::MAX_HOST_GROUPS)? {
        let group = groupwire::decode(&crate::codec::value_to_iovalue(&value))?;
        if state.groups.insert(group.declaration.group_id.clone(), group).is_some() {
            return Err(super::invalid("duplicate hosted group"));
        }
    }
    for value in sequence(&fields[2], super::MAX_HOST_MEMBERS)? {
        let bytes = crate::codec::canonical_bytes(&crate::codec::value_to_iovalue(&value))?;
        let member = crate::system_extension::decode_instance_record(&bytes)?;
        if state.members.insert(member.service_id.clone(), member).is_some() {
            return Err(super::invalid("duplicate hosted member"));
        }
    }
    for value in sequence(&fields[3], super::MAX_HOST_WORK)? {
        let work = workwire::decode(&crate::codec::value_to_iovalue(&value))?;
        if state.work.insert(work.presentation.work_ref.clone(), work).is_some() {
            return Err(super::invalid("duplicate hosted durable work"));
        }
    }
    validate_bounds(&state)?;
    debug_assert!(state.groups.len() <= super::MAX_HOST_GROUPS);
    debug_assert!(state.members.len() <= super::MAX_HOST_MEMBERS);
    Ok(state)
}

pub(super) fn number(value: &preserves::Value<preserves::IOValue>) -> crate::failures::Result<u64> {
    value
        .as_u64()
        .ok_or_else(|| super::invalid("hosting field must be u64"))?
        .map_err(|error| super::invalid(format!("hosting u64 out of range: {error}")))
}

pub(super) fn text(value: &preserves::Value<preserves::IOValue>) -> crate::failures::Result<String> {
    crate::codec::required_string_field(value, "hosting text")
}

pub(super) fn reference(value: &preserves::Value<preserves::IOValue>) -> crate::failures::Result<String> {
    crate::codec::required_content_ref_string(value, "hosting content reference")
}

pub(super) fn boolean(value: &preserves::Value<preserves::IOValue>) -> crate::failures::Result<bool> {
    value.as_boolean().ok_or_else(|| super::invalid("hosting field must be boolean"))
}

pub(super) fn sequence(
    value: &preserves::Value<preserves::IOValue>,
    maximum: usize,
) -> crate::failures::Result<Vec<preserves::Value<preserves::IOValue>>> {
    let values = crate::codec::required_sequence_field(value, "hosting collection")?;
    if values.len() > maximum {
        return Err(super::invalid("hosting collection exceeds item bound"));
    }
    Ok(values.into_owned())
}

pub(super) fn optional(reference: Option<&str>) -> preserves::IOValue {
    crate::codec::sequence(reference.iter().map(crate::codec::string).collect())
}

pub(super) fn parse_optional(value: &preserves::Value<preserves::IOValue>) -> crate::failures::Result<Option<String>> {
    let values = sequence(value, 1)?;
    values.first().map(reference).transpose()
}

fn validate_bounds(state: &super::State) -> crate::failures::Result<()> {
    if state.groups.len() > super::MAX_HOST_GROUPS
        || state.members.len() > super::MAX_HOST_MEMBERS
        || state.work.len() > super::MAX_HOST_WORK
    {
        return Err(super::invalid("node hosting state exceeds collection bound"));
    }
    let mut ownership = std::collections::BTreeSet::new();
    for group in state.groups.values() {
        let is_valid_declaration = crate::system_extension::validate_recovery_group(&group.declaration).is_empty()
            && group.declaration.max_restarts_per_group <= crate::system_extension::MAX_RECOVERY_HISTORY as u64;
        let is_within_bounds = group.history.len() <= crate::system_extension::MAX_RECOVERY_HISTORY
            && group.pending.len() <= super::MAX_HOST_MEMBERS * 2;
        let has_known_members =
            group.declaration.members.iter().all(|member| state.members.contains_key(&member.member_id));
        if !is_valid_declaration || !is_within_bounds || !has_known_members {
            return Err(super::invalid("invalid persisted hosted group"));
        }
        for member in &group.declaration.members {
            if !ownership.insert(member.member_id.as_str()) {
                return Err(super::invalid("member belongs to multiple persisted recovery groups"));
            }
        }
        if group.history.iter().any(|attempt| {
            attempt.observed_at_tick > group.last_tick
                || !group.declaration.members.iter().any(|member| member.member_id == attempt.member_id)
        }) || group.pending.iter().any(|action| {
            action.before.service_id != action.member
                || !group.declaration.members.iter().any(|member| member.member_id == action.member)
        }) {
            return Err(super::invalid("persisted recovery history/action escapes admitted group"));
        }
    }
    for work in state.work.values() {
        if !state.members.contains_key(&work.member)
            || work.payload.bytes.len() > super::MAX_HOST_PAYLOAD_BYTES
            || work.migrations.len() > super::MAX_HOST_WORK_MIGRATIONS
        {
            return Err(super::invalid("invalid persisted hosted work"));
        }
        if let Some(claim) = &work.claim {
            let member = state.members.get(&work.member).ok_or_else(|| super::invalid("unknown claim member"))?;
            let is_durable_work = work.presentation.class == crate::system_extension::WorkClass::Durable
                && claim.class == crate::system_extension::WorkClass::Durable;
            let is_current_claim =
                claim.generation == member.lifecycle.generation && claim.incarnation == member.lifecycle.incarnation;
            if !is_durable_work || !is_current_claim {
                return Err(super::invalid("persisted work claim is not current for its member"));
            }
        }
        for (index, migration) in work.migrations.iter().enumerate() {
            let target = work.migrations.get(index.saturating_add(1)).map_or(&work.presentation, |next| &next.source);
            if migration.source.work_ref != work.presentation.work_ref
                || migration.source.class != crate::system_extension::WorkClass::Durable
                || migration.source.generation.checked_add(1) != Some(target.generation)
            {
                return Err(super::invalid("persisted durable work migration lineage is not adjacent"));
            }
        }
        crate::system_extension::admit_callback_value(&work.payload, super::MAX_HOST_PAYLOAD_BYTES as u64)
            .map_err(|error| super::invalid(format!("invalid durable payload: {error:?}")))?;
    }
    debug_assert!(state.groups.len() <= super::MAX_HOST_GROUPS);
    debug_assert!(state.work.len() <= super::MAX_HOST_WORK);
    Ok(())
}
