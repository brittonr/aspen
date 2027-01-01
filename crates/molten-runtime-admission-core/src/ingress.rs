//! Runtime capability and deny-rule admission.
//!
//! The policy is generic over the runtime value `V` it matches by equality; the `molten` shell
//! instantiates it with its canonical Preserves `RuntimeValue` and projects runtime steps into
//! requests through [`AdmissionStep`]. Capability possession is checked before deny rules, and a
//! shape-valid value never grants authority by itself.

use alloc::string::ToString;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GatePolicy<V> {
    deny_rules: alloc::vec::Vec<DenyRule<V>>,
}

impl<V> GatePolicy<V> {
    pub fn allow_all() -> Self {
        Self {
            deny_rules: alloc::vec::Vec::new(),
        }
    }

    pub fn deny_rules(&self) -> &[DenyRule<V>] {
        &self.deny_rules
    }

    pub fn from_deny_rules(deny_rules: alloc::vec::Vec<DenyRule<V>>) -> Self {
        Self { deny_rules }
    }
}

impl<V: PartialEq + Clone> GatePolicy<V> {
    // r[impl molten.preserves_boundary_codegen.no_schema_authority]
    pub fn decide_with_capabilities(
        &self,
        capabilities: &CapabilityContext<V>,
        request: &GateRequest<V>,
    ) -> GateDecision {
        let authorization = capabilities.authorize(request);
        if !authorization.authorized {
            return GateDecision::Deny {
                reason: "missing capability grant".to_string(),
            };
        }
        self.decide(request)
    }

    pub fn decide(&self, request: &GateRequest<V>) -> GateDecision {
        for rule in &self.deny_rules {
            if rule.matches(request) {
                return GateDecision::Deny {
                    reason: rule.reason.clone(),
                };
            }
        }
        GateDecision::Allow {
            reason: "default-allow".to_string(),
        }
    }
}

impl<V> Default for GatePolicy<V> {
    fn default() -> Self {
        Self::allow_all()
    }
}

/// Capability grants an actor holds. A context grants nothing unless built from explicit grants;
/// granting every request requires the named [`CapabilityContext::allow_all`] constructor.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CapabilityContext<V> {
    grants: alloc::vec::Vec<CapabilityGrant<V>>,
}

impl<V> CapabilityContext<V> {
    pub fn allow_all() -> Self {
        Self {
            grants: GateAction::all()
                .iter()
                .cloned()
                .map(|action| CapabilityGrant {
                    actor: None,
                    action: Some(action),
                    target: None,
                    value: None,
                })
                .collect(),
        }
    }

    pub fn from_grants(grants: alloc::vec::Vec<CapabilityGrant<V>>) -> Self {
        Self { grants }
    }

    pub fn grants(&self) -> &[CapabilityGrant<V>] {
        &self.grants
    }
}

impl<V: PartialEq + Clone> CapabilityContext<V> {
    pub fn authorize(&self, request: &GateRequest<V>) -> CapabilityAuthorization<V> {
        for grant in &self.grants {
            if grant.matches(request) {
                return CapabilityAuthorization {
                    authorized: true,
                    grant: Some(grant.clone()),
                };
            }
        }
        CapabilityAuthorization {
            authorized: false,
            grant: None,
        }
    }
}

/// The default context is deny-by-default: it holds no grants and authorizes nothing.
// r[impl molten.runtime_spine.capability_context_deny_by_default]
impl<V> Default for CapabilityContext<V> {
    fn default() -> Self {
        Self::from_grants(alloc::vec::Vec::new())
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CapabilityGrant<V> {
    pub actor: Option<alloc::string::String>,
    pub action: Option<GateAction>,
    pub target: Option<alloc::string::String>,
    pub value: Option<V>,
}

struct RequestFilter<'a, V> {
    actor: Option<&'a str>,
    action: Option<&'a GateAction>,
    target: Option<&'a str>,
    value: Option<&'a V>,
}

impl<V: PartialEq> RequestFilter<'_, V> {
    fn matches(&self, request: &GateRequest<V>) -> bool {
        self.actor.is_none_or(|actor| actor == request.actor.as_str())
            && self.action.is_none_or(|action| action == &request.action)
            && self.target.is_none_or(|target| request.target.as_deref() == Some(target))
            && self.value.is_none_or(|value| request.value.as_ref() == Some(value))
    }
}

impl<V: PartialEq> CapabilityGrant<V> {
    pub fn matches(&self, request: &GateRequest<V>) -> bool {
        RequestFilter {
            actor: self.actor.as_deref(),
            action: self.action.as_ref(),
            target: self.target.as_deref(),
            value: self.value.as_ref(),
        }
        .matches(request)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CapabilityAuthorization<V> {
    pub authorized: bool,
    pub grant: Option<CapabilityGrant<V>>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DenyRule<V> {
    pub actor: Option<alloc::string::String>,
    pub action: Option<GateAction>,
    pub target: Option<alloc::string::String>,
    pub value: Option<V>,
    pub reason: alloc::string::String,
}

impl<V: PartialEq> DenyRule<V> {
    pub fn matches(&self, request: &GateRequest<V>) -> bool {
        let Self {
            actor,
            action,
            target,
            value,
            reason: _,
        } = self;
        RequestFilter {
            actor: actor.as_deref(),
            action: action.as_ref(),
            target: target.as_deref(),
            value: value.as_ref(),
        }
        .matches(request)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GateRequest<V> {
    pub actor: alloc::string::String,
    pub action: GateAction,
    pub target: Option<alloc::string::String>,
    pub value: Option<V>,
    pub upper: Option<u64>,
}

/// Projection of one runtime step into the request admission evaluates.
pub trait AdmissionStep<V> {
    fn admission_request(&self) -> GateRequest<V>;
}

impl<V> GateRequest<V> {
    pub fn from_step<S: AdmissionStep<V> + ?Sized>(step: &S) -> Self {
        step.admission_request()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum GateAction {
    Send,
    Observe,
    Assert,
    Retract,
    Clock,
    Random,
}

impl GateAction {
    pub fn all() -> &'static [GateAction] {
        &[
            GateAction::Send,
            GateAction::Observe,
            GateAction::Assert,
            GateAction::Retract,
            GateAction::Clock,
            GateAction::Random,
        ]
    }

    pub fn as_str(&self) -> &'static str {
        match self {
            GateAction::Send => "send",
            GateAction::Observe => "observe",
            GateAction::Assert => "assert",
            GateAction::Retract => "retract",
            GateAction::Clock => "clock",
            GateAction::Random => "random",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum GateDecision {
    Allow { reason: alloc::string::String },
    Deny { reason: alloc::string::String },
}

impl GateDecision {
    pub fn is_allowed(&self) -> bool {
        matches!(self, GateDecision::Allow { .. })
    }

    pub fn status(&self) -> &'static str {
        match self {
            GateDecision::Allow { .. } => "allow",
            GateDecision::Deny { .. } => "deny",
        }
    }

    pub fn reason(&self) -> &str {
        match self {
            GateDecision::Allow { reason } | GateDecision::Deny { reason } => reason,
        }
    }
}

#[cfg(test)]
mod tests;
