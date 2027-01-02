pub(in super::super) fn validate_native_preflight(
    actor: &super::super::model::ActorDecl,
    preflight: &super::super::model::observed::ExecutorPreflightEvidence,
) -> crate::failures::Result<()> {
    if preflight.artifact_ref.is_some() || !preflight.executor_receipts.is_empty() {
        return Err(crate::failures::Failure::invalid_harness(format!(
            "native executor preflight for actor {} must not carry artifact or review receipts",
            actor.id
        )));
    }
    super::super::vetting::clearance::require_executor_preflight_check(&preflight.checks, "native-local-executor")
}

pub(in super::super) fn validate_steel_preflight(
    actor: &super::super::model::ActorDecl,
    preflight: &super::super::model::observed::ExecutorPreflightEvidence,
    config: &super::super::model::SteelExecutorConfig,
) -> crate::failures::Result<()> {
    super::super::vetting::clearance::require_executor_preflight_check(&preflight.checks, "steel-source-ref-binding")?;
    super::super::vetting::clearance::require_executor_preflight_check(&preflight.checks, "steel-callable-review")?;
    super::super::vetting::clearance::require_executor_preflight_check(&preflight.checks, "steel-hostcall-contract")?;
    let source_ref = super::super::executors::sources::steel_source_ref(config)?;
    if preflight.artifact_ref.as_deref() != Some(source_ref.as_str()) {
        return Err(crate::failures::Failure::invalid_harness(format!(
            "Steel executor preflight source ref mismatch for actor {}",
            actor.id
        )));
    }
    let review = preflight.steel_review.as_ref().ok_or_else(|| {
        crate::failures::Failure::invalid_harness(format!(
            "Steel executor preflight missing review receipt for actor {}",
            actor.id
        ))
    })?;
    if review.source_ref != source_ref {
        return Err(crate::failures::Failure::invalid_harness(format!(
            "Steel review receipt source ref mismatch for actor {}",
            actor.id
        )));
    }
    if review.callable != config.callable {
        return Err(crate::failures::Failure::invalid_harness(format!(
            "Steel review receipt callable mismatch for actor {}",
            actor.id
        )));
    }
    if review.allowed_hostcalls != config.allowed_hostcalls || preflight.allowed_hostcalls != config.allowed_hostcalls {
        return Err(crate::failures::Failure::invalid_harness(format!(
            "Steel review receipt allowed hostcalls mismatch for actor {}",
            actor.id
        )));
    }
    debug_assert_eq!(review.source_ref, source_ref);
    debug_assert_eq!(review.callable, config.callable);
    Ok(())
}

pub(in super::super) fn validate_wasm_preflight(
    actor: &super::super::model::ActorDecl,
    preflight: &super::super::model::observed::ExecutorPreflightEvidence,
    config: &super::super::model::WasmExecutorConfig,
) -> crate::failures::Result<()> {
    super::super::vetting::clearance::require_executor_preflight_check(&preflight.checks, "wasm-module-ref-binding")?;
    super::super::vetting::clearance::require_executor_preflight_check(&preflight.checks, "wasmparser-inspection")?;
    super::super::vetting::clearance::require_executor_preflight_check(&preflight.checks, "wasm-deny-by-default-wasi")?;
    super::super::vetting::clearance::require_executor_preflight_check(&preflight.checks, "wasm-hostcall-contract")?;
    super::super::vetting::clearance::require_executor_preflight_check(&preflight.checks, "wit-interface-binding")?;
    let module_ref = super::super::executors::introspect::wasm_module_ref(config)?;
    if preflight.artifact_ref.as_deref() != Some(module_ref.as_str()) {
        return Err(crate::failures::Failure::invalid_harness(format!(
            "Wasm executor preflight module ref mismatch for actor {}",
            actor.id
        )));
    }
    let inspection = preflight.wasm_inspection.as_ref().ok_or_else(|| {
        crate::failures::Failure::invalid_harness(format!(
            "Wasm executor preflight missing inspection receipt for actor {}",
            actor.id
        ))
    })?;
    if inspection.module_ref != module_ref {
        return Err(crate::failures::Failure::invalid_harness(format!(
            "Wasm inspection receipt module ref mismatch for actor {}",
            actor.id
        )));
    }
    if inspection.wit_ref != super::super::executors::introspect::wasm_wit_ref(config)? {
        return Err(crate::failures::Failure::invalid_harness(format!(
            "Wasm inspection receipt WIT ref mismatch for actor {}",
            actor.id
        )));
    }
    if inspection.allowed_hostcalls != config.allowed_hostcalls
        || preflight.allowed_hostcalls != config.allowed_hostcalls
    {
        return Err(crate::failures::Failure::invalid_harness(format!(
            "Wasm inspection receipt allowed hostcalls mismatch for actor {}",
            actor.id
        )));
    }
    debug_assert_eq!(inspection.module_ref, module_ref);
    debug_assert_eq!(preflight.allowed_hostcalls, config.allowed_hostcalls);
    super::super::executors::introspect::validate_wasm_imports(
        &actor.id,
        &inspection.imports,
        &config.allowed_hostcalls,
    )
}

pub(in super::super) fn validate_adapter_preflight(
    actor: &super::super::model::ActorDecl,
    preflight: &super::super::model::observed::ExecutorPreflightEvidence,
    config: &super::super::model::AdapterExecutorConfig,
) -> crate::failures::Result<()> {
    super::super::vetting::clearance::require_executor_preflight_check(&preflight.checks, "adapter-manifest-binding")?;
    super::super::vetting::clearance::require_executor_preflight_check(
        &preflight.checks,
        "adapter-permission-binding",
    )?;
    super::super::vetting::clearance::require_executor_preflight_check(&preflight.checks, "adapter-transcript-replay")?;
    let manifest_ref = super::super::executors::sources::adapter_manifest_ref(config)?;
    if preflight.artifact_ref.as_deref() != Some(manifest_ref.as_str()) {
        return Err(crate::failures::Failure::invalid_harness(format!(
            "adapter executor preflight manifest ref mismatch for actor {}",
            actor.id
        )));
    }
    if preflight.allowed_hostcalls != config.allowed_hostcalls {
        return Err(crate::failures::Failure::invalid_harness(format!(
            "adapter executor preflight allowed hostcalls mismatch for actor {}",
            actor.id
        )));
    }
    debug_assert_eq!(preflight.artifact_ref.as_deref(), Some(manifest_ref.as_str()));
    debug_assert_eq!(preflight.allowed_hostcalls, config.allowed_hostcalls);
    Ok(())
}

pub(in super::super) fn validate_remote_preflight(
    actor: &super::super::model::ActorDecl,
    preflight: &super::super::model::observed::ExecutorPreflightEvidence,
    config: &super::super::model::RemoteProxyExecutorConfig,
) -> crate::failures::Result<()> {
    super::super::vetting::clearance::require_executor_preflight_check(&preflight.checks, "remote-peer-binding")?;
    super::super::vetting::clearance::require_executor_preflight_check(&preflight.checks, "remote-contract-binding")?;
    super::super::vetting::clearance::require_executor_preflight_check(&preflight.checks, "remote-transcript-replay")?;
    let endpoint_ref = super::super::executors::sources::remote_proxy_endpoint_ref(config)?;
    if preflight.artifact_ref.as_deref() != Some(endpoint_ref.as_str()) {
        return Err(crate::failures::Failure::invalid_harness(format!(
            "remote-proxy executor preflight endpoint ref mismatch for actor {}",
            actor.id
        )));
    }
    if preflight.allowed_hostcalls != config.allowed_hostcalls {
        return Err(crate::failures::Failure::invalid_harness(format!(
            "remote-proxy executor preflight allowed hostcalls mismatch for actor {}",
            actor.id
        )));
    }
    Ok(())
}
