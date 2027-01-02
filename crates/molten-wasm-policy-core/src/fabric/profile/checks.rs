//! Fail-closed validation checks for `molten.wasm.component.fabric.v1` exports and
//! unchanged-inactive `molten.wasm.component.effects.v1` snapshots.
// r[impl molten.wasm_component.admitted_fabric_effect_world]

/// Validates that `molten.wasm.component.effects.v1` remains strictly inactive and WASI-free.
pub fn validate_effects_v1_inactive(snapshot: &super::EffectsV1Snapshot) -> crate::fabric::Result<()> {
    if snapshot.profile_id != crate::component::profile::HOST_PROFILE_ID {
        return Err(crate::fabric::Denial::new(
            crate::fabric::DenialClass::InvalidProfile,
            "effects.v1 contract snapshot profile_id drifted",
        ));
    }
    if snapshot.execution_admitted {
        return Err(crate::fabric::Denial::new(
            crate::fabric::DenialClass::InvalidProfile,
            "molten.wasm.component.effects.v1 must retain execution_admitted = false",
        ));
    }
    if !snapshot.allowed_wasi_interfaces.is_empty() {
        return Err(crate::fabric::Denial::new(
            crate::fabric::DenialClass::AmbientWasiDenied,
            "molten.wasm.component.effects.v1 must not admit WASI interfaces",
        ));
    }
    debug_assert!(!snapshot.execution_admitted);
    debug_assert!(snapshot.allowed_wasi_interfaces.is_empty());
    Ok(())
}

/// Admits one decoded Nickel export for `molten.wasm.component.fabric.v1`.
pub fn validate_export(exported: &super::Export) -> crate::fabric::Result<()> {
    if exported.schema_id != crate::fabric::PROFILE_SCHEMA
        || exported.schema_version != crate::fabric::PROFILE_SCHEMA_VERSION
        || exported.source_language != crate::fabric::PROFILE_SOURCE_LANGUAGE
    {
        return Err(crate::fabric::Denial::new(
            crate::fabric::DenialClass::InvalidProfile,
            "fabric profile export header does not match reviewed Nickel contract",
        ));
    }
    validate_runtime(&exported.profile)
}

/// Validates every cohort, WIT, import, budget-tier, capability-matrix, and safety invariant
/// of a decoded `molten.wasm.component.fabric.v1` profile.
pub fn validate_runtime(profile: &super::Runtime) -> crate::fabric::Result<()> {
    validate_identity_and_surface(profile)?;
    validate_budget_tiers(&profile.budget_tiers)?;
    validate_capability_matrix(&profile.capability_matrix)?;
    validate_safety_and_non_claims(profile)
}

fn validate_identity_and_surface(profile: &super::Runtime) -> crate::fabric::Result<()> {
    let is_identity_valid = profile.profile_id == crate::fabric::PROFILE_ID
        && profile.execution_admitted
        && profile.evidence_scope == crate::component::model::EvidenceScope::Production
        && profile.runtime_strategy == crate::component::profile::COMPONENT_RUNTIME_STRATEGY
        && profile.toolchain.wasmtime == crate::component::profile::COMPONENT_WASMTIME_VERSION
        && profile.wit.package == crate::fabric::WIT_PACKAGE
        && profile.wit.world == crate::fabric::WIT_WORLD
        && profile.wit.source_ref == crate::fabric::WIT_SOURCE_REF
        && profile.base_resources.max_preserves_depth == crate::fabric::MAX_PRESERVES_DEPTH
        && profile.base_resources.max_preserves_nodes == crate::fabric::MAX_PRESERVES_NODES;
    if !is_identity_valid {
        return Err(crate::fabric::Denial::new(
            crate::fabric::DenialClass::InvalidProfile,
            "fabric profile identity, toolchain, WIT cohort, or Preserves bounds drifted",
        ));
    }
    if !profile.allowed_wasi_interfaces.is_empty() {
        return Err(crate::fabric::Denial::new(
            crate::fabric::DenialClass::AmbientWasiDenied,
            "fabric profile must not admit any WASI interface",
        ));
    }
    crate::fabric::capabilities::validate_imports(&profile.allowed_imports)?;
    let is_imports_exact = profile.allowed_imports.len() == crate::fabric::ALLOWED_IMPORTS.len()
        && profile
            .allowed_imports
            .iter()
            .zip(crate::fabric::ALLOWED_IMPORTS.iter())
            .all(|(actual, expected)| actual == expected);
    let is_exports_exact = profile.allowed_exports.len() == crate::fabric::ALLOWED_EXPORTS.len()
        && profile
            .allowed_exports
            .iter()
            .zip(crate::fabric::ALLOWED_EXPORTS.iter())
            .all(|(actual, expected)| actual == expected);
    if !is_imports_exact || !is_exports_exact {
        return Err(crate::fabric::Denial::new(
            crate::fabric::DenialClass::InvalidImportSurface,
            "fabric profile imports/exports differ from closed aspen:fabric@1.0.0 surface",
        ));
    }
    debug_assert!(is_identity_valid);
    debug_assert!(profile.allowed_wasi_interfaces.is_empty());
    Ok(())
}

fn validate_budget_tiers(tiers: &super::BudgetTiers) -> crate::fabric::Result<()> {
    check_tier(&tiers.micro_callback, crate::fabric::budget::Tier::MicroCallback)?;
    check_tier(&tiers.actor_turn, crate::fabric::budget::Tier::ActorTurn)?;
    check_tier(&tiers.service_handler, crate::fabric::budget::Tier::ServiceHandler)
}

fn check_tier(spec: &super::BudgetTierSpec, tier: crate::fabric::budget::Tier) -> crate::fabric::Result<()> {
    let expected = tier.limits();
    let is_matching = spec.tier_id == tier.as_str()
        && spec.fuel == expected.max_fuel
        && spec.max_memory_bytes == expected.max_memory_bytes
        && spec.max_single_hostcall_bytes == expected.max_single_hostcall_bytes
        && spec.max_cumulative_hostcall_bytes == expected.max_cumulative_hostcall_bytes
        && spec.max_hostcalls_per_turn == expected.max_hostcalls_per_turn
        && spec.epoch_deadline_ticks == expected.epoch_deadline_ticks
        && spec.epoch_tick_interval_ms == expected.epoch_tick_interval_ms
        && spec.host_future_deadline_ms == expected.host_future_deadline_ms
        && spec.host_cleanup_deadline_ms == expected.host_cleanup_deadline_ms;
    if !is_matching {
        return Err(crate::fabric::Denial::new(
            crate::fabric::DenialClass::InvalidBudget,
            alloc::format!("budget tier {} drifted from reviewed ceilings", tier.as_str()),
        ));
    }
    debug_assert_eq!(spec.tier_id, tier.as_str());
    debug_assert_eq!(spec.fuel, expected.max_fuel);
    expected.validate()
}

fn validate_capability_matrix(specs: &[super::CapabilitySpec]) -> crate::fabric::Result<()> {
    if specs.len() != crate::fabric::operations::Operation::ALL.len() {
        return Err(crate::fabric::Denial::new(
            crate::fabric::DenialClass::InvalidProfile,
            "fabric capability matrix entry count does not match closed 17-operation table",
        ));
    }
    for (spec, operation) in specs.iter().zip(crate::fabric::operations::Operation::ALL.iter()) {
        let iface = operation.interface();
        let is_exact = spec.interface == iface.as_str()
            && spec.wit_import == iface.wit_import()
            && spec.effect_id == operation.effect_id()
            && spec.ucan_ability == operation.ucan_ability()
            && spec.resource_prefix == iface.resource_prefix()
            && spec.is_effectful == operation.is_effectful();
        if !is_exact {
            return Err(crate::fabric::Denial::new(
                crate::fabric::DenialClass::InvalidProfile,
                alloc::format!("capability matrix entry for {} drifted", operation.effect_id()),
            ));
        }
    }
    debug_assert_eq!(specs.len(), crate::fabric::operations::Operation::ALL.len());
    debug_assert!(!specs.is_empty());
    Ok(())
}

fn validate_safety_and_non_claims(profile: &super::Runtime) -> crate::fabric::Result<()> {
    let inv = &profile.safety_invariants;
    let is_safe = inv.independent_host_future_cancellation_owner
        && inv.reservation_persisted_before_effect
        && inv.outcome_persisted_before_replay
        && inv.poison_session_on_post_reservation_failure
        && !inv.silent_retry_permitted
        && inv.offline_replay_live_adapters == 0
        && inv.offline_replay_authority_grants == 0;
    if !is_safe {
        return Err(crate::fabric::Denial::new(
            crate::fabric::DenialClass::InvalidProfile,
            "fabric profile safety invariants are weakened",
        ));
    }
    let has_inputs = profile.required_current_inputs.len() == crate::fabric::REQUIRED_CURRENT_INPUTS.len()
        && profile
            .required_current_inputs
            .iter()
            .zip(crate::fabric::REQUIRED_CURRENT_INPUTS.iter())
            .all(|(actual, expected)| actual == expected);
    let has_non_claims = profile.non_claims.len() == crate::fabric::NON_CLAIMS.len()
        && profile
            .non_claims
            .iter()
            .zip(crate::fabric::NON_CLAIMS.iter())
            .all(|(actual, expected)| actual == expected);
    if !has_inputs || !has_non_claims {
        return Err(crate::fabric::Denial::new(
            crate::fabric::DenialClass::InvalidProfile,
            "fabric profile required inputs or non-claims drifted",
        ));
    }
    debug_assert!(is_safe);
    debug_assert!(has_non_claims);
    Ok(())
}
