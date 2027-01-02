//! Exact-subject execution of fixed qualification scenarios.
//! The harness scenarios run the deterministic simulation harness; product
//! scenarios run the actual runtime path of one reviewed product capability.
//! A native process identity never promotes evidence beyond its declared
//! environment (simulation, same-process or distinct-process on one host).

#[cfg(test)]
pub(crate) mod matrix;
mod model;
mod products;
mod source;
#[cfg(test)]
mod tests;

mod model_exports {
    pub use super::model::CAPABILITIES;
    pub use super::model::Definition;
    pub use super::model::Environment;
    pub use super::model::NativeProducer;
    pub use super::model::ObservedReadback;
    pub use super::model::ObservedSubject;
    pub use super::model::Produced;
    pub use super::model::Scenario;
    pub use super::model::Subject;
    pub use super::model::Validated;
    pub use super::model::adapter_ref;
}
mod runtime_exports {
    pub use super::products::Launcher;
    pub use super::products::Programs;
    pub use super::source::ReadbackFeed;
    pub use super::source::readback;
}
use preserves::ValueImpl as _;

pub use self::model_exports::*;
pub use self::runtime_exports::*;

pub fn fixture(scenario: Scenario) -> crate::failures::Result<preserves::IOValue> {
    match scenario {
        Scenario::GrantedSend => {
            crate::codec::parse_text(include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/examples/two-actor.preserves")))
        }
        Scenario::DeniedSend => crate::codec::parse_text(include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/fixtures/capability-qualification/denied-send.preserves"
        ))),
        _ => Ok(products::plan(scenario)),
    }
}

/// Read-only native facts, after current-process signed-source admission.
pub fn observe_subject(root: &crate::node_state::DirectoryRoot) -> crate::failures::Result<ObservedSubject> {
    let current = source::current(root)?;
    Ok(ObservedSubject {
        subjects: current.source.observed_subjects,
        binding_ref: current.source.binding_ref,
        validation_ref: current.source.validation_ref,
    })
}

/// Independent re-execution of every fixed scenario by this admitted binary.
/// Successful identities come from this executing binary, not a wrapper.
pub fn observe_runs(root: &crate::node_state::DirectoryRoot) -> crate::failures::Result<ObservedReadback> {
    let admitted = source::current(root)?;
    let programs = Programs::current()?;
    let receipt_refs = Scenario::ALL
        .into_iter()
        .map(|scenario| observed_receipt(&admitted, scenario, &programs))
        .collect::<crate::failures::Result<std::collections::BTreeMap<_, _>>>()?;
    Ok(ObservedReadback {
        subjects: admitted.source.observed_subjects,
        binding_ref: admitted.source.binding_ref,
        validation_ref: admitted.source.validation_ref,
        receipt_refs,
    })
}

fn observed_receipt(
    admitted: &source::Current,
    scenario: Scenario,
    programs: &Programs,
) -> crate::failures::Result<(String, String)> {
    let suite = fixture(scenario)?;
    let (artifact, _) = execute(scenario, &suite, programs)?;
    let value = execution_value(
        admitted.source.subject_for(scenario)?,
        scenario,
        &admitted.source.binding_ref,
        ExecutionArtifacts {
            validation: admitted.validation_value.clone(),
            suite,
            artifact,
        },
    )?;
    Ok((scenario.id().to_string(), crate::codec::canonical_hash(&value)?))
}

// r[impl molten.testing.capability_qualification.exact_evidence]
// r[impl molten.testing.capability_context.request_binding]
// r[impl molten.testing.evidence_matrix_native_producers]
pub fn produce(root: &crate::node_state::DirectoryRoot, scenario: Scenario) -> crate::failures::Result<Produced> {
    // Authentication/measurement precedes execution; selected-output authoring is
    // deliberately insufficient to mint this current-process execution receipt.
    let admitted = source::current(root)?;
    let subject = admitted.source.subject_for(scenario)?.clone();
    let suite = fixture(scenario)?;
    let (artifact, decision) = execute(scenario, &suite, &Programs::current()?)?;
    let value = execution_value(&subject, scenario, &admitted.source.binding_ref, ExecutionArtifacts {
        validation: admitted.validation_value,
        suite,
        artifact,
    })?;
    Ok(Produced {
        receipt_ref: crate::codec::canonical_hash(&value)?,
        value,
        subject,
        decision,
    })
}

/// Entry for a distinct-process peer started by a product producer.
pub fn run_peer(role: &str, run_directory: &std::path::Path) -> crate::failures::Result<()> {
    products::peer::run(role, run_directory)
}

fn execute(
    scenario: Scenario,
    suite: &preserves::IOValue,
    programs: &Programs,
) -> crate::failures::Result<(preserves::IOValue, &'static str)> {
    if !scenario.is_harness() {
        return match products::execute(scenario, programs) {
            Ok(observation) => match products::verify_observation(scenario, &observation) {
                Ok(()) => Ok((observation, "pass")),
                Err(error) => Ok((crate::testbed::report_failure_value("validate", &error, &observation)?, "fail")),
            },
            Err(error) => Ok((crate::testbed::suite_failure_value("execute", &error, suite)?, "fail")),
        };
    }
    match crate::testbed::run_suite_value(suite) {
        Ok(run) => {
            if let Err(error) = crate::testbed::validate_report_value(&run.report_value) {
                return Ok((crate::testbed::report_failure_value("validate", &error, &run.report_value)?, "fail"));
            }
            if let Err(error) = crate::testbed::replay_report_value(&run.report_value) {
                return Ok((crate::testbed::report_failure_value("replay", &error, &run.report_value)?, "fail"));
            }
            debug_assert!(scenario.is_harness());
            debug_assert!(preserves::ValueImpl::is_record(&run.report_value));
            Ok((run.report_value, "pass"))
        }
        Err(error) => Ok((crate::testbed::suite_failure_value("execute", &error, suite)?, "fail")),
    }
}

struct ExecutionArtifacts {
    validation: preserves::IOValue,
    suite: preserves::IOValue,
    artifact: preserves::IOValue,
}

fn execution_value(
    subject: &Subject,
    scenario: Scenario,
    binding_ref: &str,
    artifacts: ExecutionArtifacts,
) -> crate::failures::Result<preserves::IOValue> {
    let subject = serde_json::to_string(subject).map_err(|_| invalid("cannot encode observed subject"))?;
    Ok(crate::codec::record("capability-runtime-execution-v1", vec![
        crate::codec::string(model::SCHEMA),
        crate::codec::string(subject),
        crate::codec::string(scenario.id()),
        crate::codec::string(binding_ref),
        artifacts.validation,
        artifacts.suite,
        artifacts.artifact,
    ]))
}

// r[impl molten.testing.capability_qualification.exact_evidence]
// r[impl molten.testing.evidence_matrix_native_producers]
pub fn validate(
    source: &ReadbackFeed,
    value: &preserves::IOValue,
    expected: &Subject,
) -> crate::failures::Result<Validated> {
    let fields = value
        .collect_simple_record("capability-runtime-execution-v1", Some(7))
        .ok_or_else(|| invalid("expected native capability runtime execution receipt"))?;
    if text(&fields[0])? != model::SCHEMA || text(&fields[3])? != source.binding_ref {
        return Err(invalid("runtime receipt schema/source binding mismatch"));
    }
    let scenario = Scenario::parse(&text(&fields[2])?)?;
    let definition = scenario.definition();
    let subject: Subject =
        serde_json::from_str(&text(&fields[1])?).map_err(|_| invalid("invalid native observed subject"))?;
    verify_subject(source, scenario, &subject, expected)?;
    let validation = fields[4].clone().into();
    if crate::codec::canonical_hash(&validation)? != source.validation_ref {
        return Err(invalid("runtime receipt lacks the matching actual startup source validation"));
    }
    let suite: preserves::IOValue = fields[5].clone().into();
    if crate::codec::canonical_hash(&suite)? != crate::codec::canonical_hash(&fixture(scenario)?)? {
        return Err(invalid("runtime receipt finite fixture mismatch"));
    }
    let artifact: preserves::IOValue = fields[6].clone().into();
    let decision = if crate::testbed::parse_failure(&artifact).is_ok() {
        "fail"
    } else {
        if scenario.is_harness() {
            let native = crate::testbed::validate_report_value(&artifact)?;
            if native.suite_ref != crate::codec::canonical_hash(&suite)? {
                return Err(invalid("native report executed another suite"));
            }
            crate::testbed::replay_report_value(&artifact)?;
        } else {
            products::verify_observation(scenario, &artifact)?;
        }
        if source.observed_receipts.get(scenario.id()) != Some(&crate::codec::canonical_hash(value)?) {
            return Err(invalid(
                "successful receipt differs from the admitted selected binary's actual runtime execution",
            ));
        }
        "pass"
    };
    let canonical_decision = match (decision, definition.coverage_kind) {
        ("pass", "negative") => "expected-deny",
        ("pass", _) => "pass",
        _ => "fail",
    };
    debug_assert_eq!(&subject, expected);
    debug_assert!(!definition.requirement.is_empty());
    Ok(Validated {
        requirement_id: definition.requirement,
        family: definition.family,
        scenario,
        subject,
        decision,
        canonical_decision,
    })
}

fn verify_subject(
    source: &ReadbackFeed,
    scenario: Scenario,
    subject: &Subject,
    expected: &Subject,
) -> crate::failures::Result<()> {
    let capability = scenario.definition().capability;
    let is_expected_match = subject == expected && subject == source.subject_for(scenario)?;
    let is_binding_match = subject.source_ref == source.binding.source_ref
        && subject.build_ref == source.binding.executable_ref
        && subject.dependency_closure_ref == source.binding.dependencies_ref;
    if !is_expected_match || !is_binding_match {
        return Err(invalid("runtime receipt exact subject/profile/adapter/environment mismatch"));
    }
    let is_capability_match = subject.execution_profile == capability.execution_profile
        && subject.adapter_refs == [adapter_ref(&capability)?]
        && subject.environment == capability.environment;
    if !is_capability_match {
        return Err(invalid("runtime receipt exact subject/profile/adapter/environment mismatch"));
    }
    Ok(())
}

/// Diagnostic-only failure extraction. This cannot admit successful execution
/// or an exact subject, even when source authentication is unavailable.
pub fn failure(value: &preserves::IOValue) -> crate::failures::Result<crate::testbed::Failure> {
    let fields = value
        .collect_simple_record("capability-runtime-execution-v1", Some(7))
        .ok_or_else(|| invalid("expected native runtime failure carrier"))?;
    if text(&fields[0])? != model::SCHEMA {
        return Err(invalid("unsupported native runtime failure schema"));
    }
    crate::testbed::parse_failure(&crate::codec::value_to_iovalue(&fields[6]))
}

/// Canonical identity of the subject-independent runtime artifact one fixed
/// scenario's actual execution produces in this process (the native harness
/// report or the product observation). Evidence-matrix rows bind this ref.
pub fn runtime_artifact(
    scenario: Scenario,
    programs: &Programs,
) -> crate::failures::Result<(preserves::IOValue, &'static str)> {
    execute(scenario, &fixture(scenario)?, programs)
}

fn text(value: &preserves::Value<preserves::IOValue>) -> crate::failures::Result<String> {
    value
        .as_string()
        .map(|text| text.to_string())
        .ok_or_else(|| invalid("expected runtime receipt string"))
}

fn invalid(message: impl Into<String>) -> crate::failures::Failure {
    crate::failures::Failure::invalid_harness(message)
}
