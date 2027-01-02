pub(super) fn status<A: super::super::AuthorityPort, R: super::super::RuntimePort>(
    host: &mut super::super::Host<A, R>,
    logical_tick: u64,
) -> crate::failures::Result<preserves::IOValue> {
    let input_ref = host.state_ref()?;
    host.admit(
        super::super::OperationSpec {
            operation: "status",
            subject: "node-service-host",
            input_ref: &input_ref,
        },
        logical_tick,
    )?;
    let members = host
        .state
        .members
        .values()
        .map(|member| member_status(host, member))
        .collect::<crate::failures::Result<Vec<_>>>()?;
    let work = host.state.work.values().map(work_status).collect();
    let groups = host.state.groups.values().map(group_status).collect();
    debug_assert!(!input_ref.is_empty());
    debug_assert_eq!(members.len(), host.state.members.len());
    Ok(crate::codec::record("node-service-host-status-v1", vec![
        crate::codec::string(&host.state_ref()?),
        crate::codec::sequence(groups),
        crate::codec::sequence(members),
        crate::codec::sequence(work),
    ]))
}

fn member_status<A: super::super::AuthorityPort, R: super::super::RuntimePort>(
    host: &super::super::Host<A, R>,
    persisted: &crate::system_extension::GuestInstanceRecord,
) -> crate::failures::Result<preserves::IOValue> {
    let observed = host.runtime.instance(&persisted.service_id)?;
    let group_id = host.member_group(&persisted.service_id)?;
    let group = host.state.groups.get(&group_id).ok_or_else(|| super::super::invalid("unknown status group"))?;
    debug_assert_eq!(observed.service_id, persisted.service_id);
    debug_assert!(!group_id.is_empty());
    let is_accepting = persisted.is_accepting_ingress
        && observed.is_accepting_ingress
        && !group.is_terminal
        && group.pending.is_empty();
    Ok(crate::codec::record("host-member-status-v1", vec![
        crate::codec::string(&observed.service_id),
        crate::codec::u64_value(observed.lifecycle.generation.get()),
        crate::codec::u64_value(observed.lifecycle.incarnation.get()),
        crate::codec::string(observed.lifecycle.phase.as_str()),
        crate::codec::bool_value(crate::codec::BooleanAtom::from(is_accepting)),
        super::super::codec::optional(observed.state_ref.as_deref()),
        super::super::codec::optional(observed.checkpoint_ref.as_deref()),
        crate::codec::u64_value(observed.callback_sequence),
        crate::codec::string(&observed.manifest_ref),
        native_inventory(&observed),
    ]))
}

fn work_status(work: &super::super::Work) -> preserves::IOValue {
    crate::codec::record("host-work-status-v1", vec![
        crate::codec::string(&work.member),
        crate::codec::string(&work.presentation.work_ref),
        crate::codec::string(match work.state {
            super::super::WorkState::Pending => "pending",
            super::super::WorkState::Claimed => "claimed",
            super::super::WorkState::Unknown => "unknown",
            super::super::WorkState::Completed => "completed",
        }),
        super::super::codec::optional(work.claim.as_ref().map(|claim| claim.claim_ref.as_str())),
        super::super::codec::optional(work.receipt_ref.as_deref()),
        crate::codec::string(work.presentation.class.as_str()),
        crate::codec::u64_value(work.presentation.generation.get()),
        crate::codec::u64_value(work.presentation.incarnation.get()),
        crate::codec::string(&work.payload.value_ref),
        crate::codec::sequence(
            work.migrations
                .iter()
                .map(|migration| {
                    crate::codec::record("host-work-lineage-v1", vec![
                        crate::codec::u64_value(migration.source.generation.get()),
                        crate::codec::u64_value(migration.source.incarnation.get()),
                        crate::codec::string(&migration.source_payload_ref),
                        crate::codec::string(&migration.migration_ref),
                        crate::codec::string(&migration.admission_ref),
                    ])
                })
                .collect(),
        ),
    ])
}

fn group_status(group: &super::super::Group) -> preserves::IOValue {
    crate::codec::record("host-group-status-v1", vec![
        crate::codec::string(&group.declaration.group_id),
        crate::codec::u64_value(group.last_tick),
        crate::codec::u64_value(group.history.len() as u64),
        crate::codec::u64_value(group.pending.len() as u64),
        crate::codec::bool_value(crate::codec::BooleanAtom::from(group.is_terminal)),
        crate::codec::string(&group.declaration.elapsed_source_ref),
        crate::codec::string(&group.admission_ref),
        crate::codec::sequence(
            group
                .history
                .iter()
                .map(|attempt| {
                    crate::codec::record("host-attempt-v1", vec![
                        crate::codec::string(&attempt.member_id),
                        crate::codec::u64_value(attempt.observed_at_tick),
                    ])
                })
                .collect(),
        ),
    ])
}

fn native_inventory(member: &crate::system_extension::GuestInstanceRecord) -> preserves::IOValue {
    crate::codec::sequence(
        crate::system_extension::classify_guest_restore(member)
            .iter()
            .map(|entry| {
                crate::codec::record("host-native-recovery-v1", vec![
                    crate::codec::string(&entry.operation_ref),
                    crate::codec::string(entry.kind.as_str()),
                    crate::codec::string(match entry.class {
                        crate::system_extension::GuestRestoreClass::NotStarted => "not-started",
                        crate::system_extension::GuestRestoreClass::RunningObserved => "running-observed",
                        crate::system_extension::GuestRestoreClass::Terminal => "terminal",
                        crate::system_extension::GuestRestoreClass::Unknown => "unknown",
                        crate::system_extension::GuestRestoreClass::Stale => "stale",
                    }),
                    crate::codec::bool_value(crate::codec::BooleanAtom::from(entry.is_retry_permitted)),
                ])
            })
            .collect(),
    )
}
