//! A workload run re-judged from its retained files: the `live-reliability/` tree and the
//! operator's `import-inputs/` rebuild the intake, and its conversion re-runs the import. The
//! checker is not executed again: its retained report is bound to the retained history by the
//! semantic history id and both canonical refs, exactly as the live import bound them.

type Issue = super::Issue;
type Retained = super::Retained;
type RunKind = super::RunKind;

/// The campaign tree `molten reliability campaign` retains for `molten reliability intake`.
const TREE: &str = "live-reliability/";
const IMPORT_INPUTS: &str = "import-inputs/";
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

/// Bounded-valid on the bundle's environment and binding, or the first way it is not.
// r[impl molten.fabric_consistency.production_evidence_content]
pub(super) fn check(run: &super::Run<'_>, mut retained: Retained) -> Result<RunKind, Issue> {
    let operator = operator(&retained)?;
    let rail: Rail = super::parsed(&retained, &format!("{TREE}profile.json"))?;
    run.identity(&rail.authority.run_scope_id)?;
    if rail.authority.environment.as_deref() != Some(run.input.environment.as_str()) {
        return Err(Issue::RunEnvironment);
    }
    let kind = RunKind::of_mechanism(&operator.fault.fault);
    let rebuilt = tree(&mut retained)?;
    let conversion = crate::live_reliability::intake::convert(&rebuilt, &operator).map_err(|_| Issue::Intake)?;
    let is_bound = !conversion.observed.readiness.is_empty()
        && conversion
            .observed
            .readiness
            .values()
            .all(|proof| proof.source_binding_ref == run.input.binding_ref);
    if !is_bound {
        return Err(Issue::RunBinding);
    }
    let receipt = import(conversion, &operator)?;
    if receipt.status != BOUNDED_VALID {
        return Err(Issue::NotBoundedValid);
    }
    Ok(kind)
}

/// The fault policy, checker pin and identities the operator imported the run with.
fn operator(retained: &Retained) -> Result<crate::live_reliability::intake::Operator, Issue> {
    Ok(crate::live_reliability::intake::Operator {
        fault: super::parsed(retained, &format!("{IMPORT_INPUTS}fault.json"))?,
        checker: super::parsed(retained, &format!("{IMPORT_INPUTS}checker.json"))?,
        reference_checker: None,
        identities: super::parsed(retained, &format!("{IMPORT_INPUTS}identities.json"))?,
    })
}

/// The retained campaign under its intake names, moved out of the run's files.
fn tree(retained: &mut Retained) -> Result<crate::live_reliability::intake::Campaign, Issue> {
    let mut file = |name: &str| retained.remove(&format!("{TREE}{name}")).ok_or(Issue::RunContent);
    let (profile, targets, product_profile) =
        (file("profile.json")?, file("targets.json")?, file("product-profile.json")?);
    let (plan, source_artifact, history) =
        (file("operation-plan.json")?, file("source-artifact.json")?, file("history.json")?);
    let (rail_receipt, teardown) = (file("live-receipt.json")?, file("teardown.json")?);
    Ok(crate::live_reliability::intake::Campaign {
        profile,
        targets,
        product_profile,
        plan,
        source_artifact,
        history,
        rail_receipt,
        teardown,
        reports: listed(retained, &format!("{TREE}report-")),
        effects: listed(retained, &format!("{TREE}effects/")),
        readiness: listed(retained, &format!("{TREE}readiness/")),
    })
}

/// Every `<prefix><key>.json` directly under `prefix`, keyed by `<key>`.
fn listed(retained: &mut Retained, prefix: &str) -> std::collections::BTreeMap<String, Vec<u8>> {
    let names: Vec<String> = retained
        .range(prefix.to_owned()..)
        .map(|(name, _)| name)
        .take_while(|name| name.starts_with(prefix))
        .filter(|name| name[prefix.len()..].strip_suffix(".json").is_some_and(|key| !key.contains('/')))
        .cloned()
        .collect();
    names
        .into_iter()
        .filter_map(|name| {
            let key = name[prefix.len()..name.len() - ".json".len()].to_owned();
            retained.remove(&name).map(|bytes| (key, bytes))
        })
        .collect()
}

/// Re-runs the import over the intake's conversion with the run's retained checker report.
fn import(
    conversion: crate::live_reliability::intake::Conversion,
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
    crate::live_reliability::evidence::import(&expected, &observed).map_err(|_| Issue::Import)
}
