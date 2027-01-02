use super::super::*;

pub fn parse_mutation(value: &preserves::IOValue) -> crate::failures::Result<Mutation> {
    if value.collect_simple_record("scope-create-v1", Some(1)).is_some() {
        return Ok(Mutation::Create(parse_space(
            &super::super::codec::decode::fields(value, "scope-create-v1", 1)?[0],
        )?));
    }
    if value.collect_simple_record("scope-bind-v1", Some(1)).is_some() {
        return Ok(Mutation::Bind(parse_binding(&super::super::codec::decode::fields(value, "scope-bind-v1", 1)?[0])?));
    }
    if value.collect_simple_record("scope-put-member-v1", Some(2)).is_some() {
        let f = super::super::codec::decode::fields(value, "scope-put-member-v1", 2)?;
        return Ok(Mutation::PutMember {
            scope: parse_ref(&f[0])?,
            member: parse_membership(&f[1])?,
        });
    }
    for (label, is_expiry) in [("scope-remove-member-v1", false), ("scope-expire-member-v1", true)] {
        if value.collect_simple_record(label, Some(2)).is_some() {
            let f = super::super::codec::decode::fields(value, label, 2)?;
            let scope = parse_ref(&f[0])?;
            let subject =
                SubjectRef::new(super::super::codec::decode::string(&f[1])?).map_err(|_| denied(Denial::Domain))?;
            return Ok(if is_expiry {
                Mutation::ExpireMember { scope, subject }
            } else {
                Mutation::RemoveMember { scope, subject }
            });
        }
    }
    let f = super::super::codec::decode::fields(value, "scope-move-v1", 3)?;
    debug_assert_eq!(f.len(), 3);
    let mutation = Mutation::Move {
        resource: molten_core::nominal::ResourceRef::new(super::super::codec::decode::string(&f[0])?)
            .map_err(|_| denied(Denial::Domain))?,
        target: parse_ref(&f[1])?,
        replacement: BindingRef::new(super::super::codec::decode::string(&f[2])?)
            .map_err(|_| denied(Denial::Domain))?,
    };
    debug_assert!(matches!(mutation, Mutation::Move { .. }));
    Ok(mutation)
}
fn parse_ref(value: &preserves::IOValue) -> crate::failures::Result<ScopeRef> {
    ScopeRef::new(super::super::codec::decode::string(value)?).map_err(|_| denied(Denial::Domain))
}

pub fn parse_mutation_request(value: &preserves::IOValue) -> crate::failures::Result<MutationRequest> {
    let f = super::super::codec::decode::fields(value, "scope-mutation-request-v1", 5)?;
    let reference = RequestRef::new(crate::codec::canonical_hash(value)?).map_err(|_| denied(Denial::Domain))?;
    Ok(MutationRequest {
        reference,
        operation: molten_core::nominal::OperationRef::new(super::super::codec::decode::string(&f[0])?)
            .map_err(|_| denied(Denial::Domain))?,
        before: StateRef::new(super::super::codec::decode::string(&f[1])?).map_err(|_| denied(Denial::Domain))?,
        actor: SubjectRef::new(super::super::codec::decode::string(&f[2])?).map_err(|_| denied(Denial::Domain))?,
        currentness: parse_currentness(&f[3])?,
        mutation: parse_mutation(&f[4])?,
    })
}

pub fn parse_decision(value: &preserves::IOValue) -> crate::failures::Result<AuthorityDecision> {
    let f = super::super::codec::decode::fields(value, "scope-authority-decision-v1", 9)?;
    let is_allowed = match super::super::codec::decode::string(&f[8])?.as_str() {
        "allowed" => true,
        "denied" => false,
        _ => return Err(denied(Denial::Domain)),
    };
    debug_assert_eq!(f.len(), 9);
    let decision = AuthorityDecision {
        request: RequestRef::new(super::super::codec::decode::string(&f[0])?).map_err(|_| denied(Denial::Domain))?,
        subject: SubjectRef::new(super::super::codec::decode::string(&f[1])?).map_err(|_| denied(Denial::Domain))?,
        policy: molten_core::nominal::PolicyRef::new(super::super::codec::decode::string(&f[2])?)
            .map_err(|_| denied(Denial::Domain))?,
        ability: parse_ability(&f[3])?,
        basalt: DecisionRef::new(super::super::codec::decode::string(&f[4])?).map_err(|_| denied(Denial::Domain))?,
        ucan: DecisionRef::new(super::super::codec::decode::string(&f[5])?).map_err(|_| denied(Denial::Domain))?,
        consent: super::super::codec::decode::option(&f[6])?
            .map(DecisionRef::new)
            .transpose()
            .map_err(|_| denied(Denial::Domain))?,
        currentness: parse_currentness(&f[7])?,
        is_allowed,
    };
    debug_assert_eq!(decision.is_allowed, is_allowed);
    Ok(decision)
}

pub(crate) fn proposal_value(request: &MutationRequest, decisions: &[AuthorityDecision]) -> preserves::IOValue {
    crate::codec::record("collaboration-command-v1", vec![
        mutation_request_value(request),
        crate::codec::sequence(decisions.iter().map(decision_value).collect()),
    ])
}

/// Produces an untrusted mutation intent with no authority decisions. Only fresh
/// admitted authority acquisition may turn it into a proposed command.
pub fn intent_value(request: &MutationRequest) -> preserves::IOValue {
    proposal_value(request, &[])
}
pub(crate) fn parse_proposal(
    value: &preserves::IOValue,
) -> crate::failures::Result<(MutationRequest, Vec<AuthorityDecision>)> {
    let f = super::super::codec::decode::fields(value, "collaboration-command-v1", 2)?;
    let decisions = super::super::codec::decode::items(&f[1], 6)?
        .iter()
        .map(parse_decision)
        .collect::<crate::failures::Result<Vec<_>>>()?;
    Ok((parse_mutation_request(&f[0])?, decisions))
}
