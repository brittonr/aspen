pub fn executor_preflights_value(suite: &super::super::model::Suite) -> crate::failures::Result<preserves::IOValue> {
    validate_executor_preflight_inputs(suite)?;
    Ok(crate::codec::record("executor-preflights-v1", vec![
        crate::codec::string(crate::codec::HARNESS_EXECUTOR_PREFLIGHTS_SCHEMA),
        crate::codec::sequence(
            suite
                .actors
                .iter()
                .map(|actor| executor_preflight_value(actor, &allowed_hostcalls_for_actor(suite, actor)))
                .collect::<crate::failures::Result<Vec<_>>>()?,
        ),
    ]))
}

pub fn validate_executor_preflight_inputs(suite: &super::super::model::Suite) -> crate::failures::Result<()> {
    for actor in &suite.actors {
        match (&actor.kind, &actor.executor) {
            (super::super::model::ActorKind::Native, None) => {}
            (super::super::model::ActorKind::Native, Some(_)) => {
                return Err(crate::failures::Failure::invalid_harness(format!(
                    "native actor {} must not declare non-native executor preflight fixture",
                    actor.id
                )));
            }
            (super::super::model::ActorKind::Steel, Some(super::super::model::ActorExecutorConfig::Steel(config))) => {
                super::super::executors::sources::validate_steel_executor_config(&actor.id, config)?;
                validate_required_hostcalls_allowed(suite, actor, &config.allowed_hostcalls, "Steel")?;
            }
            (super::super::model::ActorKind::Wasm, Some(super::super::model::ActorExecutorConfig::Wasm(config))) => {
                super::super::executors::introspect::validate_wasm_executor_config(&actor.id, config)?;
                validate_required_hostcalls_allowed(suite, actor, &config.allowed_hostcalls, "Wasm")?;
            }
            (
                super::super::model::ActorKind::Adapter,
                Some(super::super::model::ActorExecutorConfig::Adapter(config)),
            ) => {
                super::super::executors::sources::validate_adapter_executor_config(&actor.id, config)?;
                validate_required_hostcalls_allowed(suite, actor, &config.allowed_hostcalls, "adapter")?;
            }
            (
                super::super::model::ActorKind::RemoteProxy,
                Some(super::super::model::ActorExecutorConfig::RemoteProxy(config)),
            ) => {
                super::super::executors::sources::validate_remote_proxy_executor_config(&actor.id, config)?;
                validate_required_hostcalls_allowed(suite, actor, &config.allowed_hostcalls, "remote-proxy")?;
            }
            (super::super::model::ActorKind::Steel, None) => {
                return Err(crate::failures::Failure::invalid_harness(format!(
                    "steel actor {} missing reviewed Steel executor preflight fixture",
                    actor.id
                )));
            }
            (super::super::model::ActorKind::Wasm, None) => {
                return Err(crate::failures::Failure::invalid_harness(format!(
                    "wasm actor {} missing Wasm executor preflight fixture",
                    actor.id
                )));
            }
            (super::super::model::ActorKind::Adapter, None) | (super::super::model::ActorKind::RemoteProxy, None) => {
                return Err(crate::failures::Failure::invalid_harness(format!(
                    "executor kind {} requires executor adapter preflight and remains disabled in local harness",
                    actor.kind.as_str()
                )));
            }
            (super::super::model::ActorKind::Steel, Some(_))
            | (super::super::model::ActorKind::Wasm, Some(_))
            | (super::super::model::ActorKind::Adapter, Some(_))
            | (super::super::model::ActorKind::RemoteProxy, Some(_)) => {
                return Err(crate::failures::Failure::invalid_harness(format!(
                    "actor {} kind {} has mismatched executor preflight fixture",
                    actor.id,
                    actor.kind.as_str()
                )));
            }
        }
    }
    debug_assert!(suite.actors.iter().all(|actor| !actor.id.is_empty()));
    debug_assert!(!suite.name.is_empty());
    Ok(())
}

fn validate_required_hostcalls_allowed(
    suite: &super::super::model::Suite,
    actor: &super::super::model::ActorDecl,
    allowed_hostcalls: &[String],
    executor_name: &str,
) -> crate::failures::Result<()> {
    let required_hostcalls = hostcalls_required_by_steps(suite, &actor.id);
    for operation in required_hostcalls {
        if !allowed_hostcalls.iter().any(|allowed| allowed.as_str() == operation.as_str()) {
            return Err(crate::failures::Failure::invalid_harness(format!(
                "hostcall operation {operation} is not allowed by {executor_name} executor preflight for actor {}",
                actor.id
            )));
        }
    }
    Ok(())
}

pub(in super::super) fn executor_preflight_value(
    actor: &super::super::model::ActorDecl,
    allowed_hostcalls: &[String],
) -> crate::failures::Result<preserves::IOValue> {
    let sandbox = executor_sandbox_value(&actor.kind);
    let sandbox_ref = crate::codec::canonical_hash(&sandbox)?;
    let conformance_refs: Vec<std::string::String> = executor_conformance_refs(allowed_hostcalls)?;
    let (artifact_ref, receipts, checks) = match (&actor.kind, &actor.executor) {
        (super::super::model::ActorKind::Native, None) => {
            (None, Vec::new(), executor_preflight_checks(&actor.kind).to_vec())
        }
        (super::super::model::ActorKind::Steel, Some(super::super::model::ActorExecutorConfig::Steel(config))) => {
            let source_ref = super::super::executors::sources::steel_source_ref(config)?;
            let receipt = super::super::executors::sources::steel_review_receipt_value(config)?;
            (Some(source_ref), vec![receipt], steel_executor_preflight_checks().to_vec())
        }
        (super::super::model::ActorKind::Wasm, Some(super::super::model::ActorExecutorConfig::Wasm(config))) => {
            let module_ref = super::super::executors::introspect::wasm_module_ref(config)?;
            let receipt = super::super::executors::introspect::wasm_inspection_receipt_value(config)?;
            (Some(module_ref), vec![receipt], wasm_executor_preflight_checks().to_vec())
        }
        (super::super::model::ActorKind::Adapter, Some(super::super::model::ActorExecutorConfig::Adapter(config))) => {
            let manifest_ref = super::super::executors::sources::adapter_manifest_ref(config)?;
            let receipt = super::super::executors::sources::adapter_preflight_receipt_value(config)?;
            (Some(manifest_ref), vec![receipt], adapter_executor_preflight_checks().to_vec())
        }
        (
            super::super::model::ActorKind::RemoteProxy,
            Some(super::super::model::ActorExecutorConfig::RemoteProxy(config)),
        ) => {
            let endpoint_ref = super::super::executors::sources::remote_proxy_endpoint_ref(config)?;
            let receipt = super::super::executors::sources::remote_proxy_preflight_receipt_value(config)?;
            (Some(endpoint_ref), vec![receipt], remote_proxy_executor_preflight_checks().to_vec())
        }
        _ => {
            return Err(crate::failures::Failure::invalid_harness(format!(
                "unsupported executor preflight fixture for actor {} kind {}",
                actor.id,
                actor.kind.as_str()
            )));
        }
    };
    debug_assert!(!conformance_refs.is_empty());
    debug_assert!(!checks.is_empty());
    Ok(crate::codec::record("executor-preflight-v1", vec![
        crate::codec::string(crate::codec::RUNTIME_EXECUTOR_PREFLIGHT_SCHEMA),
        crate::codec::record("actor", vec![crate::codec::string(&actor.id)]),
        crate::codec::record("kind", vec![crate::codec::string(actor.kind.as_str())]),
        crate::codec::record("artifact-ref", vec![super::super::trace::events::optional_string_value(
            artifact_ref.as_deref(),
        )]),
        crate::codec::record("sandbox-ref", vec![crate::codec::string(sandbox_ref)]),
        crate::codec::record("allowed-hostcalls", vec![crate::codec::sequence(
            allowed_hostcalls
                .iter()
                .map(|hostcall: &String| crate::codec::string(hostcall.as_str()))
                .collect::<Vec<_>>(),
        )]),
        crate::codec::record("conformance-suites", vec![crate::codec::sequence(vec![crate::codec::string(
            &conformance_refs[0],
        )])]),
        crate::codec::record("executor-receipts", vec![crate::codec::sequence(receipts)]),
        super::super::trace::calls::hostcall_checks_value(&checks),
    ]))
}

pub(in super::super) fn executor_conformance_refs(
    allowed_hostcalls: &[String],
) -> crate::failures::Result<Vec<String>> {
    Ok(vec![crate::codec::canonical_hash(&executor_conformance_suite_value(
        allowed_hostcalls,
    ))?])
}

fn executor_conformance_suite_value(allowed_hostcalls: &[String]) -> preserves::IOValue {
    crate::codec::record("executor-conformance-suite-v1", vec![
        crate::codec::string(crate::codec::HARNESS_EXECUTOR_CONFORMANCE_SCHEMA),
        crate::codec::record("boundary", vec![crate::codec::string("molten.runtime.executor-hostcall-boundary.v1")]),
        crate::codec::record("allowed-hostcalls", vec![crate::codec::sequence(
            allowed_hostcalls.iter().map(|hostcall| crate::codec::string(hostcall.as_str())).collect::<Vec<_>>(),
        )]),
        crate::codec::record("actor-input", vec![crate::codec::string(crate::codec::RUNTIME_ACTOR_INPUT_SCHEMA)]),
        crate::codec::record("hostcall-request", vec![crate::codec::string(
            crate::codec::RUNTIME_HOSTCALL_REQUEST_SCHEMA,
        )]),
        crate::codec::record("hostcall-decision", vec![crate::codec::string(
            crate::codec::RUNTIME_HOSTCALL_DECISION_SCHEMA,
        )]),
        crate::codec::record("actor-output", vec![crate::codec::string(crate::codec::RUNTIME_ACTOR_OUTPUT_SCHEMA)]),
        super::super::trace::calls::hostcall_checks_value(&[
            "canonical-preserves",
            "hostcall-admission-binding",
            "deterministic-replay",
            "no-ambient-executor-io",
            "cross-kind-compatible",
        ]),
    ])
}

fn executor_sandbox_value(kind: &super::super::model::ActorKind) -> preserves::IOValue {
    crate::codec::record("executor-sandbox-v1", vec![
        crate::codec::record("kind", vec![crate::codec::string(kind.as_str())]),
        crate::codec::record("ambient-io", vec![crate::codec::false_value()]),
        crate::codec::record("hostcalls-only", vec![crate::codec::true_value()]),
    ])
}

fn executor_preflight_checks(kind: &super::super::model::ActorKind) -> &'static [&'static str] {
    match kind {
        super::super::model::ActorKind::Native => &[
            "actor-kind-binding",
            "allowed-hostcall-binding",
            "no-ambient-executor-io",
            "native-local-executor",
        ],
        super::super::model::ActorKind::Steel
        | super::super::model::ActorKind::Wasm
        | super::super::model::ActorKind::Adapter
        | super::super::model::ActorKind::RemoteProxy => &[
            "actor-kind-binding",
            "allowed-hostcall-binding",
            "no-ambient-executor-io",
            "requires-executor-adapter",
        ],
    }
}

fn steel_executor_preflight_checks() -> &'static [&'static str] {
    &[
        "actor-kind-binding",
        "allowed-hostcall-binding",
        "no-ambient-executor-io",
        "steel-source-ref-binding",
        "steel-callable-review",
        "steel-hostcall-contract",
    ]
}

fn wasm_executor_preflight_checks() -> &'static [&'static str] {
    &[
        "actor-kind-binding",
        "allowed-hostcall-binding",
        "no-ambient-executor-io",
        "wasm-module-ref-binding",
        "wasmparser-inspection",
        "wasm-deny-by-default-wasi",
        "wasm-hostcall-contract",
        "wit-interface-binding",
    ]
}

fn adapter_executor_preflight_checks() -> &'static [&'static str] {
    &[
        "actor-kind-binding",
        "allowed-hostcall-binding",
        "no-ambient-executor-io",
        "adapter-manifest-binding",
        "adapter-permission-binding",
        "adapter-transcript-replay",
    ]
}

fn remote_proxy_executor_preflight_checks() -> &'static [&'static str] {
    &[
        "actor-kind-binding",
        "allowed-hostcall-binding",
        "no-ambient-executor-io",
        "remote-peer-binding",
        "remote-contract-binding",
        "remote-transcript-replay",
    ]
}

pub(in super::super) fn allowed_hostcalls_for_actor(
    suite: &super::super::model::Suite,
    actor: &super::super::model::ActorDecl,
) -> Vec<String> {
    match &actor.executor {
        Some(super::super::model::ActorExecutorConfig::Steel(config)) => config.allowed_hostcalls.clone(),
        Some(super::super::model::ActorExecutorConfig::Wasm(config)) => config.allowed_hostcalls.clone(),
        Some(super::super::model::ActorExecutorConfig::Adapter(config)) => config.allowed_hostcalls.clone(),
        Some(super::super::model::ActorExecutorConfig::RemoteProxy(config)) => config.allowed_hostcalls.clone(),
        None => hostcalls_required_by_steps(suite, &actor.id),
    }
}

fn hostcalls_required_by_steps(suite: &super::super::model::Suite, actor_id: &str) -> Vec<String> {
    let mut hostcalls = std::collections::BTreeSet::new();
    for step in &suite.steps {
        if step.primary_actor() == actor_id {
            hostcalls.insert(crate::testbed::nucleus::GateRequest::from_step(step).action.as_str());
        }
    }
    hostcalls.into_iter().map(str::to_string).collect()
}
