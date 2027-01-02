//! A workload run re-judged from its retained files: the `live-reliability/` tree and the
//! operator's `import-inputs/` rebuild the intake, every member's signed readiness proof is
//! authenticated against its declared probe key and the challenge the bundle expects of it, and
//! the conversion re-runs the import. The checker is not executed again: its retained report is
//! bound to the retained history by the semantic history id and both canonical refs, exactly as
//! the live import bound them.

type Issue = super::Issue;
type Retained = super::Retained;
type RunKind = super::RunKind;
type Conversion = crate::live_reliability::intake::Conversion;

/// The campaign tree `molten reliability campaign` retains for `molten reliability intake`.
const TREE: &str = "live-reliability/";
const IMPORT_INPUTS: [&str; 3] = [
    "import-inputs/fault.json",
    "import-inputs/checker.json",
    "import-inputs/identities.json",
];
/// The tree's fixed files, in intake order.
const NAMED: [&str; 8] = [
    "profile.json",
    "targets.json",
    "product-profile.json",
    "operation-plan.json",
    "source-artifact.json",
    "history.json",
    "live-receipt.json",
    "teardown.json",
];
/// The tree's per-checker, per-fault and per-node files: `<prefix><key>.json`.
const LISTED: [&str; 3] = ["report-", "effects/", "readiness/"];
const BOUNDED_VALID: &str = "bounded-valid";

/// The rail profile's authority: the run it scopes and the environment it ran in.
#[derive(serde::Deserialize)]
struct Rail {
    authority: Authority,
}

#[derive(serde::Deserialize)]
struct Authority {
    run_scope_id: String,
    environment: Option<String>,
}

/// The files intake and import read; nothing else of a workload run is re-read.
pub(super) fn is_judged(path: &str) -> bool {
    let in_tree = |name: &str| {
        NAMED.contains(&name) || LISTED.iter().any(|prefix| listed_key(PrefixedName { name, prefix }).is_some())
    };
    IMPORT_INPUTS.contains(&path) || path.strip_prefix(TREE).is_some_and(in_tree)
}

/// Bounded-valid on the selected fault, the bundle's environment and binding and the declared
/// members' keys, or the first way it is not.
// r[impl molten.fabric_consistency.production_evidence_content]
pub(super) fn check(run: &super::Run<'_>, mut retained: Retained) -> Result<RunKind, Issue> {
    let operator = operator(&retained)?;
    let super::super::super::config::Scenario::Workload { fault } = &run.config().scenario else {
        return Err(Issue::ScenarioConflict);
    };
    if *fault != operator.fault {
        return Err(Issue::Selection);
    }
    let rail: Rail = super::parsed(&retained, &format!("{TREE}profile.json"))?;
    run.identity(&rail.authority.run_scope_id)?;
    if rail.authority.environment.as_deref() != Some(run.input.environment.as_str()) {
        return Err(Issue::RunEnvironment);
    }
    let kind = RunKind::of_mechanism(&operator.fault.fault);
    let rebuilt = tree(&mut retained)?;
    let mut conversion = crate::live_reliability::intake::convert(&rebuilt, &operator).map_err(|_| Issue::Intake)?;
    authenticate(run, &mut conversion)?;
    let receipt = import(conversion, &operator)?;
    if receipt.status != BOUNDED_VALID {
        return Err(Issue::NotBoundedValid);
    }
    debug_assert_eq!(receipt.status, BOUNDED_VALID);
    debug_assert_eq!(rail.authority.run_scope_id, run.run_id);
    Ok(kind)
}

/// Every declared member's readiness proof, verified under its declared probe key against the
/// challenge the bundle expects of it: its declared node id and endpoint and the bundle's startup
/// source binding. The import then judges each proof against that key and challenge, never the
/// key or challenge its retained observation states. The nonce and the startup and health refs
/// are the member's own (its verifier draws the nonce): signed by its declared key, not chosen by
/// the bundle.
// r[impl molten.fabric_consistency.production_evidence_keys]
fn authenticate(run: &super::Run<'_>, conversion: &mut Conversion) -> Result<(), Issue> {
    let observed = &conversion.observed.readiness;
    if !observed.keys().eq(run.endpoints().iter()) {
        return Err(Issue::Readiness);
    }
    for host in &run.declaration.hosts {
        let endpoint = host.endpoint();
        let proof = observed.get(&endpoint).ok_or(Issue::Readiness)?;
        if proof.source_binding_ref != run.input.binding_ref {
            return Err(Issue::RunBinding);
        }
        let challenge = crate::live_reliability::authority::Challenge {
            nonce: proof.signed_probe.challenge.nonce,
            node_id: host.node_id.clone(),
            endpoint: endpoint.clone(),
            source_binding_ref: run.input.binding_ref.clone(),
            startup_ref: proof.startup_ref.clone(),
            health_ref: proof.health_ref.clone(),
        };
        crate::live_reliability::authority::verify_peer_probe(&host.probe_public_key, &proof.signed_probe, &challenge)
            .map_err(|_| Issue::Readiness)?;
        let expected = conversion.expected.readiness.get_mut(&endpoint).ok_or(Issue::Readiness)?;
        expected.probe_public_key.clone_from(&host.probe_public_key);
        expected.challenge = challenge;
    }
    debug_assert_eq!(conversion.observed.readiness.len(), run.declaration.hosts.len());
    debug_assert!(!run.input.binding_ref.is_empty());
    Ok(())
}

/// The fault policy, checker pin and identities the operator imported the run with.
fn operator(retained: &Retained) -> Result<crate::live_reliability::intake::Operator, Issue> {
    let [fault, checker, identities] = IMPORT_INPUTS;
    Ok(crate::live_reliability::intake::Operator {
        fault: super::parsed(retained, fault)?,
        checker: super::parsed(retained, checker)?,
        reference_checker: None,
        identities: super::parsed(retained, identities)?,
    })
}

/// The retained campaign under its intake names, moved out of the run's files.
fn tree(retained: &mut Retained) -> Result<crate::live_reliability::intake::Campaign, Issue> {
    let mut named = NAMED.map(|name| retained.remove(&format!("{TREE}{name}")));
    let mut file = |index: usize| named[index].take().ok_or(Issue::RunContent);
    let (profile, targets, product_profile, plan) = (file(0)?, file(1)?, file(2)?, file(3)?);
    let (source_artifact, history, rail_receipt, teardown) = (file(4)?, file(5)?, file(6)?, file(7)?);
    let [reports, effects, readiness] = LISTED.map(|prefix| listed(retained, &format!("{TREE}{prefix}")));
    debug_assert!(!profile.is_empty());
    debug_assert!(!history.is_empty());
    Ok(crate::live_reliability::intake::Campaign {
        profile,
        targets,
        product_profile,
        plan,
        source_artifact,
        history,
        rail_receipt,
        teardown,
        reports,
        effects,
        readiness,
    })
}

struct PrefixedName<'a> {
    name: &'a str,
    prefix: &'a str,
}

/// The `<key>` of `name` when it is `<prefix><key>.json` with no further directory.
fn listed_key<'a>(input: PrefixedName<'a>) -> Option<&'a str> {
    input.name.strip_prefix(input.prefix)?.strip_suffix(".json").filter(|key| !key.contains('/'))
}

/// Every `<prefix><key>.json` directly under `prefix`, keyed by `<key>`.
fn listed(retained: &mut Retained, prefix: &str) -> std::collections::BTreeMap<String, Vec<u8>> {
    let names: Vec<String> = retained
        .range(prefix.to_owned()..)
        .map(|(name, _)| name)
        .take_while(|name| name.starts_with(prefix))
        .filter(|name| listed_key(PrefixedName { name, prefix }).is_some())
        .cloned()
        .collect();
    names
        .into_iter()
        .filter_map(|name| {
            let key = listed_key(PrefixedName { name: &name, prefix })?.to_owned();
            retained.remove(&name).map(|bytes| (key, bytes))
        })
        .collect()
}

/// Re-runs the import over the intake's conversion with the run's retained checker report.
fn import(
    conversion: Conversion,
    operator: &crate::live_reliability::intake::Operator,
) -> Result<crate::live_reliability::evidence::ExternalReceipt, Issue> {
    let document = conversion.expected;
    let observed = conversion.observed;
    let reference =
        |value: &serde_json::Value| crate::live_reliability::evidence::document_ref(value).map_err(|_| Issue::Import);
    let checked = crate::live_reliability::checker::CheckedReport {
        history_ref: reference(&observed.history)?,
        report_ref: reference(&observed.report)?,
        checker_ref: operator.checker.checker_ref.clone(),
        executable_blake3: operator.checker.executable_blake3.clone(),
        report: observed.report.clone(),
    };
    let expected = crate::live_reliability::evidence::Expected {
        admitted: crate::live_reliability::profile::admit(&document.profile).map_err(|_| Issue::Import)?,
        plan: document.plan,
        fault: crate::live_reliability::evidence::ExpectedFault {
            profile: document.fault.profile,
            effect_ref: document.fault.effect_ref,
        },
        identities: document.identities,
        endpoints: document.endpoints,
        max_events: document.max_events,
        max_witness_bytes: document.max_witness_bytes,
        max_recovery_ms: document.max_recovery_ms,
        checked,
        reference_checked: None,
        readiness: document.readiness,
    };
    debug_assert!(!expected.checked.history_ref.is_empty());
    debug_assert!(!expected.checked.report_ref.is_empty());
    crate::live_reliability::evidence::import(&expected, &observed).map_err(|_| Issue::Import)
}
