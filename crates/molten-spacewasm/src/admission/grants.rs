use super::*;

pub(crate) struct AuthorityRefSpec<'a> {
    pub(crate) issuer: &'a str,
    pub(crate) holder: &'a str,
    pub(crate) policy_json: &'a str,
    pub(crate) resource: &'a str,
}

/// The authority identity a scheduler binds into `authority_ref`: trusted issuer, expected holder,
/// the exact Basalt policy text and the actor resource. Only the isolated fixture issues SpaceWasm
/// authority today, so the identity carries its non-production marker.
pub(crate) fn authority_ref(spec: AuthorityRefSpec<'_>) -> Result<String, String> {
    molten_preserves_shell::canonical_hash(&molten_preserves_shell::record(
        "spacewasm-isolated-fixture-authority-v1",
        vec![
            molten_preserves_shell::string(spec.issuer),
            molten_preserves_shell::string(spec.holder),
            molten_preserves_shell::string(spec.policy_json),
            molten_preserves_shell::string(spec.resource),
            molten_preserves_shell::string("not-production-authority"),
        ],
    ))
    .map_err(|error| error.to_string())
}

pub struct Current<'a> {
    pub actor: &'a str,
    pub generation: u64,
    pub authority_ref: &'a str,
    pub resource_ref: &'a str,
    pub expected_issuer: &'a str,
    pub expected_holder: &'a str,
}

pub struct Credential<'a> {
    pub hostcall: &'a str,
    pub token: &'a str,
    pub policy_json: &'a str,
}

const MAX_ALLOWED_HOSTCALLS: usize = 2;

/// Verifies live tokens and local policy; submitted receipt refs cannot mint grants.
pub fn verify_authority<'a>(
    current: Current<'a>,
    credentials: &[Credential<'_>],
    services: &basalt::ucan_enforcement::UcanEnforcementBoundaries<'_>,
) -> Result<Authority<'a>, String> {
    if credentials.len() > MAX_ALLOWED_HOSTCALLS || !is_ref(current.authority_ref) || !is_ref(current.resource_ref) {
        return Err("invalid current authority envelope".into());
    }
    if !is_nominal_actor(current.actor) {
        return Err("SpaceWasm actor must be one nominal resource segment".into());
    }
    let resource = format!("molten://spacewasm/{}/{}", current.actor, current.generation);
    let mut allowed_hostcalls = Vec::new();
    for credential in credentials {
        if !matches!(credential.hostcall, "assert" | "send")
            || credential.token.len() > 65536
            || credential.policy_json.len() > 65536
        {
            return Err("invalid bounded hostcall credential".into());
        }
        // r[impl molten.runtime_spine.admission_and_capability_hardening]
        if authority_ref(AuthorityRefSpec {
            issuer: current.expected_issuer,
            holder: current.expected_holder,
            policy_json: credential.policy_json,
            resource: &resource,
        })? != current.authority_ref
        {
            return Err("credential policy is not the policy bound into the current authority".into());
        }
        let verified = basalt::ucan::verify_compact_token_str_with_resolvers_and_revocations(
            credential.token,
            services.verification_time,
            services.key_resolver,
            services.proof_store,
            services.revocations,
            services.verification_limits,
        )
        .map_err(|_| "invalid UCAN")?;
        if verified.issuer().as_str() != current.expected_issuer
            || verified.audience().as_str() != current.expected_holder
        {
            return Err("UCAN issuer or holder differs from trusted scheduler context".into());
        }
        let matched = match verified.authorize_with_policies(&resource, credential.hostcall, services.caveat_policies) {
            basalt::ucan::AuthorizationDecision::Allowed { matched_capability } => matched_capability,
            basalt::ucan::AuthorizationDecision::Denied { .. } => return Err("UCAN hostcall denied".into()),
        };
        let policy = basalt::parse_policy_json(credential.policy_json).map_err(|_| "invalid Basalt policy")?;
        let request = basalt::EnforcementRequest::new(crate::profile::ID, &resource, credential.hostcall)
            .with_capabilities(vec![basalt::CapabilityGrant::new(
                matched.resource.clone(),
                matched.ability.clone(),
            )]);
        if !basalt::enforce(&policy, &request).map_err(|_| "Basalt evaluation failed")?.is_allowed() {
            return Err("Basalt hostcall denied".into());
        }
        if allowed_hostcalls.len() >= MAX_ALLOWED_HOSTCALLS {
            return Err("allowed hostcall set exceeded bound".into());
        }
        allowed_hostcalls.push(credential.hostcall.into());
    }
    allowed_hostcalls.sort();
    allowed_hostcalls.dedup();
    debug_assert!(allowed_hostcalls.len() <= MAX_ALLOWED_HOSTCALLS);
    debug_assert!(is_nominal_actor(current.actor));
    Ok(Authority {
        actor: current.actor,
        generation: current.generation,
        authority_ref: current.authority_ref,
        resource_ref: current.resource_ref,
        allowed_hostcalls,
    })
}
