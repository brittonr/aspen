use super::*;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;
use crate::world_benchmark::*;
use crate::world_state_oracle::*;

const REQUIRED_CONSUMER_COUNT: u32 = 2;
const REQUIRED_RECEIPTS_PER_CONSUMER: u32 = 1;

// r[impl molten.prolly_map.differential]
pub fn compare_with_doltlite(
    profile: &MerkleSpec,
    snapshot: &IndexSnapshot,
    oracle: &ExternalSighting,
) -> Result<MerkleDifferentialEvidence, Vec<MerkleError>> {
    let oracle_issues = validate_observation(oracle, ExternalBounds::standard(), RefCheck::Required);
    if !oracle_issues.is_empty() {
        return Err(vec![MerkleError::IdentityFailure(format!(
            "oracle observation denied: {oracle_issues:?}"
        ))]);
    }
    let read = validate_snapshot(profile, snapshot)?;
    let rows = read.entries.iter().map(entry_as_row).collect::<Result<Vec<_>, _>>()?;
    let is_unsupported = oracle.outcome == ExternalOutcome::Unsupported;
    let first_divergence = if rows != oracle.rows {
        crate::world_state_oracle::comparison::first_row_divergence(&rows, &oracle.rows)
    } else if !matches!(oracle.outcome, ExternalOutcome::Applied | ExternalOutcome::EqualState) {
        Some("outcome".to_string())
    } else {
        None
    };
    let decision = if is_unsupported {
        DifferentialDecision::Unsupported
    } else if first_divergence.is_some() {
        DifferentialDecision::Divergence
    } else {
        DifferentialDecision::Agreement
    };
    debug_assert_eq!(rows.len(), read.entries.len());
    debug_assert!(!matches!(decision, DifferentialDecision::Agreement) || first_divergence.is_none());
    Ok(MerkleDifferentialEvidence {
        map_root_ref: snapshot.root.root_ref.clone(),
        oracle_observation_ref: oracle.observation_ref.clone(),
        decision,
        first_divergence,
        cross_format_root_equality_required: false,
        proves_correctness: false,
    })
}

// r[impl molten.prolly_map.extraction]
pub fn classify_local_extraction(receipt: PerfReceipt) -> Result<PerfExtractionVerdict, Vec<PerfIssue>> {
    classify_perf_extraction(
        &[PerfExtractionEvidence {
            receipt,
            owned_adapter: true,
            product_neutral_limit_failed: false,
        }],
        &PerfExtractionPolicy {
            minimum_accepted_receipts_per_consumer: REQUIRED_RECEIPTS_PER_CONSUMER,
            minimum_credible_consumers: REQUIRED_CONSUMER_COUNT,
            require_product_neutral_limit: true,
        },
    )
}

fn entry_as_row(entry: &SemanticEntry) -> Result<SemanticLedgerRow, Vec<MerkleError>> {
    let key = String::from_utf8(entry.key.clone()).map_err(|_| vec![MerkleError::DifferentialInputNotText])?;
    let value = String::from_utf8(entry.value.clone()).map_err(|_| vec![MerkleError::DifferentialInputNotText])?;
    Ok(SemanticLedgerRow { key, value })
}
