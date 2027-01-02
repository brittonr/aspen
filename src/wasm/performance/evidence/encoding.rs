fn benchmark_run_value(run: &super::super::model::BenchmarkRun) -> preserves::IOValue {
    let phases: Vec<_> = run
        .phases
        .iter()
        .map(|phase| {
            let samples = phase
                .samples
                .iter()
                .map(|sample| {
                    crate::codec::record("sample", vec![
                        crate::codec::u64_value(u64::from(sample.process)),
                        crate::codec::u64_value(u64::from(sample.iteration)),
                        crate::codec::u64_value(sample.count),
                    ])
                })
                .collect();
            crate::codec::record("phase", vec![
                crate::codec::string(phase.phase.as_str()),
                crate::codec::string(&phase.event),
                crate::codec::sequence(samples),
            ])
        })
        .collect();
    debug_assert_eq!(phases.len(), run.phases.len());
    debug_assert!(!run.run_ref.is_empty());
    crate::codec::record("benchmark-run-v1", vec![
        crate::codec::record("suite-ref", vec![crate::codec::string(&run.suite_ref)]),
        crate::codec::record("run-ref", vec![crate::codec::string(&run.run_ref)]),
        crate::codec::record("benchmark-ref", vec![crate::codec::string(&run.benchmark_ref)]),
        crate::codec::record("consumer", vec![crate::codec::string(run.consumer.as_str())]),
        crate::codec::record("source-component-ref", vec![crate::codec::string(&run.source_component_ref)]),
        crate::codec::record("component-ref", vec![crate::codec::string(&run.component_ref)]),
        crate::codec::record("component-profile-ref", vec![crate::codec::string(&run.component_profile_ref)]),
        crate::codec::record("performance-profile-ref", vec![crate::codec::string(&run.performance_profile_ref)]),
        crate::codec::record("engine-cohort-ref", vec![crate::codec::string(&run.engine_cohort_ref)]),
        crate::codec::record("engine-artifact-ref", vec![crate::codec::string(&run.engine_artifact_ref)]),
        crate::codec::record("runner-artifact-ref", vec![crate::codec::string(&run.runner_artifact_ref)]),
        crate::codec::record("runtime-configuration-ref", vec![crate::codec::string(&run.runtime_configuration_ref)]),
        crate::codec::record("target", vec![crate::codec::string(&run.target)]),
        crate::codec::record("host-class-ref", vec![crate::codec::string(&run.host_class_ref)]),
        crate::codec::record("measurement", vec![crate::codec::string(&run.measurement)]),
        crate::codec::record("resource-envelope-ref", vec![crate::codec::string(&run.resource_envelope_ref)]),
        crate::codec::record("recorded-effect-refs", vec![super::encoding::strings(&run.recorded_effect_refs)]),
        crate::codec::record("phases", vec![crate::codec::sequence(phases)]),
    ])
}

pub(super) fn optional_run(run: Option<&super::super::model::BenchmarkRun>) -> preserves::IOValue {
    run.map_or_else(
        || crate::codec::record("none", Vec::new()),
        |run| crate::codec::record("some", vec![benchmark_run_value(run)]),
    )
}

pub(super) fn strings(values: &[String]) -> preserves::IOValue {
    crate::codec::sequence(values.iter().map(crate::codec::string).collect())
}

pub(super) fn optional_ref(value: Option<&str>) -> preserves::IOValue {
    value.map_or_else(
        || crate::codec::record("none", Vec::new()),
        |value| crate::codec::record("some", vec![crate::codec::string(value)]),
    )
}
