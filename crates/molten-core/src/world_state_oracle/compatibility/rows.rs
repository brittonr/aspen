use super::super::*;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

#[derive(Debug, Clone, Copy)]
struct InteropRowSpec {
    id: &'static str,
    source_contract: &'static str,
    status: InteropStatus,
    evidence_ref: &'static str,
    fixture: &'static str,
    issue: Option<&'static str>,
    explanation: &'static str,
}

const COMPATIBLE_ROWS: [InteropRowSpec; 8] = [
    InteropRowSpec {
        id: "branch-isolation",
        source_contract: "concurrency.per-connection-branch",
        status: InteropStatus::Compatible,
        evidence_ref: DOLTLITE_CONCURRENCY_CONTRACT_REF,
        fixture: "branch-isolation",
        issue: None,
        explanation: "branch-visible state stays isolated",
    },
    InteropRowSpec {
        id: "compare-and-advance",
        source_contract: "concurrency.vc-head-recheck",
        status: InteropStatus::Compatible,
        evidence_ref: DOLTLITE_CONCURRENCY_CONTRACT_REF,
        fixture: "compare-and-advance",
        issue: None,
        explanation: "stale tips do not replace a winner",
    },
    InteropRowSpec {
        id: "detached-read",
        source_contract: "branch.detached-revision",
        status: InteropStatus::Compatible,
        evidence_ref: DOLTLITE_SQLITE_CONTRACT_REF,
        fixture: "detached-read",
        issue: None,
        explanation: "detached snapshots remain read-only",
    },
    InteropRowSpec {
        id: "exact-format",
        source_contract: "storage.exact-version",
        status: InteropStatus::Compatible,
        evidence_ref: DOLTLITE_FORMAT_CONTRACT_REF,
        fixture: "exact-format",
        issue: None,
        explanation: "format version twelve reopens and other versions deny",
    },
    InteropRowSpec {
        id: "history-independent-state",
        source_contract: "storage.history-independent-table-root",
        status: InteropStatus::Compatible,
        evidence_ref: DOLTLITE_FORMAT_CONTRACT_REF,
        fixture: "history-independent",
        issue: None,
        explanation: "equal primary-key state has equal backend roots",
    },
    InteropRowSpec {
        id: "reader-safe-gc",
        source_contract: "concurrency.gc-reader",
        status: InteropStatus::Compatible,
        evidence_ref: DOLTLITE_CONCURRENCY_CONTRACT_REF,
        fixture: "reader-safe-gc",
        issue: None,
        explanation: "open readers retain committed observations during GC",
    },
    InteropRowSpec {
        id: "serialization",
        source_contract: "sqlite.serialize-native-image",
        status: InteropStatus::Compatible,
        evidence_ref: DOLTLITE_SQLITE_CONTRACT_REF,
        fixture: "serialization",
        issue: None,
        explanation: "native images round trip inside the pinned cohort",
    },
    InteropRowSpec {
        id: "stale-writer",
        source_contract: "concurrency.snapshot-upgrade",
        status: InteropStatus::Compatible,
        evidence_ref: DOLTLITE_CONCURRENCY_CONTRACT_REF,
        fixture: "stale-writer",
        issue: None,
        explanation: "stale read snapshots deny write upgrade",
    },
];

const ADAPTED_ROWS: [InteropRowSpec; 2] = [
    InteropRowSpec {
        id: "custom-collation",
        source_contract: "sqlite.persisted-custom-collation",
        status: InteropStatus::Adapted,
        evidence_ref: DOLTLITE_SQLITE_CONTRACT_REF,
        fixture: "custom-collation-negative",
        issue: None,
        explanation: "oracle schemas use built-in binary ordering",
    },
    InteropRowSpec {
        id: "explicit-primary-key",
        source_contract: "sqlite.clustered-primary-key",
        status: InteropStatus::Adapted,
        evidence_ref: DOLTLITE_SQLITE_CONTRACT_REF,
        fixture: "rowid-negative",
        issue: None,
        explanation: "oracle rows use explicit canonical primary keys",
    },
];

const INTENTIONAL_ROWS: [InteropRowSpec; 7] = [
    InteropRowSpec {
        id: "authority",
        source_contract: "molten.authority",
        status: InteropStatus::Intentional,
        evidence_ref: DOLTLITE_SQLITE_CONTRACT_REF,
        fixture: "authority-nonclaim",
        issue: None,
        explanation: "Molten retains authority admission",
    },
    InteropRowSpec {
        id: "complete-world-atomicity",
        source_contract: "molten.complete-world",
        status: InteropStatus::Intentional,
        evidence_ref: DOLTLITE_SQLITE_CONTRACT_REF,
        fixture: "multi-file-negative",
        issue: None,
        explanation: "Molten commits a complete world under its own protocol",
    },
    InteropRowSpec {
        id: "durable-conflicts",
        source_contract: "molten.durable-conflicts",
        status: InteropStatus::Intentional,
        evidence_ref: DOLTLITE_CONCURRENCY_CONTRACT_REF,
        fixture: "conflict-nonclaim",
        issue: None,
        explanation: "Molten persists typed conflict artifacts",
    },
    InteropRowSpec {
        id: "effect-release",
        source_contract: "molten.effect-release",
        status: InteropStatus::Intentional,
        evidence_ref: DOLTLITE_SQLITE_CONTRACT_REF,
        fixture: "effect-nonclaim",
        issue: None,
        explanation: "Molten owns effect reservation and dispatch",
    },
    InteropRowSpec {
        id: "global-identities",
        source_contract: "molten.blake3-identities",
        status: InteropStatus::Intentional,
        evidence_ref: DOLTLITE_FORMAT_CONTRACT_REF,
        fixture: "identity-overclaim",
        issue: None,
        explanation: "backend hashes stay local evidence",
    },
    InteropRowSpec {
        id: "retention-policy",
        source_contract: "molten.retention",
        status: InteropStatus::Intentional,
        evidence_ref: DOLTLITE_CONCURRENCY_CONTRACT_REF,
        fixture: "retention-nonclaim",
        issue: None,
        explanation: "Molten owns retention and deletion admission",
    },
    InteropRowSpec {
        id: "typed-merge-policy",
        source_contract: "molten.typed-merge",
        status: InteropStatus::Intentional,
        evidence_ref: DOLTLITE_SQLITE_CONTRACT_REF,
        fixture: "merge-nonclaim",
        issue: None,
        explanation: "Molten owns typed merge decisions",
    },
];

const UNSUPPORTED_ROWS: [InteropRowSpec; 1] = [InteropRowSpec {
    id: "multi-file-write",
    source_contract: "sqlite.multi-file-atomic-write",
    status: InteropStatus::Unsupported,
    evidence_ref: DOLTLITE_SQLITE_CONTRACT_REF,
    fixture: "multi-file-write-negative",
    issue: Some("dolthub/doltlite#storage-multi-file"),
    explanation: "DoltLite rejects multiple file-backed writes",
}];

// r[impl molten.world_state_oracle.compatibility]
pub fn standard_compatibility_rows() -> Vec<InteropRow> {
    let mut rows = COMPATIBLE_ROWS
        .into_iter()
        .chain(ADAPTED_ROWS)
        .chain(INTENTIONAL_ROWS)
        .chain(UNSUPPORTED_ROWS)
        .map(into_row)
        .collect::<Vec<_>>();
    rows.sort_by(|left, right| left.id.cmp(&right.id));
    rows
}

fn into_row(spec: InteropRowSpec) -> InteropRow {
    InteropRow {
        id: spec.id.to_string(),
        source_contract: spec.source_contract.to_string(),
        status: spec.status,
        evidence_ref: spec.evidence_ref.to_string(),
        fixture: spec.fixture.to_string(),
        issue: spec.issue.map(str::to_string),
        explanation: spec.explanation.to_string(),
    }
}
