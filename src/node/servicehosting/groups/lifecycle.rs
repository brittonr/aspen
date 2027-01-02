pub(super) fn upgrade<A: super::super::AuthorityPort, R: super::super::RuntimePort>(
    host: &mut super::super::Host<A, R>,
    spec: super::super::MemberAdmission<'_>,
    logical_tick: u64,
) -> crate::failures::Result<()> {
    let super::super::MemberAdmission { member, admission_ref } = spec;
    crate::codec::ContentRef::parse(admission_ref)?;
    let group_id = host.member_group(member)?;
    host.available_group(&group_id, logical_tick)?;
    let receipt = host.admit(
        super::super::OperationSpec {
            operation: "upgrade",
            subject: member,
            input_ref: admission_ref,
        },
        logical_tick,
    )?;
    let mut next = host.state.clone();
    let pending = vec![
        host.action(member, super::super::RuntimeAction::Drain)?,
        host.action(member, super::super::RuntimeAction::Checkpoint)?,
        host.action(member, super::super::RuntimeAction::Upgrade {
            admission_ref: admission_ref.to_string(),
        })?,
    ];
    super::fence(&mut next, member);
    let group = next.groups.get_mut(&group_id).ok_or_else(|| super::super::invalid("unknown upgrade group"))?;
    debug_assert_eq!(pending.len(), 3);
    debug_assert!(!receipt.is_empty());
    group.pending = pending;
    group.last_tick = logical_tick;
    group.admission_ref = receipt;
    host.commit(next)?;
    host.drive(&group_id, logical_tick)
}

/// Reconcile an interrupted intent against actual persisted native state; never rerun it.
pub(super) fn reconcile<A: super::super::AuthorityPort, R: super::super::RuntimePort>(
    host: &mut super::super::Host<A, R>,
    group_id: &str,
    logical_tick: u64,
) -> crate::failures::Result<()> {
    let group = host.state.groups.get(group_id).ok_or_else(|| super::super::invalid("unknown recovery group"))?;
    if logical_tick < group.last_tick {
        return Err(super::super::invalid("hosting logical time regressed"));
    }
    let input_ref = host.state_ref()?;
    host.admit(
        super::super::OperationSpec {
            operation: "reconcile",
            subject: group_id,
            input_ref: &input_ref,
        },
        logical_tick,
    )?;
    host.drive(group_id, logical_tick)
}

pub(super) fn drive<A: super::super::AuthorityPort, R: super::super::RuntimePort>(
    host: &mut super::super::Host<A, R>,
    group_id: &str,
    logical_tick: u64,
) -> crate::failures::Result<()> {
    loop {
        let action = host.state.groups.get(group_id).and_then(|group| group.pending.first()).cloned();
        let Some(mut action) = action else {
            return Ok(());
        };
        let observed = if action.is_attempted {
            let observed = host.runtime.instance(&action.member)?;
            // Native execution commits an instance mutation before every external callback.
            // Exact durable equality proves this action never reached that boundary.
            if observed == action.before {
                let mut next = host.state.clone();
                next.groups
                    .get_mut(group_id)
                    .and_then(|group| group.pending.first_mut())
                    .ok_or_else(|| super::super::invalid("pending lifecycle action disappeared"))?
                    .is_attempted = false;
                host.commit(next)?;
                continue;
            }
            require_postcondition(&action, &observed)?;
            observed
        } else {
            action.before = host.runtime.instance(&action.member)?;
            let mut next = host.state.clone();
            let pending = next
                .groups
                .get_mut(group_id)
                .and_then(|group| group.pending.first_mut())
                .ok_or_else(|| super::super::invalid("pending lifecycle action disappeared"))?;
            pending.before = action.before.clone();
            pending.is_attempted = true;
            host.commit(next)?;
            let observed = host.runtime.apply(&action.member, &action.kind, logical_tick)?;
            require_postcondition(&action, &observed)?;
            observed
        };
        let mut next = host.state.clone();
        next.members.insert(action.member, observed);
        let group = next.groups.get_mut(group_id).ok_or_else(|| super::super::invalid("unknown recovery group"))?;
        group.pending.remove(0);
        group.last_tick = logical_tick;
        host.commit(next)?;
    }
}

fn require_postcondition(
    action: &super::super::Action,
    observed: &crate::system_extension::GuestInstanceRecord,
) -> crate::failures::Result<()> {
    let before = &action.before;
    if observed.instance_id != before.instance_id
        || observed.service_id != before.service_id
        || observed.extension_id != before.extension_id
    {
        return Err(super::super::invalid("native lifecycle observation changed member identity"));
    }
    let is_same_generation = observed.lifecycle.generation == before.lifecycle.generation;
    let is_same_incarnation = observed.lifecycle.incarnation == before.lifecycle.incarnation;
    let phase = observed.lifecycle.phase;
    let is_completed = match action.kind {
        super::super::RuntimeAction::Start => {
            is_same_generation
                && phase == crate::system_extension::LifecyclePhase::Running
                && is_same_incarnation
                && observed.callback_sequence > before.callback_sequence
        }
        super::super::RuntimeAction::Stop => {
            is_same_generation && is_same_incarnation && phase == crate::system_extension::LifecyclePhase::Stopped
        }
        super::super::RuntimeAction::Fence => {
            is_same_generation && is_same_incarnation && phase == crate::system_extension::LifecyclePhase::Failed
        }
        super::super::RuntimeAction::Restart => {
            is_same_generation
                && phase == crate::system_extension::LifecyclePhase::Running
                && observed.lifecycle.incarnation > before.lifecycle.incarnation
                && before.lifecycle.restart_attempts.checked_add(1) == Some(observed.lifecycle.restart_attempts)
        }
        super::super::RuntimeAction::Recover => {
            is_same_generation
                && phase == crate::system_extension::LifecyclePhase::Running
                && before.lifecycle.incarnation.checked_add(1) == Some(observed.lifecycle.incarnation)
                && observed.lifecycle.restart_attempts == before.lifecycle.restart_attempts
                && observed.checkpoint_ref == before.checkpoint_ref
                && observed.state_ref.is_some()
                && observed.is_accepting_ingress
                && observed.callback_sequence > before.callback_sequence
        }
        super::super::RuntimeAction::Drain => {
            is_same_generation && is_same_incarnation && phase == crate::system_extension::LifecyclePhase::Drained
        }
        super::super::RuntimeAction::Checkpoint => {
            is_same_generation
                && is_same_incarnation
                && observed.checkpoint_ref.is_some()
                && observed.callback_sequence > before.callback_sequence
                && matches!(
                    phase,
                    crate::system_extension::LifecyclePhase::Running | crate::system_extension::LifecyclePhase::Drained
                )
        }
        super::super::RuntimeAction::Upgrade { ref admission_ref } => {
            is_upgrade_completed(before, observed, admission_ref)?
        }
    };
    if !is_completed {
        // The callback may already have taken effect; report uncertainty as a class, not harness text.
        return Err(crate::failures::Failure::classified(
            crate::failures::FailureClass::UncertainExternalOutcome,
            "native lifecycle intent remains uncertain; callback is not repeated",
        ));
    }
    debug_assert!(is_completed);
    debug_assert_eq!(observed.instance_id, before.instance_id);
    Ok(())
}

fn is_upgrade_completed(
    before: &crate::system_extension::GuestInstanceRecord,
    observed: &crate::system_extension::GuestInstanceRecord,
    admission_ref: &str,
) -> crate::failures::Result<bool> {
    let observed_ref = crate::codec::canonical_hash(&crate::codec::record("host-native-replacement-v1", vec![
        crate::codec::string(&observed.manifest_ref),
        crate::codec::string(&observed.executable_ref),
        crate::codec::string(&observed.profile_ref),
    ]))?;
    Ok(before.lifecycle.generation.checked_add(1) == Some(observed.lifecycle.generation)
        && observed.lifecycle.incarnation == before.lifecycle.incarnation
        && observed.lifecycle.phase == crate::system_extension::LifecyclePhase::Running
        && observed.state_ref.is_some()
        && observed_ref == admission_ref)
}
