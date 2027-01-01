//! Runtime admission bound to the canonical runtime value: the capability and deny-rule policy of
//! `molten_runtime_admission_core::ingress`, with runtime steps projected into requests.

pub use molten_runtime_admission_core::ingress::GateAction;
pub use molten_runtime_admission_core::ingress::GateDecision;

use crate::datum::*;
use crate::journal::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

pub type GatePolicy = molten_runtime_admission_core::ingress::GatePolicy<RuntimeValue>;
pub type CapabilityContext = molten_runtime_admission_core::ingress::CapabilityContext<RuntimeValue>;
pub type CapabilityGrant = molten_runtime_admission_core::ingress::CapabilityGrant<RuntimeValue>;
pub type CapabilityAuthorization = molten_runtime_admission_core::ingress::CapabilityAuthorization<RuntimeValue>;
pub type DenyRule = molten_runtime_admission_core::ingress::DenyRule<RuntimeValue>;
pub type GateRequest = molten_runtime_admission_core::ingress::GateRequest<RuntimeValue>;

fn request(actor: &str, action: GateAction, value: Option<&RuntimeValue>) -> GateRequest {
    GateRequest {
        actor: actor.to_string(),
        action,
        target: None,
        value: value.cloned(),
        upper: None,
    }
}

impl molten_runtime_admission_core::ingress::AdmissionStep<RuntimeValue> for RuntimeStep {
    fn admission_request(&self) -> GateRequest {
        match self {
            RuntimeStep::Send { from, to, body } => GateRequest {
                target: Some(to.clone()),
                ..request(from, GateAction::Send, Some(body))
            },
            RuntimeStep::Observe { actor, pattern } => request(actor, GateAction::Observe, Some(pattern)),
            RuntimeStep::Assert { actor, value } => request(actor, GateAction::Assert, Some(value)),
            RuntimeStep::Retract { actor, value } => request(actor, GateAction::Retract, Some(value)),
            RuntimeStep::Clock { actor } => request(actor, GateAction::Clock, None),
            RuntimeStep::Random { actor, upper } => GateRequest {
                upper: Some(*upper),
                ..request(actor, GateAction::Random, None)
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shape_valid_pattern_evidence_does_not_grant_authority() {
        // r[verify molten.preserves_boundary_codegen.no_schema_authority]
        let value = RuntimeValue::string("service.privileged");
        let pattern = crate::predicates::RuntimePattern::exact(value.clone());
        pattern.validate().expect("shape-valid pattern");
        let request = super::GateRequest::from_step(&RuntimeStep::Assert {
            actor: "producer".into(),
            value,
        });
        let policy = super::GatePolicy::allow_all();
        let empty_capabilities = super::CapabilityContext::from_grants(Vec::new());

        let decision = policy.decide_with_capabilities(&empty_capabilities, &request);

        assert!(matches!(decision, super::GateDecision::Deny { .. }));
        assert_eq!(decision.reason(), "missing capability grant");
    }

    #[test]
    fn runtime_steps_project_their_canonical_value_and_bounds() {
        let body = RuntimeValue::string("hello");
        let send = super::GateRequest::from_step(&RuntimeStep::Send {
            from: "a".into(),
            to: "b".into(),
            body: body.clone(),
        });
        assert_eq!(send.action, super::GateAction::Send);
        assert_eq!(send.target.as_deref(), Some("b"));
        assert_eq!(send.value, Some(body));
        let random = super::GateRequest::from_step(&RuntimeStep::Random {
            actor: "a".into(),
            upper: 6,
        });
        assert_eq!((random.action, random.value, random.upper), (super::GateAction::Random, None, Some(6)));
    }

    #[test]
    fn default_runtime_capability_context_denies_and_an_explicit_grant_admits() {
        // r[verify molten.runtime_spine.capability_context_deny_by_default]
        let value = RuntimeValue::string("service.ready");
        let request = super::GateRequest::from_step(&RuntimeStep::Assert {
            actor: "producer".into(),
            value: value.clone(),
        });
        let policy = super::GatePolicy::allow_all();
        let denied = policy.decide_with_capabilities(&super::CapabilityContext::default(), &request);
        assert_eq!(denied.reason(), "missing capability grant");
        let explicit = super::CapabilityContext::from_grants(vec![super::CapabilityGrant {
            actor: Some("producer".to_string()),
            action: Some(super::GateAction::Assert),
            target: None,
            value: Some(value),
        }]);
        assert!(policy.decide_with_capabilities(&explicit, &request).is_allowed());
    }
}
