use super::*;

#[derive(Clone, Copy)]
pub(super) struct ParticipantSpec<'a> {
    pub(super) node_id: &'a str,
    pub(super) phase: &'a str,
}

pub(super) async fn run(root: &std::path::Path, spec: ParticipantSpec<'_>) -> crate::failures::Result<()> {
    let ParticipantSpec { node_id, phase } = spec;
    debug_assert!(!node_id.is_empty());
    debug_assert!(matches!(phase, "fresh" | "recover"));
    let storage = root.join(node_id);
    let mut node = start_node(root, spec, &storage).await?;
    let listener = node.listener.take().ok_or_else(|| invalid("participant listener missing"))?;
    let mut ingress = ReplicaIngressPump::spawn(listener, ReplicaIngressConfig {
        session_ref: node.session_ref.clone(),
        accept_timeout: std::time::Duration::from_secs(30),
        event_cap: 32,
        delivery_cap: 2048,
        delivery_window: std::time::Duration::from_secs(1),
    })?;
    signal(&file(root, NodeFile {
        phase,
        node: node_id,
        kind: "ready",
    }));
    wait_signal(&root.join(format!("{phase}-start.preserves"))).await?;
    let is_fresh_leader = phase == "fresh" && node_id == "node-a";
    let is_recovering_node = phase == "recover" && matches!(node.service.state().rejoin, ReplicaRejoin::Recovering(_));
    if is_fresh_leader || is_recovering_node {
        election(&mut node).await?;
    }
    let mut progress = open_progress(&storage, phase)?;
    let mut has_campaigned = false;
    let mut has_reported = false;
    for step in 0..1800 {
        if phase == "recover" {
            has_campaigned = recover(&mut node, root, node_id, step, has_campaigned).await?;
        }
        if node.service.state().role == ReplicaRole::Leader {
            progress.tick(&mut node, root).await?;
        }
        if !has_reported && completed(&node, root, phase, &progress) {
            checkpoint(&mut node, root, spec).await?;
            has_reported = true;
        }
        if phase == "recover" && root.join("recover-stop.preserves").is_file() {
            node.listener = Some(ingress.shutdown().await?);
            live_cluster::setup::close_node(node).await;
            return Ok(());
        }
        let event = tokio::select! {
            received = ingress.next() => Some(received?),
            () = tokio::time::sleep(std::time::Duration::from_millis(50)) => None,
        };
        if let Some(event) = event {
            if phase == "fresh" && root.join("partition.preserves").is_file() {
                continue;
            }
            let is_lagging = phase == "fresh"
                && node_id == "node-c"
                && node.service.state().snapshot.is_none()
                && matches!(&event.event, ReplicaEvent::Message { envelope: ReplicaMessageEnvelope { message: Message::AppendEntries { entries, .. }, .. } } if !entries.is_empty());
            // A lagging peer legitimately refuses inbound messages it cannot honor (for example a
            // read probe beyond its log); the refusal retains state. Execution failures still abort.
            if !is_lagging {
                delivered(node.service.handle_event(event.event).await)?;
            }
        }
    }
    Err(invalid("collaboration process event bound"))
}
async fn start_node(
    root: &std::path::Path,
    spec: ParticipantSpec<'_>,
    storage: &std::path::Path,
) -> crate::failures::Result<live_cluster::Node> {
    let ParticipantSpec { node_id, phase } = spec;
    let secret = match node_id {
        "node-a" => 101,
        "node-b" => 103,
        _ => 107,
    };
    let listener = crate::fabric_transport::cross_process::tests::listener_with_secret(secret).await?;
    write(
        &file(root, NodeFile {
            phase,
            node: node_id,
            kind: "endpoint",
        }),
        &listener.handoff().value,
    )?;
    wait_nodes(root, PhaseKind {
        phase,
        kind: "endpoint",
    });
    let endpoints = NODES
        .iter()
        .map(|node| {
            Ok((
                node.to_string(),
                crate::fabric_transport::parse_endpoint(&read(&file(root, NodeFile {
                    phase,
                    node,
                    kind: "endpoint",
                }))?)?,
            ))
        })
        .collect::<crate::failures::Result<std::collections::BTreeMap<_, _>>>()?;
    let manifest_ref = crate::collaboration_scope::fixtures::reference("collaboration-process-manifest");
    debug_assert_eq!(endpoints.len(), NODES.len());
    debug_assert!(!manifest_ref.is_empty());
    let group = crate::fabric_consistency::raft::tests::active_group_for(
        crate::fabric_consistency::raft::tests::GroupBindingSpec {
            extension_id: crate::collaboration_scope::EXTENSION_ID,
            manifest_ref: &manifest_ref,
        },
    );
    if phase == "fresh" {
        live_cluster::setup::build_node_at_root(&group, node_id, listener, &endpoints, storage).await
    } else {
        live_cluster::setup::recover_node_at_root(&group, node_id, listener, &endpoints, storage).await
    }
}
fn open_progress(storage: &std::path::Path, phase: &str) -> crate::failures::Result<flow::Progress> {
    let replay_root = storage.join("replay");
    let replay = crate::collaboration_scope::NonceLedger::new(if phase == "fresh" {
        crate::collaboration_scope::fixtures::open_store(&replay_root)?
    } else {
        crate::collaboration_scope::fixtures::recover_store(&replay_root)?
    });
    Ok(flow::Progress::new(replay, phase == "recover"))
}
async fn wait_signal(path: &std::path::Path) -> crate::failures::Result<()> {
    for _ in 0..POLLS {
        if path.is_file() {
            return Ok(());
        }
        tokio::time::sleep(std::time::Duration::from_millis(10)).await;
    }
    Err(invalid("participant start deadline"))
}
async fn election(node: &mut live_cluster::Node) -> crate::failures::Result<()> {
    let timer_ref = node.service.state().active_election_timer_ref.clone();
    applied(node.service.handle_event(ReplicaEvent::ElectionTimeout { timer_ref }).await)
}
async fn recover(
    node: &mut live_cluster::Node,
    root: &std::path::Path,
    node_id: &str,
    step: usize,
    mut has_campaigned: bool,
) -> crate::failures::Result<bool> {
    if !matches!(node.service.state().rejoin, ReplicaRejoin::Recovering(_)) {
        signal(&file(root, NodeFile {
            phase: "recover",
            node: node_id,
            kind: "reconciled",
        }));
    }
    if node_id == "node-b"
        && !has_campaigned
        && NODES.iter().all(|node| {
            file(root, NodeFile {
                phase: "recover",
                node,
                kind: "reconciled",
            })
            .is_file()
        })
    {
        election(node).await?;
        has_campaigned = true;
    }
    if step > 0 && step.is_multiple_of(10) && matches!(node.service.state().rejoin, ReplicaRejoin::Recovering(_)) {
        election(node).await?;
    }
    debug_assert!(!node_id.is_empty());
    debug_assert!(node_id == "node-b" || !has_campaigned);
    Ok(has_campaigned)
}
fn completed(node: &live_cluster::Node, root: &std::path::Path, phase: &str, progress: &flow::Progress) -> bool {
    if phase == "fresh" {
        node.service.state().last_applied == FRESH_REMOVAL_INDEX
            && root.join("partition.preserves").is_file()
            && (node.service.state().role != ReplicaRole::Leader || progress.partition_pending(node))
    } else {
        node.service.state().last_applied == RECOVERED_MEMBER_INDEX
            && node.service.state().rejoin == ReplicaRejoin::Voter
    }
}
async fn checkpoint(
    node: &mut live_cluster::Node,
    root: &std::path::Path,
    spec: ParticipantSpec<'_>,
) -> crate::failures::Result<()> {
    let ParticipantSpec { node_id, phase } = spec;
    let application = node
        .service
        .ports()
        .application
        .handler()
        .collaboration
        .as_ref()
        .ok_or_else(|| invalid("collaboration application missing"))?;
    let state = crate::collaboration_scope::state_value(application.state());
    let state_ref = application.state_ref().as_str().to_string();
    debug_assert!(!node_id.is_empty());
    debug_assert!(!state_ref.is_empty());
    if phase == "fresh"
        && node.service.state().snapshot.as_ref().map(|snapshot| snapshot.last_included_index)
            != Some(FRESH_REMOVAL_INDEX)
    {
        applied(
            node.service
                .handle_event(ReplicaEvent::CreateSnapshot {
                    application_state_ref: state_ref,
                })
                .await,
        )?;
    }
    if !crate::fabric_consistency::raft::is_production_denial(
        crate::fabric_consistency::raft::ProductionClaim::from(node.service.production_admitted()),
        node.service.production_admission_ref(),
    )? {
        return Err(invalid("experimental service was production promoted"));
    }
    write(
        &file(root, NodeFile {
            phase,
            node: node_id,
            kind: "state",
        }),
        &state,
    )?;
    let evidence = crate::codec::record("collaboration-process-evidence-v1", vec![
        crate::codec::u64_value(u64::from(std::process::id())),
        crate::codec::string(node_id),
        crate::codec::string(phase),
        crate::codec::u64_value(node.service.state().current_term),
        crate::codec::u64_value(node.service.state().last_applied),
        crate::codec::string("actual-iroh-redb-not-production-admission"),
    ]);
    write(
        &file(root, NodeFile {
            phase,
            node: node_id,
            kind: "evidence",
        }),
        &evidence,
    )?;
    signal(&file(root, NodeFile {
        phase,
        node: node_id,
        kind: "done",
    }));
    Ok(())
}
