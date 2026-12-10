use super::*;

// Textual part of `guestbundle`: the ordered admission pipeline. Identity, trust and consumer
// checks run before any retained observation is interpreted.

pub(super) fn decode<T: serde::de::DeserializeOwned>(text: &str) -> Result<T, ImportIssue> {
    super::admission::decode_bounded(text.as_bytes(), MAX_GUEST_MEMBER_BYTES)
}

pub(super) fn member<'a>(inputs: &'a GuestInputs, role: &str) -> Result<&'a str, ImportIssue> {
    inputs.members.get(role).map(String::as_str).ok_or(ImportIssue::Artifact)
}

pub(super) struct Identified {
    bundle: GuestExecutionBundle,
    sources: Vec<chaoscontrol_smr::observation::guest::GuestSource>,
    plan: chaoscontrol_smr::SmrWorkloadPlan,
    profile_ref: String,
    trust_ref: String,
    closure: identity::DeclaredSources,
}

/// Signatures under the policy's key, the bundle's claims and profiles, the trust record, the
/// declared-source binding to the expected closure, and the declared and re-measured artifacts.
pub(super) fn identify(expected: &ExpectedGuestExecution, inputs: &GuestInputs) -> Result<Identified, ImportIssue> {
    let (plan, profile_ref) = policy(expected)?;
    let key = sshsig::public_key(&expected.campaign_public_key)?;
    sshsig::verify(&key, SIGNATURE_NAMESPACE, inputs.trust.as_bytes(), &inputs.trust_signature)?;
    sshsig::verify(&key, SIGNATURE_NAMESPACE, inputs.bundle.as_bytes(), &inputs.bundle_signature)?;
    let bundle: GuestExecutionBundle = decode(&inputs.bundle)?;
    let trust: ExperimentalTrust = decode(&inputs.trust)?;
    let sources: Vec<chaoscontrol_smr::observation::guest::GuestSource> = decode(&inputs.sources)?;
    claims(&bundle)?;
    if bundle.profile_ref != profile_ref
        || bundle.workload_profile_ref != plan.profile_ref
        || bundle.boundary_ref != expected.boundary_ref
    {
        return Err(ImportIssue::Profile);
    }
    let trust_ref = identity::trust(&trust, &expected.campaign_id, &expected.campaign_public_key, &bundle.sources_ref)?;
    if trust_ref != bundle.trust_ref {
        return Err(ImportIssue::Trust);
    }
    let closure = identity::declared_sources(expected, inputs, &sources)?;
    if identity::execution_ref(&bundle.artifacts)? != bundle.execution_ref {
        return Err(ImportIssue::Artifact);
    }
    identity::members(&bundle, &inputs.members)?;
    Ok(Identified {
        bundle,
        sources,
        plan,
        profile_ref,
        trust_ref,
        closure,
    })
}

/// The bundle carries exactly the guest-execution class, its one claim and the producer's full
/// non-claim set; a missing non-claim is a promotion.
pub(super) fn claims(bundle: &GuestExecutionBundle) -> Result<(), ImportIssue> {
    if bundle.schema != BUNDLE_SCHEMA {
        return Err(ImportIssue::Schema);
    }
    let mut required: Vec<&str> = chaoscontrol_smr::observation::NON_CLAIMS
        .into_iter()
        .chain(TRUST_NON_CLAIMS)
        .chain(EXECUTION_NON_CLAIMS)
        .collect();
    required.sort_unstable();
    required.dedup();
    let actual: Vec<&str> = bundle.non_claims.iter().map(String::as_str).collect();
    let class = chaoscontrol_smr::observation::guest::EvidenceClass::GuestExecution;
    if bundle.evidence_class != class || bundle.claim != BUNDLE_CLAIM || actual != required {
        return Err(ImportIssue::Claim);
    }
    Ok(())
}

pub(super) fn admit(expected: &ExpectedGuestExecution, inputs: &GuestInputs) -> Result<Admitted, ImportIssue> {
    let identified = identify(expected, inputs)?;
    let config: RunConfig = decode(member(inputs, "run-config")?)?;
    let records: Vec<chaoscontrol_smr::observation::ProtocolObservation> = decode(member(inputs, "observations")?)?;
    let drains: Vec<chaoscontrol_smr::observation::Drain> = decode(member(inputs, "drains")?)?;
    let retained = RetainedRun {
        bundle: &identified.bundle,
        sources: &identified.sources,
        config: &config,
        records: &records,
        drains: &drains,
    };
    let observed = observer::completeness(expected, &config, &records, &drains)?;
    let schedule = identity::interpreted(&identified.bundle.artifacts, "fault-schedule")?;
    let run = observer::run(
        expected,
        &config,
        identified.closure.vcpus_per_guest,
        schedule.map(|artifact| artifact.name.as_str()),
    )?;
    let schedule = match schedule {
        Some(artifact) => Some((artifact.digest.as_str(), member(inputs, "fault-schedule")?)),
        None => None,
    };
    let faults =
        observer::faults(expected, &config, schedule, inputs.members.get("fault-outcomes").map(String::as_str))?;
    let (history, molten_violations) = history(expected, &identified, &retained)?;
    let replay = replay::classify(expected, &retained, &history, inputs.replay_verdict.as_deref())?;
    Ok(Admitted {
        profile_ref: identified.profile_ref,
        workload_profile_ref: identified.plan.profile_ref,
        trust_ref: identified.trust_ref,
        closure: identified.closure,
        bundle: identified.bundle,
        observer: observed,
        run,
        faults,
        history,
        molten_violations,
        replay,
    })
}

/// The producer's guest history, recomputed, must reproduce every signed ref; Molten's own chain
/// rules must reach the same verdict; and the verdict must be the expected one.
// r[impl molten.consensus.chaoscontrol_safety]
pub(super) fn history(
    expected: &ExpectedGuestExecution,
    identified: &Identified,
    retained: &RetainedRun,
) -> Result<(chaoscontrol_smr::HistoryReport, Vec<chain::MoltenViolation>), ImportIssue> {
    let bundle = retained.bundle;
    let (recomputed, chains) = chain::recompute(expected, &identified.plan, retained)?;
    if recomputed.sources_ref != bundle.sources_ref {
        return Err(ImportIssue::Source);
    }
    let history_ref = chaoscontrol_smr::history_report_ref(&recomputed.history).map_err(|_| ImportIssue::History)?;
    if recomputed.cohort_ref != bundle.cohort_ref
        || recomputed.oracle_ref != bundle.oracle_ref
        || history_ref != bundle.history_ref
    {
        return Err(ImportIssue::History);
    }
    chain::admit_records(expected, &identified.plan, &identified.profile_ref, retained.records, &chains)?;
    let violations = chain::molten_violations(&identified.plan, retained.records, &chains)?;
    if recomputed.history.verdict != bundle.verdict
        || chain::molten_verdict(&violations) != bundle.verdict
        || expected.verdict != bundle.verdict
    {
        return Err(ImportIssue::Verdict);
    }
    Ok((recomputed.history, violations))
}
