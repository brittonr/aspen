pub(in super::super) fn steel_review_receipt_value(
    config: &super::super::model::SteelExecutorConfig,
) -> crate::failures::Result<preserves::IOValue> {
    let allowed_hostcalls: &[String] = config.allowed_hostcalls.as_slice();
    Ok(crate::codec::record("steel-review-receipt-v1", vec![
        crate::codec::string(crate::codec::RUNTIME_STEEL_REVIEW_RECEIPT_SCHEMA),
        crate::codec::record("decision", vec![crate::codec::string("pass")]),
        crate::codec::record("source-ref", vec![crate::codec::string(steel_source_ref(config)?)]),
        crate::codec::record("callable", vec![crate::codec::string(&config.callable)]),
        crate::codec::record("allowed-hostcalls", vec![crate::codec::sequence(
            allowed_hostcalls
                .iter()
                .map(|hostcall: &String| crate::codec::string(hostcall.as_str()))
                .collect::<Vec<_>>(),
        )]),
        super::super::trace::calls::hostcall_checks_value(&[
            "source-ref-binding",
            "reviewed-callable",
            "allowed-hostcall-contract",
            "no-ambient-steel-io",
        ]),
    ]))
}

pub(in super::super) fn adapter_preflight_receipt_value(
    config: &super::super::model::AdapterExecutorConfig,
) -> crate::failures::Result<preserves::IOValue> {
    let allowed_hostcalls: &[String] = config.allowed_hostcalls.as_slice();
    Ok(crate::codec::record("adapter-preflight-receipt-v1", vec![
        crate::codec::string(crate::codec::RUNTIME_ADAPTER_PREFLIGHT_RECEIPT_SCHEMA),
        crate::codec::record("decision", vec![crate::codec::string("pass")]),
        crate::codec::record("manifest-ref", vec![crate::codec::string(adapter_manifest_ref(config)?)]),
        crate::codec::record("abi-ref", vec![crate::codec::string(crate::codec::canonical_hash(
            &crate::codec::string(&config.abi),
        )?)]),
        crate::codec::record("allowed-hostcalls", vec![crate::codec::sequence(
            allowed_hostcalls
                .iter()
                .map(|hostcall: &String| crate::codec::string(hostcall.as_str()))
                .collect::<Vec<_>>(),
        )]),
        crate::codec::record("transcript", vec![crate::codec::string(&config.transcript)]),
        super::super::trace::calls::hostcall_checks_value(&[
            "manifest-ref-binding",
            "permission-binding",
            "deterministic-transcript",
            "no-ambient-adapter-io",
        ]),
    ]))
}

pub(in super::super) fn remote_proxy_preflight_receipt_value(
    config: &super::super::model::RemoteProxyExecutorConfig,
) -> crate::failures::Result<preserves::IOValue> {
    let allowed_hostcalls: &[String] = config.allowed_hostcalls.as_slice();
    Ok(crate::codec::record("remote-proxy-preflight-receipt-v1", vec![
        crate::codec::string(crate::codec::RUNTIME_REMOTE_PROXY_PREFLIGHT_RECEIPT_SCHEMA),
        crate::codec::record("decision", vec![crate::codec::string("pass")]),
        crate::codec::record("peer-ref", vec![crate::codec::string(crate::codec::canonical_hash(
            &crate::codec::string(&config.peer),
        )?)]),
        crate::codec::record("endpoint-ref", vec![crate::codec::string(remote_proxy_endpoint_ref(config)?)]),
        crate::codec::record("contract-ref", vec![crate::codec::string(crate::codec::canonical_hash(
            &crate::codec::string(&config.contract),
        )?)]),
        crate::codec::record("allowed-hostcalls", vec![crate::codec::sequence(
            allowed_hostcalls
                .iter()
                .map(|hostcall: &String| crate::codec::string(hostcall.as_str()))
                .collect::<Vec<_>>(),
        )]),
        crate::codec::record("transcript", vec![crate::codec::string(&config.transcript)]),
        super::super::trace::calls::hostcall_checks_value(&[
            "peer-identity-binding",
            "endpoint-contract-binding",
            "verified-transcript",
            "transport-not-authority",
        ]),
    ]))
}

pub(in super::super) fn validate_steel_executor_config(
    actor_id: &str,
    config: &super::super::model::SteelExecutorConfig,
) -> crate::failures::Result<()> {
    if config.source.trim().is_empty() {
        return Err(crate::failures::Failure::invalid_harness(format!(
            "Steel executor source for actor {actor_id} is empty"
        )));
    }
    if config.callable.trim().is_empty() {
        return Err(crate::failures::Failure::invalid_harness(format!(
            "Steel executor callable for actor {actor_id} is empty"
        )));
    }
    for token in FORBIDDEN_STEEL_SOURCE_TOKENS {
        if config.source.contains(token) {
            return Err(crate::failures::Failure::invalid_harness(format!(
                "Steel executor source for actor {actor_id} references forbidden ambient IO token {token}; reviewed Steel preflight remains fail-closed"
            )));
        }
    }
    Ok(())
}

const FORBIDDEN_STEEL_SOURCE_TOKENS: &[&str] = &[
    "open-input-file",
    "open-output-file",
    "call-with-input-file",
    "call-with-output-file",
    "delete-file",
    "read-file",
    "write-file",
    "system",
    "process",
    "current-seconds",
    "current-inexact-milliseconds",
    "random",
    "tcp",
    "udp",
    "http",
    "ffi",
];

pub fn steel_source_ref(config: &super::super::model::SteelExecutorConfig) -> crate::failures::Result<String> {
    crate::codec::canonical_hash(&crate::codec::string(&config.source))
}

pub(in super::super) fn validate_adapter_executor_config(
    actor_id: &str,
    config: &super::super::model::AdapterExecutorConfig,
) -> crate::failures::Result<()> {
    if config.manifest.trim().is_empty() {
        return Err(crate::failures::Failure::invalid_harness(format!(
            "adapter executor manifest for actor {actor_id} is empty"
        )));
    }
    if config.abi.trim().is_empty() {
        return Err(crate::failures::Failure::invalid_harness(format!(
            "adapter executor ABI for actor {actor_id} is empty"
        )));
    }
    for token in FORBIDDEN_ADAPTER_MANIFEST_TOKENS {
        if config.manifest.contains(token) || config.abi.contains(token) {
            return Err(crate::failures::Failure::invalid_harness(format!(
                "adapter executor manifest for actor {actor_id} references forbidden ambient or stale token {token}"
            )));
        }
    }
    if config.transcript != "deterministic-local" && config.transcript != "verified" {
        return Err(crate::failures::Failure::invalid_harness(format!(
            "adapter executor transcript profile for actor {actor_id} must be deterministic-local or verified"
        )));
    }
    Ok(())
}

const FORBIDDEN_ADAPTER_MANIFEST_TOKENS: &[&str] =
    &["ambient-network", "ambient-fs", "process", "socket", "stale-signature"];

pub(in super::super) fn validate_remote_proxy_executor_config(
    actor_id: &str,
    config: &super::super::model::RemoteProxyExecutorConfig,
) -> crate::failures::Result<()> {
    if config.peer.trim().is_empty() {
        return Err(crate::failures::Failure::invalid_harness(format!(
            "remote-proxy peer for actor {actor_id} is empty"
        )));
    }
    if config.peer == "unknown" || config.peer.contains("revoked") {
        return Err(crate::failures::Failure::invalid_harness(format!(
            "remote-proxy peer for actor {actor_id} cannot satisfy trusted deterministic gate evidence"
        )));
    }
    if config.endpoint.trim().is_empty() {
        return Err(crate::failures::Failure::invalid_harness(format!(
            "remote-proxy endpoint for actor {actor_id} is empty"
        )));
    }
    if !config.endpoint.starts_with("iroh:") {
        return Err(crate::failures::Failure::invalid_harness(format!(
            "remote-proxy endpoint for actor {actor_id} must use an explicit iroh: transport profile"
        )));
    }
    if config.contract.trim().is_empty() {
        return Err(crate::failures::Failure::invalid_harness(format!(
            "remote-proxy contract for actor {actor_id} is empty"
        )));
    }
    if config.contract.contains("stale-signature") {
        return Err(crate::failures::Failure::invalid_harness(format!(
            "remote-proxy contract for actor {actor_id} references stale signature evidence"
        )));
    }
    if config.transcript != "verified" {
        return Err(crate::failures::Failure::invalid_harness(format!(
            "remote-proxy transcript profile for actor {actor_id} must be verified before deterministic gates"
        )));
    }
    Ok(())
}

pub(in super::super) fn adapter_manifest_ref(
    config: &super::super::model::AdapterExecutorConfig,
) -> crate::failures::Result<String> {
    crate::codec::canonical_hash(&crate::codec::record("adapter-manifest-v1", vec![
        crate::codec::string(&config.manifest),
        crate::codec::string(&config.abi),
    ]))
}

pub(in super::super) fn remote_proxy_endpoint_ref(
    config: &super::super::model::RemoteProxyExecutorConfig,
) -> crate::failures::Result<String> {
    crate::codec::canonical_hash(&crate::codec::record("remote-proxy-endpoint-v1", vec![
        crate::codec::string(&config.peer),
        crate::codec::string(&config.endpoint),
        crate::codec::string(&config.contract),
    ]))
}
