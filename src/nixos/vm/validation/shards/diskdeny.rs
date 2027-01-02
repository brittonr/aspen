use super::super::*;

pub(in super::super) struct DenialScope<'a> {
    pub(in super::super) receipt: &'a ParsedFaultReceipt,
    pub(in super::super) descriptors: &'a FaultDescriptors<'a>,
    pub(in super::super) topology: &'a ParsedTopology,
    pub(in super::super) input: &'a NixosVmFaultEvidenceInput<'a>,
}

struct DenialBundle<'a> {
    descriptor: &'a ParsedFaultDescriptor,
    topology: &'a ParsedTopology,
    attempt: &'a ParsedStateAttempt,
    pre: &'a ParsedStateObservation,
    post: &'a ParsedStateObservation,
}

pub(in super::super) fn validate_observed_storage_denial(
    scope: DenialScope<'_>,
    diagnostics: &mut impl crate::bounded::VecSink<String>,
) -> Result<()> {
    let Some((descriptor, _)) = scope
        .descriptors
        .values
        .iter()
        .zip(scope.descriptors.refs)
        .find(|(_, reference)| *reference == &scope.receipt.descriptor_ref)
    else {
        push_if(diagnostics, true, "vm-fault-observed-denial-missing-descriptor")?;
        return Ok(());
    };
    push_if(
        diagnostics,
        descriptor.fault_kind != "permission-denied-state-root"
            || descriptor.command_profile != "node-status-health-write"
            || descriptor.expected_outcome != "deny-before-side-effects"
            || scope.receipt.decision != "deny"
            || scope.receipt.host_support != "supported",
        "vm-fault-observed-denial-wrong-operation",
    )?;
    let (Some(attempt_value), Some(pre_value), Some(post_value)) =
        (scope.input.attempt_value, scope.input.pre_observation_value, scope.input.post_observation_value)
    else {
        push_if(diagnostics, true, "vm-fault-observed-denial-missing-operation-observations")?;
        return Ok(());
    };
    let (Ok(attempt), Ok(pre), Ok(post)) = (
        parse_state_attempt(attempt_value),
        parse_state_observation(pre_value),
        parse_state_observation(post_value),
    ) else {
        push_if(diagnostics, true, "vm-fault-observed-denial-invalid-operation-observations")?;
        return Ok(());
    };
    check_denial_refs(scope.receipt, [attempt_value, pre_value, post_value], diagnostics)?;
    let bundle = DenialBundle {
        descriptor,
        topology: scope.topology,
        attempt: &attempt,
        pre: &pre,
        post: &post,
    };
    push_if(diagnostics, has_binding_mismatch(&bundle), "vm-fault-observed-denial-binding-mismatch")?;
    push_if(diagnostics, has_permission_mismatch(&bundle), "vm-fault-observed-denial-permissions-not-denied")?;
    push_if(
        diagnostics,
        !pre.target_absent || !post.target_absent || pre.tree_ref != post.tree_ref,
        "vm-fault-observed-denial-protected-state-changed",
    )?;
    debug_assert_eq!(scope.descriptors.values.len(), scope.descriptors.refs.len());
    debug_assert!(!scope.receipt.descriptor_ref.is_empty());
    Ok(())
}

fn check_denial_refs(
    receipt: &ParsedFaultReceipt,
    values: [&IoValue; 3],
    diagnostics: &mut impl crate::bounded::VecSink<String>,
) -> Result<()> {
    let attempt_ref = crate::codec::canonical_hash(values[0])?;
    let pre_ref = crate::codec::canonical_hash(values[1])?;
    let post_ref = crate::codec::canonical_hash(values[2])?;
    push_if(
        diagnostics,
        receipt.child_refs.as_slice() != std::slice::from_ref(&attempt_ref)
            || receipt.pre_fault_refs.as_slice() != std::slice::from_ref(&pre_ref)
            || receipt.injection_refs.as_slice() != std::slice::from_ref(&pre_ref)
            || receipt.post_fault_refs.as_slice() != std::slice::from_ref(&post_ref),
        "vm-fault-observed-denial-artifact-ref-mismatch",
    )
}

fn has_binding_mismatch(bundle: &DenialBundle<'_>) -> bool {
    bundle.pre.phase != "pre"
        || bundle.post.phase != "post"
        || bundle.pre.target_node != bundle.descriptor.target_node
        || bundle.post.target_node != bundle.descriptor.target_node
        || !bundle.topology.nodes.contains(&bundle.descriptor.target_node)
        || bundle.topology.package_ref != format!("store:{}", bundle.topology.package_path)
        || bundle.pre.package_path != bundle.topology.package_path
        || bundle.post.package_path != bundle.topology.package_path
        || bundle.attempt.executable_path != format!("{}/bin/molten", bundle.topology.package_path)
        || bundle.pre.executable_ref != bundle.post.executable_ref
        || bundle.attempt.executable_ref != bundle.pre.executable_ref
        || bundle.pre.startup_ref != bundle.post.startup_ref
        || bundle.attempt.startup_ref != bundle.pre.startup_ref
        || bundle.pre.config_ref != bundle.post.config_ref
        || bundle.attempt.config_ref != bundle.pre.config_ref
        || bundle.pre.binding_ref != bundle.post.binding_ref
        || bundle.attempt.binding_ref != bundle.pre.binding_ref
        || bundle.pre.state_root != bundle.post.state_root
        || bundle.attempt.state_root != bundle.pre.state_root
        || bundle.pre.target != "health-receipt.preserves"
        || bundle.post.target != bundle.pre.target
        || bundle.attempt.target != bundle.pre.target
}

fn has_permission_mismatch(bundle: &DenialBundle<'_>) -> bool {
    const DAC_OVERRIDE: u64 = 1 << 1;
    const DAC_READ_SEARCH: u64 = 1 << 2;
    let (attempt, pre, post) = (bundle.attempt, bundle.pre, bundle.post);
    attempt.errno != 13
        || attempt.uid == 0
        || attempt.groups.len() > MAX_VM_EFFECTIVE_GROUPS
        || attempt.cap_eff & (DAC_OVERRIDE | DAC_READ_SEARCH) != 0
        || pre.root_uid != attempt.uid
        || pre.root_gid != attempt.gid
        || pre.root_mode & 0o222 != 0
        || pre.root_mode != post.root_mode
        || pre.root_uid != post.root_uid
        || pre.root_gid != post.root_gid
}
