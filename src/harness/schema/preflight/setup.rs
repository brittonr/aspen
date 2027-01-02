use preserves::ValueImpl;

pub(in super::super) fn parse_actor_executor_config(
    value: &preserves::IOValue,
    kind: &super::super::model::ActorKind,
    actor_id: &str,
) -> crate::failures::Result<super::super::model::ActorExecutorConfig> {
    if value.collect_simple_record("steel-executor-v1", None).is_some() {
        if kind != &super::super::model::ActorKind::Steel {
            return Err(crate::failures::Failure::invalid_harness(format!(
                "actor {actor_id} kind {} cannot use Steel executor config",
                kind.as_str()
            )));
        }
        return parse_steel_executor_config(value).map(super::super::model::ActorExecutorConfig::Steel);
    }
    if value.collect_simple_record("wasm-executor-v1", None).is_some() {
        if kind != &super::super::model::ActorKind::Wasm {
            return Err(crate::failures::Failure::invalid_harness(format!(
                "actor {actor_id} kind {} cannot use Wasm executor config",
                kind.as_str()
            )));
        }
        return parse_wasm_executor_config(value).map(super::super::model::ActorExecutorConfig::Wasm);
    }
    if value.collect_simple_record("adapter-executor-v1", None).is_some() {
        if kind != &super::super::model::ActorKind::Adapter {
            return Err(crate::failures::Failure::invalid_harness(format!(
                "actor {actor_id} kind {} cannot use adapter executor config",
                kind.as_str()
            )));
        }
        return parse_adapter_executor_config(value).map(super::super::model::ActorExecutorConfig::Adapter);
    }
    if value.collect_simple_record("remote-proxy-executor-v1", None).is_some() {
        if kind != &super::super::model::ActorKind::RemoteProxy {
            return Err(crate::failures::Failure::invalid_harness(format!(
                "actor {actor_id} kind {} cannot use remote-proxy executor config",
                kind.as_str()
            )));
        }
        return parse_remote_proxy_executor_config(value).map(super::super::model::ActorExecutorConfig::RemoteProxy);
    }
    debug_assert!(value.collect_simple_record("steel-executor-v1", None).is_none());
    debug_assert!(value.collect_simple_record("wasm-executor-v1", None).is_none());
    Err(crate::failures::Failure::invalid_harness(format!(
        "unsupported executor config for actor {actor_id}; expected <steel-executor-v1 ...>, <wasm-executor-v1 ...>, <adapter-executor-v1 ...>, or <remote-proxy-executor-v1 ...>"
    )))
}

fn parse_steel_executor_config(
    value: &preserves::IOValue,
) -> crate::failures::Result<super::super::model::SteelExecutorConfig> {
    let config = super::super::model::fields::simple_record(value, "steel-executor-v1", 4)?;
    let schema = super::super::model::fields::required_string(&config[0], "Steel executor schema")?;
    if schema != crate::codec::RUNTIME_STEEL_EXECUTOR_SCHEMA {
        return Err(crate::failures::Failure::invalid_harness(format!(
            "unsupported Steel executor schema {schema}; expected {}",
            crate::codec::RUNTIME_STEEL_EXECUTOR_SCHEMA
        )));
    }
    let source = super::super::model::fields::required_record_string(
        &config[1],
        "source",
        crate::codec::FieldLabel("Steel executor source"),
    )?;
    let callable = super::super::model::fields::required_record_string(
        &config[2],
        "callable",
        crate::codec::FieldLabel("Steel executor callable"),
    )?;
    let allowed_hostcalls = super::super::vetting::roster::normalize_allowed_hostcalls(
        super::super::model::fields::required_record_string_sequence(
            &config[3],
            "allowed-hostcalls",
            crate::codec::FieldLabel("Steel executor allowed hostcalls"),
        )?,
    )?;
    debug_assert_eq!(schema, crate::codec::RUNTIME_STEEL_EXECUTOR_SCHEMA);
    debug_assert_eq!(config.fields_iter().count(), 4);
    Ok(super::super::model::SteelExecutorConfig {
        source,
        callable,
        allowed_hostcalls,
    })
}

fn parse_wasm_executor_config(
    value: &preserves::IOValue,
) -> crate::failures::Result<super::super::model::WasmExecutorConfig> {
    let config = super::super::model::fields::simple_record(value, "wasm-executor-v1", 4)?;
    let schema = super::super::model::fields::required_string(&config[0], "Wasm executor schema")?;
    if schema != crate::codec::RUNTIME_WASM_EXECUTOR_SCHEMA {
        return Err(crate::failures::Failure::invalid_harness(format!(
            "unsupported Wasm executor schema {schema}; expected {}",
            crate::codec::RUNTIME_WASM_EXECUTOR_SCHEMA
        )));
    }
    let module_hex = super::super::executors::introspect::normalize_hex(
        &super::super::model::fields::required_record_string(
            &config[1],
            "module-hex",
            crate::codec::FieldLabel("Wasm executor module hex"),
        )?,
        crate::codec::FieldLabel("Wasm executor module hex"),
    )?;
    let wit = super::super::model::fields::required_record_string(
        &config[2],
        "wit",
        crate::codec::FieldLabel("Wasm executor WIT interface"),
    )?;
    let allowed_hostcalls = super::super::vetting::roster::normalize_allowed_hostcalls(
        super::super::model::fields::required_record_string_sequence(
            &config[3],
            "allowed-hostcalls",
            crate::codec::FieldLabel("Wasm executor allowed hostcalls"),
        )?,
    )?;
    debug_assert_eq!(schema, crate::codec::RUNTIME_WASM_EXECUTOR_SCHEMA);
    debug_assert!(!module_hex.is_empty());
    Ok(super::super::model::WasmExecutorConfig {
        module_hex,
        wit,
        allowed_hostcalls,
    })
}

fn parse_adapter_executor_config(
    value: &preserves::IOValue,
) -> crate::failures::Result<super::super::model::AdapterExecutorConfig> {
    let config = super::super::model::fields::simple_record(value, "adapter-executor-v1", 5)?;
    let schema = super::super::model::fields::required_string(&config[0], "adapter executor schema")?;
    if schema != crate::codec::RUNTIME_ADAPTER_EXECUTOR_SCHEMA {
        return Err(crate::failures::Failure::invalid_harness(format!(
            "unsupported adapter executor schema {schema}; expected {}",
            crate::codec::RUNTIME_ADAPTER_EXECUTOR_SCHEMA
        )));
    }
    let manifest = super::super::model::fields::required_record_string(
        &config[1],
        "manifest",
        crate::codec::FieldLabel("adapter manifest"),
    )?;
    let abi = super::super::model::fields::required_record_string(
        &config[2],
        "abi",
        crate::codec::FieldLabel("adapter ABI"),
    )?;
    let allowed_hostcalls = super::super::vetting::roster::normalize_allowed_hostcalls(
        super::super::model::fields::required_record_string_sequence(
            &config[3],
            "allowed-hostcalls",
            crate::codec::FieldLabel("adapter allowed hostcalls"),
        )?,
    )?;
    let transcript = super::super::model::fields::required_record_string(
        &config[4],
        "transcript",
        crate::codec::FieldLabel("adapter transcript"),
    )?;
    debug_assert_eq!(schema, crate::codec::RUNTIME_ADAPTER_EXECUTOR_SCHEMA);
    debug_assert_eq!(config.fields_iter().count(), 5);
    Ok(super::super::model::AdapterExecutorConfig {
        manifest,
        abi,
        allowed_hostcalls,
        transcript,
    })
}

fn parse_remote_proxy_executor_config(
    value: &preserves::IOValue,
) -> crate::failures::Result<super::super::model::RemoteProxyExecutorConfig> {
    let config = super::super::model::fields::simple_record(value, "remote-proxy-executor-v1", 6)?;
    let schema = super::super::model::fields::required_string(&config[0], "remote-proxy executor schema")?;
    if schema != crate::codec::RUNTIME_REMOTE_PROXY_EXECUTOR_SCHEMA {
        return Err(crate::failures::Failure::invalid_harness(format!(
            "unsupported remote-proxy executor schema {schema}; expected {}",
            crate::codec::RUNTIME_REMOTE_PROXY_EXECUTOR_SCHEMA
        )));
    }
    let peer = super::super::model::fields::required_record_string(
        &config[1],
        "peer",
        crate::codec::FieldLabel("remote-proxy peer"),
    )?;
    let endpoint = super::super::model::fields::required_record_string(
        &config[2],
        "endpoint",
        crate::codec::FieldLabel("remote-proxy endpoint"),
    )?;
    let contract = super::super::model::fields::required_record_string(
        &config[3],
        "contract",
        crate::codec::FieldLabel("remote-proxy contract"),
    )?;
    let allowed_hostcalls = super::super::vetting::roster::normalize_allowed_hostcalls(
        super::super::model::fields::required_record_string_sequence(
            &config[4],
            "allowed-hostcalls",
            crate::codec::FieldLabel("remote-proxy allowed hostcalls"),
        )?,
    )?;
    let transcript = super::super::model::fields::required_record_string(
        &config[5],
        "transcript",
        crate::codec::FieldLabel("remote-proxy transcript"),
    )?;
    debug_assert_eq!(schema, crate::codec::RUNTIME_REMOTE_PROXY_EXECUTOR_SCHEMA);
    debug_assert_eq!(config.fields_iter().count(), 6);
    Ok(super::super::model::RemoteProxyExecutorConfig {
        peer,
        endpoint,
        contract,
        allowed_hostcalls,
        transcript,
    })
}
