//! Pure admission of external finite live observations. Never an authority grant.

mod types {
    #[derive(Debug, Clone)]
    pub struct Expected {
        pub admitted: crate::live_reliability::profile::Admitted,
        pub plan: crate::live_reliability::generator::OperationPlan,
        pub fault: ExpectedFault,
        pub identities: std::collections::BTreeMap<String, String>,
        pub endpoints: std::collections::BTreeSet<String>,
        pub max_events: usize,
        pub max_witness_bytes: usize,
        pub max_recovery_ms: u64,
        pub checked: crate::live_reliability::checker::CheckedReport,
        pub reference_checked: Option<crate::live_reliability::checker::CheckedReport>,
        pub readiness: std::collections::BTreeMap<String, crate::live_reliability::evidenceproof::ExpectedReadiness>,
    }

    /// Fault policy and effect record independently selected by the importing operator.
    #[derive(Debug, Clone, serde::Deserialize)]
    #[serde(deny_unknown_fields)]
    pub struct ExpectedFault {
        pub profile: crate::live_reliability::fault::Profile,
        pub effect_ref: Option<String>,
    }

    #[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
    #[serde(deny_unknown_fields)]
    pub struct Observed {
        pub identities: std::collections::BTreeMap<String, String>,
        pub profile_ref: String,
        pub plan_ref: String,
        pub history: serde_json::Value,
        pub report: serde_json::Value,
        pub reference_report: Option<serde_json::Value>,
        pub faults: Vec<FaultObservation>,
        pub recovery: Vec<FinalRead>,
        pub readiness: std::collections::BTreeMap<String, crate::live_reliability::evidenceproof::ReadinessEvidence>,
        pub teardown: bool,
        pub non_claims: std::collections::BTreeSet<String>,
    }

    #[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
    #[serde(deny_unknown_fields)]
    pub struct FaultObservation {
        pub id: String,
        pub mechanism: String,
        pub selected: u64,
        pub applied: u64,
        pub observed: u64,
        pub healed: u64,
        pub recovered: u64,
        pub effect_ref: String,
        /// The exact bytes of the effect record `effect_ref` names, which import loads and checks
        /// for a fault whose kind it judges by its record (a disk loss); absent from older
        /// observations.
        #[serde(default = "absent_effect_record", skip_serializing_if = "Option::is_none")]
        pub effect_record: Option<String>,
    }

    const fn absent_effect_record() -> Option<String> {
        None
    }

    #[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
    #[serde(deny_unknown_fields)]
    pub struct FinalRead {
        pub endpoint: String,
        pub attempt_id: String,
        pub value: serde_json::Value,
        pub ready: bool,
        pub ready_event: u64,
        pub stable_membership_event: u64,
        pub stable_membership_observations: u32,
        pub stable_membership: bool,
        pub elapsed_ms: u64,
    }

    #[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
    #[serde(rename_all = "kebab-case")]
    pub enum Issue {
        Bounds,
        Identity,
        Plan,
        History,
        Fault,
        Recovery,
        Checker,
        Witness,
        Teardown,
        Claim,
    }

    #[derive(Debug, Clone)]
    pub struct ExternalReceipt {
        pub receipt_ref: String,
        pub value: preserves::IOValue,
        pub verdict: String,
        pub status: String,
    }
}

pub use self::types::*;

/// Claims no imported live receipt makes. The last five are the campaign boundary
/// (`r[molten.testing.live_reliability_campaign_non_claims]`): one host, disposable VMs, disposable
/// keys and source trust, no WAN or multi-host proof, no production admission.
// r[impl molten.testing.live_reliability_campaign_non_claims]
pub const NON_CLAIMS: [&str; 15] = [
    "authority",
    "policy",
    "resources",
    "provenance",
    "transport",
    "retention",
    "deployment",
    "release",
    "universal-correctness",
    "deterministic-replay",
    "multi-host",
    "wide-area-network",
    "persistent-cluster",
    "key-and-source-trust-custody",
    "production-admission",
];
const IDENTITIES: [&str; 15] = [
    "semantic-history",
    "checker",
    "model",
    "onixos-live-reliability",
    "onixos-native-service",
    "molten-build",
    "service-profile",
    "generator",
    "deployment",
    "adapter",
    "cluster",
    "artifact",
    "source",
    "profile",
    "plan",
];

// r[impl molten.testing.live_reliability_evidence]
// r[impl molten.testing.live_reliability_boundary]
pub fn import(expected: &Expected, evidence: &Observed) -> Result<ExternalReceipt, Issue> {
    checks::validate_identity(expected, evidence)?;
    reportchecks::validate_checked(expected, evidence)?;
    crate::live_reliability::generator::validate_plan(&expected.admitted, &expected.plan).map_err(|_| Issue::Plan)?;
    let history = serde_json::from_value(evidence.history.clone()).map_err(|_| Issue::History)?;
    crate::live_reliability::history::validate(&expected.admitted, &expected.plan, &history)
        .map_err(|_| Issue::History)?;
    let history_id = crate::live_reliability::checker::semantic_history_id(&history).map_err(|_| Issue::Checker)?;
    if evidence.report["history_id"].as_str() != Some(history_id.as_str()) {
        return Err(Issue::Checker);
    }
    let events = evidence.history["events"].as_array().ok_or(Issue::History)?;
    if events.len() > expected.max_events
        || evidence.history["source_artifact"].as_str() != expected.identities.get("source").map(String::as_str)
    {
        return Err(Issue::History);
    }
    observationchecks::validate_faults(expected, evidence, events)?;
    observationchecks::validate_recovery(expected, evidence, events)?;
    crate::live_reliability::evidenceproof::validate(&expected.endpoints, &expected.readiness, &evidence.readiness)?;
    let verdict = reportchecks::validate_report(expected, evidence)?;
    if !evidence.teardown || !events.last().is_some_and(|e| e["kind"] == "lifecycle" && e["phase"] == "teardown") {
        return Err(Issue::Teardown);
    }
    let required: std::collections::BTreeSet<_> = NON_CLAIMS.iter().map(|v| (*v).to_owned()).collect();
    if evidence.non_claims != required {
        return Err(Issue::Claim);
    }
    let is_disagreement =
        evidence.reference_report.as_ref().is_some_and(|r| r["verdict"] != evidence.report["verdict"])
            || evidence.report["reference_status"] == "disagreement";
    let status = if is_disagreement {
        "checker-disagreement"
    } else {
        match verdict {
            "valid" => "bounded-valid",
            "invalid" => "external-failure",
            _ => "inconclusive",
        }
    };
    let receipt = serde_json::json!({"schema":"molten.external-live-reliability.v1",
        "environment":"onixos-live", "status":status, "verdict":verdict,
        "authority":false, "scope":"exact finite admitted history only",
        "fault_profile":expected.fault.profile, "evidence":evidence});
    let value = crate::codec::record("external-live-reliability-receipt-v1", vec![
        crate::live_reliability::checker::canonical_value_within(&receipt, EVIDENCE_VALUE_BUDGET)
            .map_err(|_| Issue::Bounds)?,
    ]);
    let receipt_ref = crate::codec::canonical_hash(&value).map_err(|_| Issue::Bounds)?;
    debug_assert!(!receipt_ref.is_empty());
    debug_assert_eq!(evidence.non_claims, required);
    Ok(ExternalReceipt {
        receipt_ref,
        value,
        verdict: verdict.into(),
        status: status.into(),
    })
}

// r[impl molten.testing.live_reliability_evidence]
pub fn persist(
    root: &crate::journal::CapabilityLedgerRoot,
    receipt: &ExternalReceipt,
) -> crate::failures::Result<crate::journal::Import> {
    if crate::codec::canonical_hash(&receipt.value)? != receipt.receipt_ref {
        return Err(crate::failures::Failure::invalid_harness("live evidence receipt identity mismatch"));
    }
    crate::journal::import_artifact_with_root(root, &receipt.value)
}

/// JSON values in the largest admitted live evidence document, the import receipt, which holds the
/// history and both checker reports. Per history event at most 15: an `invoke` is the object,
/// `kind`, eight scalar fields and an `input` object with `function` and a tagged `Value` (object,
/// `type`, `value`). Per event at most 7 in each report: a witness step (object and four fields)
/// plus one retained and one remaining attempt id. 64 Ki values cover the fixed fields, identities,
/// faults, final reads and readiness proofs.
// r[impl molten.testing.live_reliability_import_bounds]
pub const EVIDENCE_VALUE_BUDGET: u64 = molten_reliability_model_core::profile::MAX_EVIDENCE_EVENTS as u64 * 29 + 65_536;

/// Canonical reference of one admitted live evidence document (a history or checker report).
pub fn document_ref(value: &serde_json::Value) -> Result<String, String> {
    let value = crate::live_reliability::checker::canonical_value_within(value, EVIDENCE_VALUE_BUDGET)?;
    crate::codec::canonical_hash(&value).map_err(|e| e.to_string())
}

/// Allowance for an input's records other than the history and reports: at most 32 identities, 64
/// fault observations, 64 final reads and 64 readiness proofs, each well under 4 KiB.
const INPUT_RECORD_BYTES: u64 = 1_048_576;
/// `reliability intake` writes `observed.json` pretty-printed, and a rail may retain its history
/// and reports that way; serde_json's two-space layout stays under twice the compact size for these
/// schemas.
const INPUT_PRETTY_FACTOR: u64 = 2;

/// Most bytes the shell reads for `observed.json` when the admitted evidence bound is `max_bytes`:
/// the compact history (at most `max_bytes`, enforced by the history audit), the primary and
/// reference reports (each at most the witness bound, itself at most `max_bytes`), and the bounded
/// records, in pretty layout. `max_bytes` is clamped to the admission cap.
// r[impl molten.testing.live_reliability_import_bounds]
pub fn max_input_bytes(max_bytes: u64) -> u64 {
    capped(max_bytes)
        .saturating_mul(3)
        .saturating_add(INPUT_RECORD_BYTES)
        .saturating_mul(INPUT_PRETTY_FACTOR)
}

/// Most bytes of one retained `history.json` or checker report: compact at most `max_bytes`, in
/// pretty layout, plus the record allowance.
// r[impl molten.testing.live_reliability_import_bounds]
pub fn max_document_bytes(max_bytes: u64) -> u64 {
    capped(max_bytes).saturating_mul(INPUT_PRETTY_FACTOR).saturating_add(INPUT_RECORD_BYTES)
}

fn capped(max_bytes: u64) -> u64 {
    max_bytes.min(molten_reliability_model_core::profile::MAX_EVIDENCE_BYTES)
}

#[path = "evidence/checks.rs"]
mod checks;

#[path = "evidence/observationchecks.rs"]
mod observationchecks;

#[path = "evidence/reportchecks.rs"]
mod reportchecks;

#[cfg(test)]
#[path = "evidence/tests.rs"]
mod tests;
