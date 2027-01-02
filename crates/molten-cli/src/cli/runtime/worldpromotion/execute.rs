pub(super) fn promote(
    state_root: &std::path::Path,
    request_path: &std::path::Path,
    authority_path: &std::path::Path,
    closure_path: &std::path::Path,
    trusted_signer: &str,
) -> molten::failures::Result<()> {
    let request = super::read_request(request_path)?;
    let branch_id = request.branch_id.as_str().to_string();
    let mut current = molten::world_promotion::read_observed_state(molten::world_promotion::ObservedStateInput {
        state_root,
        authority_path,
        closure_path,
        trusted_signer,
        branch_id: &branch_id,
        observed_unix_seconds: super::observed_unix_seconds()?,
    })?;
    let mut request = request;
    let grant = &current.grant;
    if request.authority.authority_ref != grant.authority_ref || request.authority.policy_ref != grant.policy_ref {
        return Err(molten::failures::Failure::invalid_harness(
            "promotion request authority does not match the signed authority grant",
        ));
    }
    request.authority.authority_ref = grant.authority_ref.clone();
    request.authority.policy_ref = grant.policy_ref.clone();
    request.authority.observed_generation = grant.generation;
    request.authority.admitted = grant.admitted;
    request.policy_ref = grant.policy_ref.clone();
    request.intent_closure_complete = current.closure.complete;
    let mut store = super::open_store(state_root)?;
    let mut receipts = molten::world_promotion::LocalRolloutReceiptLog::open(state_root)?;
    let outcome = molten::world_promotion::execute_rollout(&request, molten::world_promotion::RolloutPorts {
        current: &mut current,
        transaction: &mut store,
        receipts: &mut receipts,
    })?;
    debug_assert_eq!(
        request.authority.authority_ref, current.grant.authority_ref,
        "promoted authority must match grant"
    );
    debug_assert_eq!(request.policy_ref, current.grant.policy_ref, "promoted policy_ref must match grant");
    println!("plan_ref={}", outcome.plan.plan_ref);
    println!("replayed={}", outcome.replayed);
    println!("persistence={:?}", outcome.persistence);
    println!("external_effects_completed=false");
    Ok(())
}
