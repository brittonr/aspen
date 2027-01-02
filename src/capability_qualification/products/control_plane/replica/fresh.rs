//! The fresh generation: every replica starts over an empty Raft namespace, so in its rebuild, and
//! completes it with every peer up; then node A leads and commits one request with a quorum
//! acknowledgement, nodes B and C follow, and every replica publishes its checkpoint receipt once
//! the producer asks for it.

/// Node A: once every replica is a voter, campaign, commit one request with quorum while node C
/// withholds acknowledgement, then catch node C up.
pub(super) async fn leader(
    node: &mut super::Node,
    run_directory: &std::path::Path,
    deadline: &mut super::Deadline,
) -> crate::failures::Result<()> {
    super::publish(run_directory, super::super::receipt::NodePhase {
        node_id: &node.node_id,
        phase: "ready",
    })?;
    complete_rebuild(node, run_directory, deadline).await?;
    super::election_timeout(node).await?;
    debug_assert!(!node.node_id.is_empty());
    debug_assert!(super::PHASE_TURNS > 0);
    let mut is_proposed = false;
    let mut is_catch_up_started = false;
    let mut is_done = false;
    for _turn in 0..super::PHASE_TURNS {
        deadline.require_before()?;
        checkpoint_if_requested(node, run_directory)?;
        let Some(event) = super::poll_event(node).await? else {
            continue;
        };
        super::require_applied(node.service.handle_event(event).await)?;
        let state = node.service.state();
        if state.role == crate::fabric_consistency::raft::ReplicaRole::Leader && !is_proposed {
            super::require_applied(
                node.service
                    .handle_event(crate::fabric_consistency::raft::ReplicaEvent::Propose {
                        request_ref: super::request_ref(),
                        command_ref: super::command_ref(),
                        command_schema_ref: super::super::fixture::command_schema_ref(),
                    })
                    .await,
            )?;
            is_proposed = true;
        }
        if node.service.state().commit_index >= super::REQUEST_INDEX && !is_catch_up_started {
            super::super::super::peer::write_value(
                &run_directory.join(super::super::receipt::CATCH_UP_FILE),
                &super::super::receipt::signal("catch-up"),
            )?;
            super::require_applied(
                node.service.handle_event(crate::fabric_consistency::raft::ReplicaEvent::HeartbeatTimeout).await,
            )?;
            is_catch_up_started = true;
        }
        if is_catch_up_started && !is_done && is_caught_up(node) {
            super::super::super::peer::write_value(
                &run_directory.join(super::super::receipt::LEADER_DONE_FILE),
                &super::super::receipt::signal("leader-done"),
            )?;
            is_done = true;
        }
    }
    Err(super::exceeded_bound())
}

/// Whether both followers acknowledged the committed entry.
fn is_caught_up(node: &super::Node) -> bool {
    let match_index = &node.service.state().match_index;
    [super::super::fixture::NODE_B, super::super::fixture::NODE_C]
        .iter()
        .all(|peer| match_index.get(*peer).is_some_and(|index| *index >= super::REQUEST_INDEX))
}

/// Nodes B and C follow; node C withholds every entry-carrying or
/// commit-advancing frame until the leader has committed, so the commit quorum
/// is exactly the leader and node B.
pub(super) async fn follower(
    node: &mut super::Node,
    run_directory: &std::path::Path,
    deadline: &mut super::Deadline,
) -> crate::failures::Result<()> {
    super::publish(run_directory, super::super::receipt::NodePhase {
        node_id: &node.node_id,
        phase: "ready",
    })?;
    complete_rebuild(node, run_directory, deadline).await?;
    let is_lagging = node.node_id == super::super::fixture::NODE_C;
    debug_assert_ne!(node.node_id, super::super::fixture::NODE_A);
    debug_assert!(super::PHASE_TURNS > 0);
    for _turn in 0..super::PHASE_TURNS {
        deadline.require_before()?;
        checkpoint_if_requested(node, run_directory)?;
        let Some(event) = super::poll_event(node).await? else {
            continue;
        };
        if is_lagging && !run_directory.join(super::super::receipt::CATCH_UP_FILE).is_file() && advances_commit(&event)
        {
            continue;
        }
        super::require_applied(node.service.handle_event(event).await)?;
    }
    Err(super::exceeded_bound())
}

fn advances_commit(event: &crate::fabric_consistency::raft::ReplicaEvent) -> bool {
    matches!(event, crate::fabric_consistency::raft::ReplicaEvent::Message {
        envelope: crate::fabric_consistency::raft::ReplicaMessageEnvelope {
            message: crate::fabric_consistency::raft::Message::AppendEntries { entries, leader_commit, .. },
            ..
        }
    } if !entries.is_empty() || *leader_commit > crate::fabric_consistency::raft::INITIAL_COMMIT_INDEX)
}

fn checkpoint_if_requested(node: &super::Node, run_directory: &std::path::Path) -> crate::failures::Result<()> {
    let output = super::super::receipt::node_file(run_directory, super::super::receipt::NodePhase {
        node_id: &node.node_id,
        phase: "checkpoint",
    });
    let state = node.service.state();
    let is_requested = run_directory.join(super::super::receipt::CHECKPOINT_FILE).is_file() && !output.is_file();
    let is_applied = state.commit_index >= super::REQUEST_INDEX && state.last_applied >= super::REQUEST_INDEX;
    if !is_requested || !is_applied {
        return Ok(());
    }
    super::super::super::peer::write_value(&output, &super::node_receipt(node)?.value())
}

/// On the start signal (every replica is up), query every peer through the rebuild's election
/// timeout, answer the peers' queries, and publish `admitted` once every report is in; return once
/// every replica is admitted. Every report shows an empty log, so each replica is a voter of term 0
/// and node A's campaign is the cohort's first election.
async fn complete_rebuild(
    node: &mut super::Node,
    run_directory: &std::path::Path,
    deadline: &mut super::Deadline,
) -> crate::failures::Result<()> {
    super::await_value(&run_directory.join(super::super::receipt::START_FILE), deadline).await?;
    super::election_timeout(node).await?;
    for _turn in 0..super::PHASE_TURNS {
        deadline.require_before()?;
        if !matches!(node.service.state().rejoin, crate::fabric_consistency::raft::ReplicaRejoin::Rebuilding(_)) {
            super::publish(run_directory, super::super::receipt::NodePhase {
                node_id: &node.node_id,
                phase: ADMITTED,
            })?;
        }
        let is_cohort_admitted = super::super::fixture::NODES.iter().all(|peer| {
            super::super::receipt::node_file(run_directory, super::super::receipt::NodePhase {
                node_id: peer,
                phase: ADMITTED,
            })
            .is_file()
        });
        if is_cohort_admitted {
            debug_assert!(!matches!(
                node.service.state().rejoin,
                crate::fabric_consistency::raft::ReplicaRejoin::Rebuilding(_)
            ));
            debug_assert!(!node.node_id.is_empty());
            return Ok(());
        }
        let Some(event) = super::poll_event(node).await? else {
            continue;
        };
        super::require_applied(node.service.handle_event(event).await)?;
    }
    Err(super::exceeded_bound())
}

const ADMITTED: &str = "admitted";
