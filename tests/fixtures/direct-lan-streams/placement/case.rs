fn run_case(
    case: &str,
    placement: &Placement<'_>,
    evidence_dir: Option<&std::path::Path>,
) -> TestResult<CaseArtifacts> {
    let workspace = test_support::process_workspace(&format!("direct-stream-{case}"))?;
    let site = placement.site(case)?;
    let mut listener_config = placement.listener_config(case, &workspace);
    if case == "stale" {
        listener_config.generation = 2;
    }
    let listener_log = workspace.join("listener.log");
    let mut listener = OwnedChild::spawn(&write_config(&listener_config)?, listener_log, &workspace)?;
    let handoff_path = workspace.join("handoff.preserves");
    listener.await_file(&handoff_path)?;
    if matches!(case, "cancel" | "drain") {
        listener.finish()?;
        return finish_case(&workspace, case, false, placement, evidence_dir);
    }
    assert!(listener.child.try_wait()?.is_none(), "listener exited before independent peer launch");
    if case == "restart" {
        restart_listener(&workspace, &handoff_path, &mut listener_config, &mut listener)?;
        site.push(&workspace, "old-handoff.preserves")?;
    }
    site.push(&workspace, "handoff.preserves")?;
    let is_raw = matches!(
        case,
        "stale" | "alpn" | "over-bound" | "slow" | "disconnect" | "ack-loss" | "restart" | "concurrent"
    );
    let mut client_config = placement.client_config(&listener_config, site.root(&workspace));
    client_config.role = if is_raw { "raw" } else { "client" }.to_owned();
    client_config.client_generation = if matches!(case, "stale" | "restart") {
        1
    } else {
        listener_config.generation
    };
    let mut client = site.spawn(&client_config, workspace.join("client.log"), &workspace)?;
    if case == "queue-saturation" {
        saturate(&workspace, &site, &client_config, &mut listener, &mut client)?;
    }
    client.finish()?;
    listener.finish()?;
    if !is_raw {
        site.fetch(&workspace, "client-evidence.preserves")?;
    }
    assert!(!case.is_empty());
    finish_case(&workspace, case, !is_raw, placement, evidence_dir)
}

fn saturate(
    workspace: &std::path::Path,
    site: &ClientSite<'_>,
    client_config: &config::RoleSpec,
    listener: &mut OwnedChild,
    client: &mut OwnedChild,
) -> TestResult {
    // The client must still be running: one that died before dialing leaves the listener waiting
    // in accept until its total deadline, which would otherwise be misreported as a listener
    // Timeout.
    listener.await_file_watching(&workspace.join("receiver-paused"), client)?;
    site.await_file(client, workspace, "producer-blocked")?;
    assert!(
        !site.exists(workspace, "producer-finished")?,
        "producer escaped blocked receiver before control probe"
    );
    let mut probe_config = client_config.clone();
    probe_config.role = "raw".to_owned();
    probe_config.case = "queue-probe".to_owned();
    let mut probe = site.spawn(&probe_config, workspace.join("probe.log"), workspace)?;
    probe.finish()?;
    assert!(
        !site.exists(workspace, "producer-finished")?,
        "control rejection did not precede bulk producer completion"
    );
    atomic_value(&workspace.join("release-receiver"), &molten::codec::string("release"))
}

fn finish_case(
    workspace: &std::path::Path,
    case: &str,
    has_client_output: bool,
    placement: &Placement<'_>,
    evidence_dir: Option<&std::path::Path>,
) -> TestResult<CaseArtifacts> {
    let listener_path = workspace.join("listener-evidence.preserves");
    assert_native_output(&listener_path)?;
    let mut artifacts = CaseArtifacts {
        listener: Some(std::fs::read(&listener_path)?),
        client: None,
    };
    if has_client_output {
        let client_path = workspace.join("client-evidence.preserves");
        assert_native_output(&client_path)?;
        artifacts.client = Some(std::fs::read(&client_path)?);
    }
    retain_evidence(RetainSpec { root: workspace, case, output: evidence_dir, claim: placement.claim() })?;
    Ok(artifacts)
}

/// A listener whose configured peer context differs from its own expected context denies before
/// binding.
async fn crossed_context(config: config::RoleSpec, clock: fn() -> std::time::Instant) -> TestResult {
    let mut peer = config::peer_for(&config, false, config.generation)?;
    peer.peer_context_ref = reference("crossed-listener-context")?;
    let result = molten::fabric_transport::direct::Acceptor::bind(molten::fabric_transport::direct::Config {
        listener: config::listener_input(&config)?,
        peer,
        bounds: config::bounds(),
        receive_budget: molten::fabric_transport::ReceiveBudget {
            burst: 1,
            refill_ticks: 100,
            max_sources: 1,
        },
        clock,
    })
    .await;
    let error = match result {
        Err(error) => error,
        Ok(listener) => {
            listener.drain_and_close(molten::fabric_transport::ListenerDrainReason::OperatorRequest).await?;
            return Err("crossed listener context published a handoff".into());
        }
    };
    assert_eq!(error, molten::fabric::BoundaryError::malformed("direct-context-mismatch"));
    assert!(!config.role.is_empty());
    Ok(())
}
