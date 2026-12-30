#[test]
// r[verify molten.spacewasm_core.admission]
fn never_falls_back_when_profile_absent() {
    let current = super::Authority {
        actor: "actor",
        generation: 1,
        authority_ref: "",
        resource_ref: "",
        allowed_hostcalls: Vec::new(),
    };
    let result = super::admit(super::Request {
        engine: "wasmtime",
        profile: None,
        bytes: &[],
        artifact_ref: "",
        actor: "actor",
        generation: 1,
        authority_ref: "",
        resource_ref: "",
        current,
        evidence: None,
    });
    assert_eq!(result, Err(vec![super::Blocker::EngineMismatch, super::Blocker::ProfileAbsent]));
}

#[test]
// r[verify molten.spacewasm_core.admission]
// r[verify molten.spacewasm_core.functional_core]
fn aggregates_currentness_and_missing_external_evidence_deterministically() {
    let profile = super::super::profile::Profile::default();
    let evaluate = || {
        let current = super::Authority {
            actor: "actor",
            generation: 2,
            authority_ref: "",
            resource_ref: "",
            allowed_hostcalls: Vec::new(),
        };
        super::admit(super::Request {
            engine: super::super::profile::ID,
            profile: Some(&profile),
            bytes: &[],
            artifact_ref: "",
            actor: "actor",
            generation: 1,
            authority_ref: "",
            resource_ref: "",
            current,
            evidence: None,
        })
    };
    let first = evaluate();
    assert_eq!(first, evaluate());
    let blockers = first.expect_err("must deny");
    assert!(blockers.contains(&super::Blocker::StaleAuthority));
    assert!(blockers.contains(&super::Blocker::StaleResources));
    assert!(blockers.contains(&super::Blocker::MissingEvidence));
}
