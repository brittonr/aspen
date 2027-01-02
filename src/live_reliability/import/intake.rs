//! Pure intake of one retained OnixOS live campaign (`onix live-reliability run` inside the
//! disposable runner) into the expected and observed documents `molten reliability import` admits.
//! Every identity is recomputed from retained bytes or supplied by the operator; the intake
//! refuses any disagreement and grants no authority.

/// Retained campaign files, read verbatim by the shell.
#[derive(Debug, Clone, Default)]
pub struct Campaign {
    pub profile: Vec<u8>,
    pub targets: Vec<u8>,
    pub product_profile: Vec<u8>,
    pub plan: Vec<u8>,
    pub source_artifact: Vec<u8>,
    pub history: Vec<u8>,
    /// `live-receipt.json`, the rail's own receipt.
    pub rail_receipt: Vec<u8>,
    /// `teardown.json`, the runner's observation of VM teardown.
    pub teardown: Vec<u8>,
    /// `report-<checker_id>.json` keyed by checker id.
    pub reports: std::collections::BTreeMap<String, Vec<u8>>,
    /// `effects/<fault_id>.json` keyed by fault id.
    pub effects: std::collections::BTreeMap<String, Vec<u8>>,
    /// `readiness/<node>.json` keyed by node name.
    pub readiness: std::collections::BTreeMap<String, Vec<u8>>,
}

/// Inputs only the importing operator can select; the campaign never supplies them.
#[derive(Debug, Clone)]
pub struct Operator {
    pub fault: crate::live_reliability::fault::Profile,
    pub checker: crate::live_reliability::checker::Admitted,
    pub reference_checker: Option<crate::live_reliability::checker::Admitted>,
    /// Exactly the [`OPERATOR_IDENTITIES`] keys.
    pub identities: std::collections::BTreeMap<String, String>,
}

/// `EXPECTED.json` for `molten reliability import`.
#[derive(Debug, Clone, serde::Serialize)]
pub struct ExpectedDocument {
    pub profile: crate::live_reliability::profile::Register,
    pub plan: crate::live_reliability::generator::OperationPlan,
    pub fault: ExpectedFaultDocument,
    pub identities: std::collections::BTreeMap<String, String>,
    pub endpoints: std::collections::BTreeSet<String>,
    pub max_events: usize,
    pub max_witness_bytes: usize,
    pub max_recovery_ms: u64,
    pub readiness: std::collections::BTreeMap<String, crate::live_reliability::evidenceproof::ExpectedReadiness>,
}

#[derive(Debug, Clone, serde::Serialize)]
pub struct ExpectedFaultDocument {
    pub profile: crate::live_reliability::fault::Profile,
    pub effect_ref: Option<String>,
}

/// Both `molten reliability import` inputs for one campaign.
#[derive(Debug, Clone)]
pub struct Conversion {
    pub expected: ExpectedDocument,
    pub observed: crate::live_reliability::evidence::Observed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Issue {
    Malformed,
    Plan,
    SourceBinding,
    Endpoints,
    Checker,
    OperatorIdentity,
    NonClaims,
    FaultCount,
    FaultPolicy,
    EffectRecord,
    EffectSides,
    EffectHold,
    EffectDigest,
    FaultEvents,
    FinalRead,
    Readiness,
    /// A member's post-recovery readiness admission changed what its setup admission fixes, or
    /// carries a fresh grant although no boot-cycle fault restarted it.
    Recovery,
    /// The rail recorded product protocol violations or history issues, or omitted either fact.
    RailViolations,
}

/// Identities no retained campaign file can establish.
pub const OPERATOR_IDENTITIES: [&str; 5] = [
    "molten-build",
    "deployment",
    "onixos-native-service",
    "service-profile",
    "artifact",
];

/// OnixOS `LIVE_REQUIRED_NON_CLAIMS`; the provider profile must state exactly these. The real-host
/// campaign driver states them too: the rail itself proves none of them.
pub const PROVIDER_NON_CLAIMS: [&str; 8] = [
    "no-deterministic-replay-proof",
    "no-exhaustive-fault-coverage",
    "no-physical-power-loss-proof",
    "no-checker-soundness-proof",
    "no-system-correctness-proof",
    "no-production-availability-proof",
    "no-release-eligibility",
    "no-multi-host-or-production-cluster-proof",
];

/// The parsed campaign shared by the stage converters.
struct Parsed {
    rail: rail::Profile,
    targets: rail::Targets,
    admitted: crate::live_reliability::profile::Admitted,
    plan: crate::live_reliability::generator::OperationPlan,
    history: serde_json::Value,
    source: rail::SourceArtifact,
    endpoints: std::collections::BTreeSet<String>,
    /// BLAKE3 of the retained `source-artifact.json` and `targets.json` bytes.
    source_ref: String,
    cluster_ref: String,
}

// r[impl molten.testing.live_reliability_evidence]
pub fn convert(campaign: &Campaign, operator: &Operator) -> Result<Conversion, Issue> {
    let parsed = parse_campaign(campaign)?;
    require_clean_rail(campaign)?;
    let events = parsed.history["events"].as_array().ok_or(Issue::Malformed)?;
    let fault = effect::observe(&effect::Input {
        effects: &campaign.effects,
        rail: &parsed.rail,
        targets: &parsed.targets,
        policy: &operator.fault,
        endpoints: &parsed.endpoints,
        events,
    })?;
    let recovered = fault.as_ref().map(|fault| fault.recovered);
    let recovery = recovery::final_reads(&parsed.admitted, &parsed.plan, events, recovered)?;
    let (expected_readiness, readiness) =
        recovery::readiness(&campaign.readiness, &parsed.targets, &parsed.endpoints, &operator.fault.fault)?;
    let (report, reference_report) = identity::reports(campaign, &parsed, operator)?;
    let identities = identity::identities(&parsed, operator)?;
    let profile = parsed.admitted.profile();
    let expected = ExpectedDocument {
        profile: profile.clone(),
        plan: parsed.plan.clone(),
        fault: ExpectedFaultDocument {
            profile: operator.fault.clone(),
            effect_ref: fault.as_ref().map(|fault| fault.effect_ref.clone()),
        },
        identities: identities.clone(),
        endpoints: parsed.endpoints.clone(),
        max_events: usize::try_from(profile.evidence.max_events).map_err(|_| Issue::Plan)?,
        max_witness_bytes: usize::try_from(profile.evidence.max_bytes).map_err(|_| Issue::Plan)?,
        max_recovery_ms: profile.recovery.timeout_ms,
        readiness: expected_readiness,
    };
    let observed = crate::live_reliability::evidence::Observed {
        profile_ref: identities["profile"].clone(),
        plan_ref: identities["plan"].clone(),
        identities,
        teardown: is_torn_down(campaign, events)?,
        history: parsed.history,
        report,
        reference_report,
        faults: fault.into_iter().collect(),
        recovery,
        readiness,
        non_claims: crate::live_reliability::evidence::NON_CLAIMS.iter().map(|claim| (*claim).to_owned()).collect(),
    };
    debug_assert_eq!(expected.endpoints.len(), observed.readiness.len());
    debug_assert_eq!(expected.identities, observed.identities);
    Ok(Conversion { expected, observed })
}

fn parse_campaign(campaign: &Campaign) -> Result<Parsed, Issue> {
    let rail: rail::Profile = parse(&campaign.profile)?;
    let targets: rail::Targets = parse(&campaign.targets)?;
    let register = parse(&campaign.product_profile)?;
    let plan = parse(&campaign.plan)?;
    let history: serde_json::Value = parse(&campaign.history)?;
    let source: rail::SourceArtifact = parse(&campaign.source_artifact)?;
    let admitted = crate::live_reliability::profile::admit(&register).map_err(|_| Issue::Plan)?;
    crate::live_reliability::generator::validate_plan(&admitted, &plan).map_err(|_| Issue::Plan)?;
    let source_ref = digest(&campaign.source_artifact);
    let is_schema_mismatch = rail.schema != "onixos.live-reliability-profile.v2"
        || source.schema != "onixos.live-source-artifact.v1"
        || source.run_id != rail.authority.run_scope_id;
    let is_digest_mismatch = source.profile != digest(&campaign.profile)
        || source.product_profile != digest(&campaign.product_profile)
        || source.plan != digest(&campaign.plan);
    let is_history_mismatch = history["source_artifact"].as_str() != Some(source_ref.as_str());
    if is_schema_mismatch || is_digest_mismatch || is_history_mismatch {
        return Err(Issue::SourceBinding);
    }
    let stated: std::collections::BTreeSet<&str> = rail.non_claims.iter().map(String::as_str).collect();
    if rail.non_claims.len() != PROVIDER_NON_CLAIMS.len() || stated != PROVIDER_NON_CLAIMS.into_iter().collect() {
        return Err(Issue::NonClaims);
    }
    let endpoints = served_endpoints(admitted.profile(), &targets)?;
    let cluster_ref = digest(&campaign.targets);
    debug_assert!(!endpoints.is_empty());
    debug_assert_eq!(source.run_id, rail.authority.run_scope_id);
    Ok(Parsed {
        rail,
        targets,
        admitted,
        plan,
        history,
        source,
        endpoints,
        source_ref,
        cluster_ref,
    })
}

/// The product profile's endpoints, each served by exactly one admitted target.
fn served_endpoints(
    profile: &crate::live_reliability::profile::Register,
    targets: &rail::Targets,
) -> Result<std::collections::BTreeSet<String>, Issue> {
    let endpoints: std::collections::BTreeSet<String> = profile.endpoints.iter().cloned().collect();
    let served: Vec<&String> = targets.targets.iter().flat_map(|target| &target.endpoints).collect();
    let distinct: std::collections::BTreeSet<String> = served.iter().map(|endpoint| (*endpoint).clone()).collect();
    if endpoints.len() != profile.endpoints.len() || served.len() != distinct.len() || distinct != endpoints {
        return Err(Issue::Endpoints);
    }
    Ok(endpoints)
}

/// Teardown holds only with the terminal history event, the runner's VM teardown and the rail's own
/// teardown fact all present.
fn is_torn_down(campaign: &Campaign, events: &[serde_json::Value]) -> Result<bool, Issue> {
    let teardown: serde_json::Value = parse(&campaign.teardown)?;
    let rail_receipt: serde_json::Value = parse(&campaign.rail_receipt)?;
    let is_terminal = events.last().is_some_and(|event| event["kind"] == "lifecycle" && event["phase"] == "teardown");
    Ok(is_terminal && teardown["complete"] == true && rail_receipt["facts"]["teardown_complete"] == true)
}

/// The rail's own protocol-violation and history-issue facts must be present and empty: a protocol
/// breach the rail recorded as `info` must never import as bounded evidence.
// r[impl molten.testing.live_reliability_intake]
fn require_clean_rail(campaign: &Campaign) -> Result<(), Issue> {
    let rail_receipt: serde_json::Value = parse(&campaign.rail_receipt)?;
    let is_empty = |name: &str| rail_receipt["facts"][name].as_array().is_some_and(Vec::is_empty);
    if !is_empty("protocol_violations") || !is_empty("history_issues") {
        return Err(Issue::RailViolations);
    }
    Ok(())
}

fn parse<T: serde::de::DeserializeOwned>(bytes: &[u8]) -> Result<T, Issue> {
    serde_json::from_slice(bytes).map_err(|_| Issue::Malformed)
}

/// The rail's retained-file identity: BLAKE3 over the exact bytes.
fn digest(bytes: &[u8]) -> String {
    format!("blake3:{}", blake3::hash(bytes).to_hex())
}

#[path = "intake/effect.rs"]
mod effect;
pub use effect::is_disk_loss_record;

#[path = "intake/identity.rs"]
mod identity;

#[path = "intake/rail.rs"]
mod rail;

#[path = "intake/recovery.rs"]
mod recovery;

#[cfg(test)]
#[path = "intake/fixture.rs"]
pub(crate) mod fixture;

#[cfg(test)]
#[path = "intake/faults/mod.rs"]
mod faults;

#[cfg(test)]
#[path = "intake/fixturehistory.rs"]
mod fixturehistory;

#[cfg(test)]
#[path = "intake/tests.rs"]
mod tests;
