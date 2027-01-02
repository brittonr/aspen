//! Selected profile refs and effective transport settings.

pub(in super::super) fn selected_topology_profile_ref<'a>(
    input: &'a super::super::vocabulary::offers::ControlLiveSendInput<'a>,
) -> Option<&'a str> {
    input.topology_profile.map(|profile| profile.profile_ref)
}

pub(in super::super) fn selected_transport_profile_ref<'a>(
    input: &'a super::super::vocabulary::offers::ControlLiveSendInput<'a>,
) -> Option<&'a str> {
    input.transport_profile.map(|profile| profile.profile_ref)
}

pub(in super::super) fn effective_live_send_max_attempts(
    input: &super::super::vocabulary::offers::ControlLiveSendInput<'_>,
) -> u64 {
    input.transport_profile.map_or(input.max_attempts, |profile| profile.max_attempts)
}

pub(in super::super) fn effective_live_send_join_timeout_ms(
    input: &super::super::vocabulary::offers::ControlLiveSendInput<'_>,
) -> u64 {
    input.transport_profile.map_or(input.join_timeout_ms, |profile| profile.join_timeout_ms)
}

pub(in super::super) fn selected_apply_topology_profile_ref<'a>(
    input: &'a super::super::vocabulary::bundling::ControlLiveWorkflowBundleApplyInput<'a>,
) -> Option<&'a str> {
    input.topology_profile.map(|profile| profile.profile_ref)
}

pub(in super::super) fn selected_apply_transport_profile_ref<'a>(
    input: &'a super::super::vocabulary::bundling::ControlLiveWorkflowBundleApplyInput<'a>,
) -> Option<&'a str> {
    input.transport_profile.map(|profile| profile.profile_ref)
}

pub(in super::super) fn effective_live_apply_max_attempts(
    input: &super::super::vocabulary::bundling::ControlLiveWorkflowBundleApplyInput<'_>,
) -> u64 {
    input.transport_profile.map_or(input.max_attempts, |profile| profile.max_attempts)
}

pub(in super::super) fn effective_live_apply_join_timeout_ms(
    input: &super::super::vocabulary::bundling::ControlLiveWorkflowBundleApplyInput<'_>,
) -> u64 {
    input.transport_profile.map_or(input.join_timeout_ms, |profile| profile.join_timeout_ms)
}

pub(in super::super) fn live_profile_ref_records(
    topology_profile_ref: Option<&str>,
    transport_profile_ref: Option<&str>,
) -> preserves::IOValue {
    let caveat = if topology_profile_ref.is_none() && transport_profile_ref.is_none() {
        "explicit-flags-no-profile"
    } else {
        "reviewed-live-profile-input"
    };
    crate::codec::record("live-profiles", vec![
        crate::codec::record("topology", vec![super::super::records::fields::optional_string(topology_profile_ref)]),
        crate::codec::record("transport", vec![super::super::records::fields::optional_string(transport_profile_ref)]),
        crate::codec::record("caveat", vec![crate::codec::string(caveat)]),
    ])
}

pub(in super::super) struct EffectiveTransportTiming {
    pub(in super::super) max_attempts: u64,
    pub(in super::super) join_timeout_ms: u64,
}

pub(in super::super) fn live_effective_transport_record(timing: EffectiveTransportTiming) -> preserves::IOValue {
    crate::codec::record("effective-transport", vec![
        crate::codec::record("max-attempts", vec![crate::codec::string(timing.max_attempts.to_string())]),
        crate::codec::record("join-timeout-ms", vec![crate::codec::string(timing.join_timeout_ms.to_string())]),
    ])
}

pub(in super::super) fn live_effective_transport_optional_record(
    max_attempts: Option<u64>,
    join_timeout_ms: Option<u64>,
) -> preserves::IOValue {
    crate::codec::record("effective-transport", vec![
        crate::codec::record("max-attempts", vec![super::super::records::fields::optional_string(
            max_attempts.as_ref().map(ToString::to_string).as_deref(),
        )]),
        crate::codec::record("join-timeout-ms", vec![super::super::records::fields::optional_string(
            join_timeout_ms.as_ref().map(ToString::to_string).as_deref(),
        )]),
    ])
}
