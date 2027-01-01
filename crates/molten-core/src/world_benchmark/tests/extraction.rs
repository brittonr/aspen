use super::super::*;
use super::support::*;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

const REQUIRED_RECEIPTS: u32 = 2;
const REQUIRED_CONSUMERS: u32 = 2;

// r[verify molten.world_bench.extraction_decision]
#[test]
fn split_requires_repeated_product_neutral_limits_across_consumers() {
    let policy = PerfExtractionPolicy {
        minimum_accepted_receipts_per_consumer: REQUIRED_RECEIPTS,
        minimum_credible_consumers: REQUIRED_CONSUMERS,
        require_product_neutral_limit: true,
    };
    let retain = classify_perf_extraction(
        &[evidence("molten", SplitFlags {
            is_owned_adapter: false,
            is_limit_failed: false,
        })],
        &PerfExtractionPolicy {
            minimum_accepted_receipts_per_consumer: 1,
            minimum_credible_consumers: REQUIRED_CONSUMERS,
            require_product_neutral_limit: true,
        },
    )
    .expect("retain decision");
    assert_eq!(retain.disposition, PerfExtractionDisposition::RetainCurrent);

    let optimize = classify_perf_extraction(
        &[failing_evidence("molten", SplitFlags {
            is_owned_adapter: true,
            is_limit_failed: false,
        })],
        &PerfExtractionPolicy {
            minimum_accepted_receipts_per_consumer: 1,
            minimum_credible_consumers: REQUIRED_CONSUMERS,
            require_product_neutral_limit: true,
        },
    )
    .expect("optimize decision");
    assert_eq!(optimize.disposition, PerfExtractionDisposition::OptimizeInPlace);

    let shared = classify_perf_extraction(
        &[
            failing_evidence("molten", SplitFlags {
                is_owned_adapter: false,
                is_limit_failed: true,
            }),
            failing_evidence("molten", SplitFlags {
                is_owned_adapter: false,
                is_limit_failed: true,
            }),
            failing_evidence("another-consumer", SplitFlags {
                is_owned_adapter: false,
                is_limit_failed: true,
            }),
            failing_evidence("another-consumer", SplitFlags {
                is_owned_adapter: false,
                is_limit_failed: true,
            }),
        ],
        &policy,
    )
    .expect("shared evaluation decision");
    assert_eq!(shared.disposition, PerfExtractionDisposition::EvaluateSharedComponent);
    assert!(!shared.creates_repository);
    assert!(!shared.approves_dependency);
}

#[test]
fn one_timing_miss_never_creates_a_shared_component_decision() {
    let decision = classify_perf_extraction(
        &[failing_evidence("molten", SplitFlags {
            is_owned_adapter: false,
            is_limit_failed: false,
        })],
        &PerfExtractionPolicy {
            minimum_accepted_receipts_per_consumer: 1,
            minimum_credible_consumers: REQUIRED_CONSUMERS,
            require_product_neutral_limit: true,
        },
    )
    .expect("single consumer decision");
    assert_eq!(decision.disposition, PerfExtractionDisposition::OptimizeInPlace);
    assert!(!decision.creates_repository);
}

#[derive(Clone, Copy)]
struct SplitFlags {
    is_owned_adapter: bool,
    is_limit_failed: bool,
}

fn evidence(consumer: &str, flags: SplitFlags) -> PerfExtractionEvidence {
    PerfExtractionEvidence {
        receipt: accepted_receipt(consumer),
        owned_adapter: flags.is_owned_adapter,
        product_neutral_limit_failed: flags.is_limit_failed,
    }
}

fn failing_evidence(consumer: &str, flags: SplitFlags) -> PerfExtractionEvidence {
    let mut evidence = evidence(consumer, flags);
    evidence.receipt.threshold_results[0].passed = false;
    evidence.receipt.threshold_results[0].observed_maximum =
        evidence.receipt.threshold_results[0].admitted_maximum.saturating_add(1);
    evidence.receipt.receipt_ref = identify_perf_receipt(&evidence.receipt).expect("receipt identity");
    evidence
}
