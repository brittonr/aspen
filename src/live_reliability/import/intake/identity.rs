//! Checker report selection and the identity map: derived from retained bytes and Molten's own
//! canonical references, plus the operator's closed set.

/// The primary (and optional reference) report the rail retained for the operator's pinned images.
pub(super) fn reports(
    campaign: &super::Campaign,
    parsed: &super::Parsed,
    operator: &super::Operator,
) -> Result<(serde_json::Value, Option<serde_json::Value>), super::Issue> {
    let primary = retained_report(campaign, parsed, &operator.checker)?;
    let Some(reference) = &operator.reference_checker else {
        return Ok((primary.1, None));
    };
    let reference = retained_report(campaign, parsed, reference)?;
    if reference.0 == primary.0 {
        return Err(super::Issue::Checker);
    }
    Ok((primary.1, Some(reference.1)))
}

fn retained_report<'a>(
    campaign: &super::Campaign,
    parsed: &'a super::Parsed,
    checker: &crate::live_reliability::checker::Admitted,
) -> Result<(&'a str, serde_json::Value), super::Issue> {
    let mut pinned = parsed.rail.checkers.iter().filter(|pin| pin.executable_blake3 == checker.executable_blake3);
    let (Some(pin), None) = (pinned.next(), pinned.next()) else {
        return Err(super::Issue::Checker);
    };
    if !parsed.source.checkers.contains(&pin.executable_blake3) {
        return Err(super::Issue::Checker);
    }
    let bytes = campaign.reports.get(&pin.checker_id).ok_or(super::Issue::Checker)?;
    Ok((pin.checker_id.as_str(), super::parse(bytes)?))
}

/// Derived identities plus the operator's closed set; `artifact` must be the product executable
/// the rail measured.
pub(super) fn identities(
    parsed: &super::Parsed,
    operator: &super::Operator,
) -> Result<std::collections::BTreeMap<String, String>, super::Issue> {
    let supplied: std::collections::BTreeSet<&str> = operator.identities.keys().map(String::as_str).collect();
    if supplied != super::OPERATOR_IDENTITIES.into_iter().collect()
        || !operator.identities.values().all(|value| crate::live_reliability::checker::reference(value))
        || operator.identities["artifact"] != parsed.source.product_executable
    {
        return Err(super::Issue::OperatorIdentity);
    }
    let profile = parsed.admitted.profile();
    let plan_ref = crate::live_reliability::profile::canonical_ref(&parsed.plan).map_err(|_| super::Issue::Plan)?;
    let history_ref =
        crate::live_reliability::evidence::document_ref(&parsed.history).map_err(|_| super::Issue::Malformed)?;
    let reference = operator.reference_checker.as_ref().map(|reference| reference.checker_ref.clone());
    let derived = [
        ("profile", Some(parsed.admitted.profile_ref().to_owned())),
        ("plan", Some(plan_ref)),
        ("generator", Some(profile.generator_ref.clone())),
        ("adapter", Some(profile.adapter_ref.clone())),
        ("model", Some(profile.model_ref.clone())),
        ("checker", Some(operator.checker.checker_ref.clone())),
        ("semantic-history", Some(history_ref)),
        ("source", Some(parsed.source_ref.clone())),
        ("onixos-live-reliability", Some(parsed.source.profile.clone())),
        ("cluster", Some(parsed.cluster_ref.clone())),
        ("reference-checker", reference),
    ];
    let derived = derived.into_iter().filter_map(|(key, value)| value.map(|value| (key.to_owned(), value)));
    let all: std::collections::BTreeMap<String, String> =
        operator.identities.clone().into_iter().chain(derived).collect();
    debug_assert!(all.contains_key("profile"));
    debug_assert!(all.contains_key("semantic-history"));
    Ok(all)
}
