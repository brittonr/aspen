pub fn command(operation: &str, root: &crate::node_state::DirectoryRoot) -> crate::failures::Result<serde_json::Value> {
    let authorization = super::super::operator::access::Authorization::load(root)?;
    authorization.require(grant_operation(operation))?;
    let source = crate::daemon_core::admit_startup_source_gate_with_root(root)?;
    let (configuration, group) = super::super::setup::decoder::Configuration::load(&authorization, &source)?;
    debug_assert!(!configuration.node_id.is_empty());
    debug_assert_eq!(configuration.node_id, authorization.grant().node_id());
    match operation {
        "init" => super::super::operator::control::initialize(&authorization, &source, &group),
        "serve" => {
            let path = crate::node_state::RelativePath::parse("coordination-bootstrap.preserves")?;
            if !root.try_exists(&path)? {
                return Err(crate::failures::Failure::invalid_harness("coordination init must complete before serve"));
            }
            super::super::operator::control::check_bootstrap(&authorization)?;
            let runtime = tokio::runtime::Builder::new_multi_thread()
                .enable_all()
                .build()
                .map_err(|error| crate::failures::Failure::invalid_harness(error.to_string()))?;
            let is_production_admitted = runtime.block_on(async {
                let host = configuration.assemble(authorization, source, group).await?;
                let is_pinned = host.context.is_production_pinned;
                host.serve().await.map(|()| is_pinned)
            })?;
            // r[impl molten.fabric_consistency.production_admission_consumers]
            Ok(serde_json::json!({
                "schema": "molten.coordination-stopped.v1",
                "stopped": true,
                "production_admitted": is_production_admitted,
            }))
        }
        "status" => status(&authorization, &configuration),
        "stop" => super::super::operator::control::stop(&authorization),
        _ => Err(crate::failures::Failure::invalid_harness("unsupported coordination lifecycle command")),
    }
}

/// The grant operation a lifecycle command needs. `status` is a signed readiness probe, which a
/// grant names `probe`; every other command is named after itself.
pub(in super::super) fn grant_operation(operation: &str) -> &str {
    if operation == "status" { "probe" } else { operation }
}

fn status(
    authorization: &super::super::operator::access::Authorization,
    configuration: &super::super::setup::decoder::Configuration,
) -> crate::failures::Result<serde_json::Value> {
    authorization.require("probe")?;
    let current = super::super::super::readiness::current::read(&authorization.root, &configuration.health_path)?;
    let challenge = super::super::super::authority::Challenge {
        nonce: iroh::SecretKey::generate().to_bytes(),
        node_id: configuration.node_id.clone(),
        endpoint: configuration.admission.endpoint.to_string(),
        source_binding_ref: current.source_binding_ref,
        startup_ref: current.startup_ref,
        health_ref: current.health_ref,
    };
    let request = super::super::super::protocol::Request {
        schema: super::super::super::protocol::SCHEMA.into(),
        phase: super::super::super::protocol::Phase::Probe,
        run_id: configuration.admission.run_id.clone(),
        endpoint: configuration.admission.endpoint.to_string(),
        operation: None,
        deadline_ms: configuration.admission.profile.recovery.timeout_ms.min(120_000),
        profile: Some(configuration.admission.profile.clone()),
        probe: Some(challenge.clone()),
        authorization: None,
    };
    let response = super::super::super::client::execute(&request);
    if response.outcome != super::super::super::protocol::Outcome::Ok {
        return Err(crate::failures::Failure::invalid_harness("live coordination status probe unavailable"));
    }
    let signed = serde_json::from_value(response.value)
        .map_err(|error| crate::failures::Failure::invalid_harness(error.to_string()))?;
    let state = super::super::super::authority::verify_probe(&authorization.grant, &signed, &challenge)?;
    authorization.grant.verify_current(&authorization.root)?;
    if !state.ready {
        return Err(crate::failures::Failure::invalid_harness("coordination host is not quorum-ready"));
    }
    debug_assert!(state.ready);
    debug_assert_eq!(challenge.node_id, configuration.node_id);
    serde_json::to_value(signed).map_err(|error| crate::failures::Failure::invalid_harness(error.to_string()))
}
