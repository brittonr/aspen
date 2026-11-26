//! Runtime admission bound to the canonical runtime value: the capability and deny-rule policy of
//! `molten_runtime_admission_core::ingress`, with runtime steps projected into requests.

pub use molten_runtime_admission_core::ingress::AdmissionAction;
pub use molten_runtime_admission_core::ingress::AdmissionDecision;

use crate::turn::RuntimeStep;
use crate::value::RuntimeValue;

pub type AdmissionPolicy = molten_runtime_admission_core::ingress::AdmissionPolicy<RuntimeValue>;
pub type CapabilityContext = molten_runtime_admission_core::ingress::CapabilityContext<RuntimeValue>;
pub type CapabilityGrant = molten_runtime_admission_core::ingress::CapabilityGrant<RuntimeValue>;
pub type CapabilityAuthorization = molten_runtime_admission_core::ingress::CapabilityAuthorization<RuntimeValue>;
pub type AdmissionDenyRule = molten_runtime_admission_core::ingress::AdmissionDenyRule<RuntimeValue>;
pub type AdmissionRequest = molten_runtime_admission_core::ingress::AdmissionRequest<RuntimeValue>;

fn request(actor: &str, action: AdmissionAction, value: Option<&RuntimeValue>) -> AdmissionRequest {
    AdmissionRequest {
        actor: actor.to_string(),
        action,
        target: None,
        value: value.cloned(),
        upper: None,
    }
}

impl molten_runtime_admission_core::ingress::AdmissionStep<RuntimeValue> for RuntimeStep {
    fn admission_request(&self) -> AdmissionRequest {
        match self {
            RuntimeStep::Send { from, to, body } => AdmissionRequest {
                target: Some(to.clone()),
                ..request(from, AdmissionAction::Send, Some(body))
            },
            RuntimeStep::Observe { actor, pattern } => request(actor, AdmissionAction::Observe, Some(pattern)),
            RuntimeStep::Assert { actor, value } => request(actor, AdmissionAction::Assert, Some(value)),
            RuntimeStep::Retract { actor, value } => request(actor, AdmissionAction::Retract, Some(value)),
            RuntimeStep::Clock { actor } => request(actor, AdmissionAction::Clock, None),
            RuntimeStep::Random { actor, upper } => AdmissionRequest {
                upper: Some(*upper),
                ..request(actor, AdmissionAction::Random, None)
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::turn::RuntimeStep;
    use crate::value::RuntimeValue;

    #[test]
    fn shape_valid_pattern_evidence_does_not_grant_authority() {
        // r[verify molten.preserves_boundary_codegen.no_schema_authority]
        let value = RuntimeValue::string("service.privileged");
        let pattern = crate::predicates::RuntimePattern::exact(value.clone());
        pattern.validate().expect("shape-valid pattern");
        let request = super::AdmissionRequest::from_step(&RuntimeStep::Assert {
            actor: "producer".into(),
            value,
        });
        let policy = super::AdmissionPolicy::allow_all();
        let empty_capabilities = super::CapabilityContext::from_grants(Vec::new());

        let decision = policy.decide_with_capabilities(&empty_capabilities, &request);

        assert!(matches!(decision, super::AdmissionDecision::Deny { .. }));
        assert_eq!(decision.reason(), "missing capability grant");
    }

    #[test]
    fn runtime_steps_project_their_canonical_value_and_bounds() {
        let body = RuntimeValue::string("hello");
        let send = super::AdmissionRequest::from_step(&RuntimeStep::Send {
            from: "a".into(),
            to: "b".into(),
            body: body.clone(),
        });
        assert_eq!(send.action, super::AdmissionAction::Send);
        assert_eq!(send.target.as_deref(), Some("b"));
        assert_eq!(send.value, Some(body));
        let random = super::AdmissionRequest::from_step(&RuntimeStep::Random {
            actor: "a".into(),
            upper: 6,
        });
        assert_eq!((random.action, random.value, random.upper), (super::AdmissionAction::Random, None, Some(6)));
    }

    #[test]
    fn default_runtime_capability_context_denies_and_an_explicit_grant_admits() {
        // r[verify molten.runtime_spine.capability_context_deny_by_default]
        let value = RuntimeValue::string("service.ready");
        let request = super::AdmissionRequest::from_step(&RuntimeStep::Assert {
            actor: "producer".into(),
            value: value.clone(),
        });
        let policy = super::AdmissionPolicy::allow_all();
        let denied = policy.decide_with_capabilities(&super::CapabilityContext::default(), &request);
        assert_eq!(denied.reason(), "missing capability grant");
        let explicit = super::CapabilityContext::from_grants(vec![super::CapabilityGrant {
            actor: Some("producer".to_string()),
            action: Some(super::AdmissionAction::Assert),
            target: None,
            value: Some(value),
        }]);
        assert!(policy.decide_with_capabilities(&explicit, &request).is_allowed());
    }
}
