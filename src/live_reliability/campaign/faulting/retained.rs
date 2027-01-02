//! The retained campaign files in the shapes `molten reliability intake` binds: the rail profile,
//! targets, product profile, plan, source artifact, readiness observations, teardown and receipt.

/// Retained bytes whose digests bind the history before any operation runs.
pub struct Static {
    pub profile: Vec<u8>,
    pub targets: Vec<u8>,
    pub product_profile: Vec<u8>,
    pub plan: Vec<u8>,
    pub source_artifact: Vec<u8>,
    pub source_ref: String,
}

pub fn statics(
    admitted: &super::super::config::Admitted,
    plan: &crate::live_reliability::generator::OperationPlan,
    selected: Option<&super::super::faults::Selected>,
) -> Result<Static, super::super::Denial> {
    let config = &admitted.config;
    let encode = |value: &serde_json::Value| serde_json::to_vec_pretty(value).map_err(encoding);
    let faults: Vec<serde_json::Value> = selected.map(super::super::faults::Selected::rail_fault).into_iter().collect();
    let checker = &config.checker;
    let profile = encode(&serde_json::json!({"schema":"onixos.live-reliability-profile.v2",
        "profile_id":"molten-live-cohort","authority":{"grant_ref":"operator-root-ssh",
            "run_scope_id":config.run_id,"environment":config.environment},
        "checkers":[{"checker_id":config.checker_id,"executable_blake3":checker.executable_blake3,
            "executable_ref":checker.executable,"lane":"chaos_control_native","model_ref":"register",
            "outcome_semantics":"ok-fail-info-pending"}],
        "faults":faults,"non_claims":crate::live_reliability::intake::PROVIDER_NON_CLAIMS}))?;
    let targets = encode(&targets(config))?;
    let product_profile = serde_json::to_vec(&config.profile).map_err(encoding)?;
    let plan = serde_json::to_vec(plan).map_err(encoding)?;
    let source_artifact = encode(&serde_json::json!({"schema":"onixos.live-source-artifact.v1",
        "run_id":config.run_id,"build_ref":config.build_ref,
        "inventory_ref":format!("molten-raft-cohort:{}", config.environment),
        "profile":super::super::digest(&profile),"product_profile":super::super::digest(&product_profile),
        "product_executable":config.product_executable,"plan":super::super::digest(&plan),
        "checkers":[checker.executable_blake3]}))?;
    let source_ref = super::super::digest(&source_artifact);
    debug_assert!(!source_ref.is_empty());
    debug_assert!(!profile.is_empty());
    Ok(Static {
        profile,
        targets,
        product_profile,
        plan,
        source_artifact,
        source_ref,
    })
}

fn targets(config: &super::super::config::Selection) -> serde_json::Value {
    let targets: Vec<serde_json::Value> = config
        .hosts
        .iter()
        .map(|host| {
            serde_json::json!({"facts":{"node_id":host.node,"marker":"real_host",
            "capabilities":["ssh_process","ssh_network","ssh_host"]},"ssh_target":host.ssh,
            "service_unit":host.unit,"peer_address":host.peer_address,"endpoints":[host.endpoint],
            "state_root":host.state_root})
        })
        .collect();
    serde_json::json!({"controller_address":config.controller_address,"targets":targets})
}

fn encoding(error: serde_json::Error) -> super::super::Denial {
    super::super::Denial::new(format!("encoding:{error}"))
}

/// A member's `readiness-admission.json`, as `live-authority` writes it.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Admission {
    pub probe_public_key: String,
    pub state: crate::live_reliability::authority::ProbeState,
}

/// Readiness admissions keyed by node.
pub type Admissions = std::collections::BTreeMap<String, Admission>;

/// The grant-derived readiness admission of each of `hosts` that answers.
pub fn admissions(session: &super::super::effects::Session<'_>, hosts: &[super::super::config::Host]) -> Admissions {
    hosts
        .iter()
        .filter_map(|host| {
            let output = session.run(host, &super::super::actions::Action::ReadinessAdmission);
            let admission = serde_json::from_str(output.text()).ok().filter(|_| output.is_success())?;
            Some((host.node.clone(), admission))
        })
        .collect()
}

/// The admissions readiness verifies against after recovery: the setup admissions, with every
/// member a boot-cycle fault restarted read again, because its authority unit issued a fresh grant
/// at boot. A member whose admission no longer reads has none.
// r[impl molten.testing.live_cohort_boot_cycle_readiness]
pub fn readmitted(
    session: &super::super::effects::Session<'_>,
    setup: &Admissions,
    selected: Option<&super::super::faults::Selected>,
) -> Admissions {
    let Some(selected) = selected.filter(|selected| selected.is_boot_cycle()) else {
        return setup.clone();
    };
    let restarted = admissions(session, &selected.targets);
    let kept = setup.iter().filter(|(node, _)| !selected.targets.iter().any(|host| host.node == **node));
    kept.map(|(node, admission)| (node.clone(), admission.clone())).chain(restarted).collect()
}

/// `readiness/<node>.json` (`molten.live-readiness-observation.v2`) for every member whose current
/// readiness verified after recovery against its post-recovery admission. Each also states the
/// member's setup admission, so intake can bound what changed between the two.
pub fn readiness(
    session: &super::super::effects::Session<'_>,
    setup: &Admissions,
    admissions: &Admissions,
) -> std::collections::BTreeMap<String, Vec<u8>> {
    session
        .config()
        .hosts
        .iter()
        .filter_map(|host| {
            let admitted = (setup.get(&host.node)?, admissions.get(&host.node)?);
            Some((host.node.clone(), verified_readiness(session, host, admitted)?))
        })
        .collect()
}

/// One member's readiness observation, or `None` when it did not verify.
fn verified_readiness(
    session: &super::super::effects::Session<'_>,
    host: &super::super::config::Host,
    (setup, admission): (&Admission, &Admission),
) -> Option<Vec<u8>> {
    let config = session.config();
    let descriptor = serde_json::json!({"schema":"molten.coordination-endpoint.v1","node_id":host.node,
        "endpoint":host.endpoint,"run_id":config.cohort_run_id,"profile":config.profile});
    let descriptor = serde_json::to_vec(&descriptor).ok()?;
    let output = session.run(host, &super::super::actions::Action::VerifyReadiness { descriptor });
    let verified: crate::live_reliability::evidenceproof::ReadinessEvidence =
        serde_json::from_str(output.text()).ok().filter(|_| output.is_success())?;
    let document = serde_json::json!({"schema":"molten.live-readiness-observation.v2","node":host.node,
        "node_id":host.node,"endpoint":host.endpoint,"setup_admission":setup,"admission":admission,
        "challenge":verified.signed_probe.challenge,"verified":verified});
    serde_json::to_vec_pretty(&document).ok()
}

/// `teardown.json` and `live-receipt.json`. A real-host campaign tears down only its own fault
/// state; the cohort keeps serving.
pub fn closing(
    config: &super::super::config::Selection,
    facts: &Closing,
) -> Result<(Vec<u8>, Vec<u8>), super::super::Denial> {
    let teardown = serde_json::json!({"complete":facts.residual_free,"plan":"real-host-fault-state-cleanup",
        "residual_fault_tables_removed":facts.residual_free});
    let receipt = serde_json::json!({"schema":"onixos.live-reliability-receipt.v2","run_id":config.run_id,
        "facts":{"teardown_complete":facts.residual_free,"recovery_ready":facts.recovery_ready,
        "protocol_violations":facts.protocol_violations,"history_issues":facts.history_issues}});
    let encode = |value: &serde_json::Value| serde_json::to_vec_pretty(value).map_err(encoding);
    Ok((encode(&teardown)?, encode(&receipt)?))
}

pub struct Closing {
    pub residual_free: bool,
    pub recovery_ready: bool,
    pub protocol_violations: Vec<String>,
    pub history_issues: Vec<String>,
}
