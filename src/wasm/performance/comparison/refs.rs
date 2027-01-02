pub fn benchmark_run_ref(run: &super::super::model::BenchmarkRun) -> String {
    let mut lines = vec![
        format!("suite-ref:{}", run.suite_ref),
        format!("benchmark-ref:{}", run.benchmark_ref),
        format!("consumer:{}", run.consumer.as_str()),
        format!("source-component-ref:{}", run.source_component_ref),
        format!("component-ref:{}", run.component_ref),
        format!("component-profile-ref:{}", run.component_profile_ref),
        format!("performance-profile-ref:{}", run.performance_profile_ref),
        format!("engine-cohort-ref:{}", run.engine_cohort_ref),
        format!("engine-artifact-ref:{}", run.engine_artifact_ref),
        format!("runner-artifact-ref:{}", run.runner_artifact_ref),
        format!("runtime-configuration-ref:{}", run.runtime_configuration_ref),
        format!("target:{}", run.target),
        format!("host-class-ref:{}", run.host_class_ref),
        format!("measurement:{}", run.measurement),
        format!("resource-envelope-ref:{}", run.resource_envelope_ref),
    ];
    lines.extend(run.recorded_effect_refs.iter().map(|value| format!("recorded-effect-ref:{value}")));
    for phase in &run.phases {
        lines.push(format!("phase:{}", phase.phase.as_str()));
        lines.push(format!("event:{}", phase.event));
        lines.extend(
            phase
                .samples
                .iter()
                .map(|sample| format!("sample:{}:{}:{}", sample.process, sample.iteration, sample.count)),
        );
    }
    let digest = super::super::model::content_ref(lines.join("\n").as_bytes());
    debug_assert!(lines.len() >= 15);
    debug_assert!(!digest.is_empty());
    digest
}

pub fn benchmark_ref(comparison: &super::super::model::BenchmarkComparison) -> String {
    let mut lines = vec![
        format!("baseline-run-ref:{}", comparison.baseline_run_ref),
        format!("candidate-run-ref:{}", comparison.candidate_run_ref),
        format!("suite-ref:{}", comparison.suite_ref),
    ];
    for phase in &comparison.phases {
        lines.extend([
            format!("phase:{}", phase.phase.as_str()),
            format!("event:{}", phase.event),
            format!("baseline-mean-scaled:{}", phase.baseline_mean_scaled),
            format!("candidate-mean-scaled:{}", phase.candidate_mean_scaled),
            format!("baseline-confidence-half-width-scaled:{}", phase.baseline_confidence_half_width_scaled),
            format!("candidate-confidence-half-width-scaled:{}", phase.candidate_confidence_half_width_scaled),
            format!("candidate-ratio-ppm:{}", phase.candidate_ratio_ppm),
            format!("ratio-confidence-half-width-ppm:{}", phase.ratio_confidence_half_width_ppm),
            format!("class:{}", phase.class.as_str()),
        ]);
    }
    let digest = super::super::model::content_ref(lines.join("\n").as_bytes());
    debug_assert!(lines.len() >= 3);
    debug_assert!(!digest.is_empty());
    digest
}
