//! Explicit isolated-fixture effects; never linked by normal actor selection.

pub(crate) struct Effects {
    pub scenario: super::fixture::Scenario,
    assertions: std::cell::RefCell<Vec<Vec<u8>>>,
}
impl Effects {
    pub fn new(scenario: super::fixture::Scenario) -> Self {
        Self {
            scenario,
            assertions: std::cell::RefCell::new(Vec::new()),
        }
    }
    pub fn response() -> Result<Vec<u8>, String> {
        molten_preserves_shell::canonical_bytes(&molten_preserves_shell::record(
            "spacewasm-fixture-accepted-v1",
            Vec::new(),
        ))
        .map_err(|e| e.to_string())
    }
}
impl super::authority::EffectPort for Effects {
    fn perform(&self, name: &str, bytes: &[u8]) -> Result<super::host::Reply, super::continuation::Failure> {
        if !matches!(name, "assert" | "send") {
            return Err(super::continuation::Failure::Denied("unknown-fixture-effect".into()));
        }
        if let super::fixture::Scenario::HostTrap { reason } = &self.scenario {
            return Err(super::continuation::Failure::Trap(reason.clone()));
        }
        let response = Self::response().map_err(super::continuation::Failure::Harness)?;
        let mut entries = self.assertions.borrow_mut();
        if entries.len() >= 64 {
            return Err(super::continuation::Failure::Denied("fixture-effect-count".into()));
        }
        entries
            .try_reserve(1)
            .map_err(|_| super::continuation::Failure::Allocation("fixture-effect-log".into()))?;
        let mut request = Vec::new();
        request
            .try_reserve_exact(bytes.len())
            .map_err(|_| super::continuation::Failure::Allocation("fixture-effect-bytes".into()))?;
        request.extend_from_slice(bytes);
        entries.push(request);
        if let super::fixture::Scenario::HostUncertain { reason } = &self.scenario {
            return Err(super::continuation::Failure::Uncertain(reason.clone()));
        }
        debug_assert!(matches!(name, "assert" | "send"));
        debug_assert!(entries.len() <= 64);
        Ok(super::host::Reply {
            bytes: response,
            pause: self.scenario == super::fixture::Scenario::HostPause,
        })
    }
}

#[cfg(test)]
mod tests {

    #[test]
    fn uncertainty_reports_failure_after_committing_exact_assertion() {
        let effects = super::Effects::new(super::super::fixture::Scenario::HostUncertain {
            reason: "after-commit".into(),
        });
        let request = molten_preserves_shell::canonical_bytes(&molten_preserves_shell::string("assertion")).unwrap();
        let result = super::super::authority::EffectPort::perform(&effects, "assert", &request);
        assert!(
            matches!(result, Err(super::super::continuation::Failure::Uncertain(reason)) if reason == "after-commit")
        );
        assert_eq!(*effects.assertions.borrow(), vec![request]);
    }

    #[test]
    fn host_trap_and_denied_effect_do_not_commit() {
        let effects = super::Effects::new(super::super::fixture::Scenario::HostTrap {
            reason: "before-commit".into(),
        });
        assert!(matches!(super::super::authority::EffectPort::perform(&effects, "assert", b"request"),
            Err(super::super::continuation::Failure::Trap(reason)) if reason == "before-commit"));
        assert!(effects.assertions.borrow().is_empty());
        assert!(matches!(
            super::super::authority::EffectPort::perform(&effects, "ambient", b"request"),
            Err(super::super::continuation::Failure::Denied(_))
        ));
        assert!(effects.assertions.borrow().is_empty());
    }
}
