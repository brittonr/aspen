use preserves::ValueImpl;

pub fn actor_registry_value(actors: &[super::super::model::ActorDecl]) -> preserves::IOValue {
    crate::codec::record("actor-registry-v1", vec![
        crate::codec::string(crate::codec::HARNESS_ACTOR_REGISTRY_SCHEMA),
        crate::codec::sequence(actors.iter().map(actor_decl_value).collect()),
    ])
}

fn actor_decl_value(actor: &super::super::model::ActorDecl) -> preserves::IOValue {
    let mut fields = vec![
        crate::codec::string(&actor.id),
        crate::codec::string(actor.kind.as_str()),
    ];
    if let Some(executor) = &actor.executor {
        fields.push(actor_executor_config_value(executor));
    }
    crate::codec::record("actor", fields)
}

fn actor_executor_config_value(config: &super::super::model::ActorExecutorConfig) -> preserves::IOValue {
    match config {
        super::super::model::ActorExecutorConfig::Steel(config) => steel_executor_config_value(config),
        super::super::model::ActorExecutorConfig::Wasm(config) => wasm_executor_config_value(config),
        super::super::model::ActorExecutorConfig::Adapter(config) => adapter_executor_config_value(config),
        super::super::model::ActorExecutorConfig::RemoteProxy(config) => remote_proxy_executor_config_value(config),
    }
}

fn steel_executor_config_value(config: &super::super::model::SteelExecutorConfig) -> preserves::IOValue {
    let allowed_hostcalls: &[String] = config.allowed_hostcalls.as_slice();
    crate::codec::record("steel-executor-v1", vec![
        crate::codec::string(crate::codec::RUNTIME_STEEL_EXECUTOR_SCHEMA),
        crate::codec::record("source", vec![crate::codec::string(&config.source)]),
        crate::codec::record("callable", vec![crate::codec::string(&config.callable)]),
        crate::codec::record("allowed-hostcalls", vec![crate::codec::sequence(
            allowed_hostcalls
                .iter()
                .map(|hostcall: &String| crate::codec::string(hostcall.as_str()))
                .collect::<Vec<_>>(),
        )]),
    ])
}

fn wasm_executor_config_value(config: &super::super::model::WasmExecutorConfig) -> preserves::IOValue {
    let allowed_hostcalls: &[String] = config.allowed_hostcalls.as_slice();
    crate::codec::record("wasm-executor-v1", vec![
        crate::codec::string(crate::codec::RUNTIME_WASM_EXECUTOR_SCHEMA),
        crate::codec::record("module-hex", vec![crate::codec::string(&config.module_hex)]),
        crate::codec::record("wit", vec![crate::codec::string(&config.wit)]),
        crate::codec::record("allowed-hostcalls", vec![crate::codec::sequence(
            allowed_hostcalls
                .iter()
                .map(|hostcall: &String| crate::codec::string(hostcall.as_str()))
                .collect::<Vec<_>>(),
        )]),
    ])
}

fn adapter_executor_config_value(config: &super::super::model::AdapterExecutorConfig) -> preserves::IOValue {
    let allowed_hostcalls: &[String] = config.allowed_hostcalls.as_slice();
    crate::codec::record("adapter-executor-v1", vec![
        crate::codec::string(crate::codec::RUNTIME_ADAPTER_EXECUTOR_SCHEMA),
        crate::codec::record("manifest", vec![crate::codec::string(&config.manifest)]),
        crate::codec::record("abi", vec![crate::codec::string(&config.abi)]),
        crate::codec::record("allowed-hostcalls", vec![crate::codec::sequence(
            allowed_hostcalls
                .iter()
                .map(|hostcall: &String| crate::codec::string(hostcall.as_str()))
                .collect::<Vec<_>>(),
        )]),
        crate::codec::record("transcript", vec![crate::codec::string(&config.transcript)]),
    ])
}

fn remote_proxy_executor_config_value(config: &super::super::model::RemoteProxyExecutorConfig) -> preserves::IOValue {
    let allowed_hostcalls: &[String] = config.allowed_hostcalls.as_slice();
    crate::codec::record("remote-proxy-executor-v1", vec![
        crate::codec::string(crate::codec::RUNTIME_REMOTE_PROXY_EXECUTOR_SCHEMA),
        crate::codec::record("peer", vec![crate::codec::string(&config.peer)]),
        crate::codec::record("endpoint", vec![crate::codec::string(&config.endpoint)]),
        crate::codec::record("contract", vec![crate::codec::string(&config.contract)]),
        crate::codec::record("allowed-hostcalls", vec![crate::codec::sequence(
            allowed_hostcalls
                .iter()
                .map(|hostcall: &String| crate::codec::string(hostcall.as_str()))
                .collect::<Vec<_>>(),
        )]),
        crate::codec::record("transcript", vec![crate::codec::string(&config.transcript)]),
    ])
}

pub fn parse_actor_registry(
    value: &preserves::IOValue,
) -> crate::failures::Result<Vec<super::super::model::ActorDecl>> {
    let registry = super::super::model::fields::simple_record(value, "actor-registry-v1", 2)?;
    let schema = super::super::model::fields::required_string(&registry[0], "actor registry schema")?;
    if schema != crate::codec::HARNESS_ACTOR_REGISTRY_SCHEMA {
        return Err(crate::failures::Failure::invalid_harness(format!(
            "unsupported actor registry schema {schema}; expected {}",
            crate::codec::HARNESS_ACTOR_REGISTRY_SCHEMA
        )));
    }
    let actor_values = super::super::model::fields::required_sequence(&registry[1], "actor registry entries")?;
    let mut seen = std::collections::BTreeSet::new();
    let mut actors = Vec::with_capacity(actor_values.len());
    for actor in actor_values.iter() {
        let actor_value = crate::codec::value_to_iovalue(actor);
        let actor = actor_value
            .collect_simple_record("actor", None)
            .ok_or_else(|| crate::failures::Failure::invalid_harness("expected <actor ...> in actor registry"))?;
        let arity = actor.fields_iter().count();
        if arity != 2 && arity != 3 {
            return Err(crate::failures::Failure::invalid_harness(format!(
                "actor registry entry arity must be 2 or 3, got {arity}"
            )));
        }
        let id = super::super::model::fields::required_string(&actor[0], "actor id")?;
        if !seen.insert(id.clone()) {
            return Err(crate::failures::Failure::invalid_harness(format!("duplicate actor id {id}")));
        }
        let kind = parse_actor_kind(&super::super::model::fields::required_string(&actor[1], "actor kind")?)?;
        let executor = if arity == 3 {
            Some(super::super::vetting::setup::parse_actor_executor_config(
                &crate::codec::value_to_iovalue(&actor[2]),
                &kind,
                &id,
            )?)
        } else {
            None
        };
        actors.push(super::super::model::ActorDecl { id, kind, executor });
    }
    debug_assert_eq!(actors.len(), seen.len());
    debug_assert_eq!(actors.len(), actor_values.len());
    Ok(actors)
}

pub(in super::super) fn normalize_allowed_hostcalls(values: Vec<String>) -> crate::failures::Result<Vec<String>> {
    let mut seen = std::collections::BTreeSet::new();
    for value in values {
        parse_admission_action(&value)?;
        if !seen.insert(value.clone()) {
            return Err(crate::failures::Failure::invalid_harness(format!("duplicate allowed hostcall {value}")));
        }
    }
    Ok(seen.into_iter().collect())
}

pub(in super::super) fn parse_admission_action(action: &str) -> crate::failures::Result<crate::engine::GateAction> {
    match action {
        "send" => Ok(crate::engine::GateAction::Send),
        "observe" => Ok(crate::engine::GateAction::Observe),
        "assert" => Ok(crate::engine::GateAction::Assert),
        "retract" => Ok(crate::engine::GateAction::Retract),
        "clock" => Ok(crate::engine::GateAction::Clock),
        "random" => Ok(crate::engine::GateAction::Random),
        other => Err(crate::failures::Failure::invalid_harness(format!("unknown admission action {other}"))),
    }
}

pub(in super::super) fn parse_actor_kind(kind: &str) -> crate::failures::Result<super::super::model::ActorKind> {
    match kind {
        "native" => Ok(super::super::model::ActorKind::Native),
        "steel" => Ok(super::super::model::ActorKind::Steel),
        "wasm" => Ok(super::super::model::ActorKind::Wasm),
        "adapter" => Ok(super::super::model::ActorKind::Adapter),
        "remote-proxy" => Ok(super::super::model::ActorKind::RemoteProxy),
        other => Err(crate::failures::Failure::invalid_harness(format!("unknown actor kind {other}"))),
    }
}
