//! Shared test fixtures for `observability` telemetry, OpenMetrics, and eBPF stream suites.

#![cfg(test)]

pub(super) fn b3(seed: u8) -> String {
    format!("blake3:{seed:064x}")
}

pub(super) struct BudgetLimits {
    pub(super) max_series: u32,
    pub(super) max_values: u32,
}

pub(super) fn sample_budget(limits: BudgetLimits) -> molten_core::fabric_observability::CardinalityBudget {
    molten_core::fabric_observability::CardinalityBudget::new(
        molten_core::fabric_observability::CardinalityBudgetConfig {
            max_series: limits.max_series,
            max_labels_per_series: 4,
            max_label_name_bytes: 32,
            max_label_value_bytes: 64,
            max_values_per_label_key: limits.max_values,
        },
    )
    .expect("valid cardinality budget")
}

pub(super) fn sample_metrics_handler()
-> (crate::observability::MetricsScrapeHandler, crate::observability::ScrapeCapability) {
    let bind: std::net::SocketAddr = "127.0.0.1:9191".parse().expect("addr");
    let mut allowed_tokens = std::collections::BTreeSet::new();
    allowed_tokens.insert(String::from("scrape-tok-1"));
    let policy = crate::observability::ScrapeAuthPolicy {
        required_scope: String::from(crate::observability::OBSERVE_METRICS_SCRAPE_SCOPE),
        allowed_tokens,
        revoked_tokens: std::collections::BTreeSet::new(),
    };
    let handler = crate::observability::MetricsScrapeHandler::new(
        bind,
        policy,
        sample_budget(BudgetLimits {
            max_series: 2,
            max_values: 2,
        }),
        molten_core::fabric_observability::RedactionPolicy::strict_default(),
    )
    .expect("handler");
    let valid_cap = crate::observability::ScrapeCapability {
        token_id: String::from("scrape-tok-1"),
        scope: String::from(crate::observability::OBSERVE_METRICS_SCRAPE_SCOPE),
        expires_at_ms: 20_000,
        revoked: false,
    };
    assert_eq!(handler.bind_addr(), bind);
    assert_eq!(valid_cap.scope, crate::observability::OBSERVE_METRICS_SCRAPE_SCOPE);
    (handler, valid_cap)
}

pub(super) fn sample_actor_turn_samples() -> Vec<crate::observability::OpenMetricsSample> {
    vec![
        crate::observability::OpenMetricsSample {
            metric_name: String::from("aspen_actor_turns_total"),
            help: String::from("Actor turns."),
            metric_type: "counter",
            labels: vec![
                (String::from("actor"), String::from("a1")),
                (String::from("authorization"), String::from("ucan:super-secret-bearer-token")),
            ],
            value: 1,
        },
        crate::observability::OpenMetricsSample {
            metric_name: String::from("aspen_actor_turns_total"),
            help: String::from("Actor turns."),
            metric_type: "counter",
            labels: vec![(String::from("actor"), String::from("a2"))],
            value: 2,
        },
        crate::observability::OpenMetricsSample {
            metric_name: String::from("aspen_actor_turns_total"),
            help: String::from("Actor turns."),
            metric_type: "counter",
            labels: vec![(String::from("actor"), String::from("a3"))],
            value: 3,
        },
    ]
}

fn sample_observation_profile() -> molten_core::fabric_observability::ObservationProfile {
    molten_core::fabric_observability::ObservationProfile {
        schema: String::from(molten_core::fabric_observability::OBSERVATION_PROFILE_SCHEMA),
        profile_id: String::from("ebpf-live"),
        profile_ref: b3(1),
        bounds: molten_core::fabric_observability::ObservationBounds {
            max_descriptors: 6,
            max_labels_per_sample: 1,
            max_label_name_bytes: 32,
            max_label_value_bytes: 64,
            max_series: 6,
            max_events: 1,
            max_event_detail_bytes: 128,
            max_queued_bytes: 4096,
            max_snapshots: 1,
            max_scan_items: 1,
            max_findings: 1,
            max_diagnostics: 1,
            min_export_cadence_ticks: 1,
        },
        redaction_rules: Vec::new(),
        non_claims: molten_core::fabric_observability::REQUIRED_OBSERVABILITY_NON_CLAIMS.to_vec(),
    }
}

fn sample_ebpf_binding() -> molten_core::fabric_observability::EbpfBinding {
    molten_core::fabric_observability::EbpfBinding {
        machine: String::from("aspen1"),
        generation: String::from("gen-1"),
        pack: format!("onix:blake3:bpf-pack:{:064x}", 20),
        program: b3(21),
        object: b3(22),
        kernel: format!("onix:blake3:kernel-build:{:064x}", 23),
        btf: b3(24),
        schema: String::from(molten_core::fabric_observability::EBPF_WINDOW_SCHEMA),
        scope: b3(3),
        accounting: b3(26),
        adapter: b3(27),
    }
}

fn sample_ebpf_profile(
    binding: molten_core::fabric_observability::EbpfBinding,
) -> molten_core::fabric_observability::EbpfProfile {
    molten_core::fabric_observability::EbpfProfile {
        binding,
        mappings: vec![molten_core::fabric_observability::EbpfMapping {
            signal: molten_core::fabric_observability::EbpfSignal::Process,
            descriptor: molten_core::fabric_observability::MetricDescriptor {
                schema: String::from(molten_core::fabric_observability::METRIC_DESCRIPTOR_SCHEMA),
                descriptor_id: String::from("proc-0"),
                descriptor_ref: b3(10),
                profile_ref: b3(1),
                name: String::from("host_process_events"),
                unit: String::from("count"),
                kind: molten_core::fabric_observability::MetricKind::Counter,
                aggregation: molten_core::fabric_observability::MetricAggregation::Sum,
                allowed_label_names: Vec::new(),
                description: String::from("Bounded host process counter"),
            },
        }],
        max_records: 32,
        max_bytes: 4096,
        max_streams: 4,
        window_ticks: 10,
        freshness_ticks: 5,
        required: true,
    }
}

fn sample_ebpf_window(
    binding: molten_core::fabric_observability::EbpfBinding,
) -> molten_core::fabric_observability::EbpfWindow {
    molten_core::fabric_observability::EbpfWindow {
        schema: String::from(molten_core::fabric_observability::EBPF_WINDOW_SCHEMA),
        binding,
        generation: 1,
        start: 0,
        end: 10,
        records: vec![molten_core::fabric_observability::EbpfRecord {
            stream: 0,
            sequence: 0,
            tick: 5,
            signal: molten_core::fabric_observability::EbpfSignal::Process,
            value: 7,
        }],
        encoded_bytes: 128,
        accounting: Some(molten_core::fabric_observability::EbpfAccounting {
            attempts: 1,
            submitted: 1,
            producer_dropped: 0,
            consumer_dropped: 0,
            pending: 0,
        }),
        final_close_succeeded: true,
        cancelled: false,
        cross_stream_total_order_claimed: false,
    }
}

pub(super) fn sample_ebpf_inputs() -> (
    molten_core::fabric_observability::ObservationProfile,
    molten_core::fabric_observability::EbpfProfile,
    molten_core::fabric_observability::EbpfWindow,
    molten_core::fabric_observability::ObservationContext,
) {
    let binding = sample_ebpf_binding();
    let context = molten_core::fabric_observability::ObservationContext {
        source_id: String::from("ebpf-live"),
        source_ref: b3(2),
        profile_ref: b3(1),
        scope: molten_core::fabric_observability::ClaimScope::LocalComponent,
        generation: 1,
        observed_tick: 10,
        valid_until_tick: 15,
        resource_ref: b3(3),
        evidence_refs: vec![b3(4)],
        non_claims: molten_core::fabric_observability::REQUIRED_OBSERVABILITY_NON_CLAIMS.to_vec(),
    };
    let profile = sample_observation_profile();
    let ebpf_profile = sample_ebpf_profile(binding.clone());
    let window = sample_ebpf_window(binding);
    assert_eq!(context.profile_ref, profile.profile_ref);
    assert_eq!(window.generation, context.generation);
    (profile, ebpf_profile, window, context)
}
