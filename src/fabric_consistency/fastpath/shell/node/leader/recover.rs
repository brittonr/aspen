//! Leader-side recovery: collect a recovery quorum's reports, plan the ordered recovery against the
//! durable base log, propose the recovered commands in order and then the marker, and hold all
//! client work until the marker commits. Recovered commands the base engine already committed are
//! deduplicated by session operation through the committed-command `ApplicationLedger`, never
//! proposed twice.

type Report = molten_fastpath_core::acceleration::recover::RecoveryReport;
type Plan = molten_fastpath_core::acceleration::recover::RecoveryPlan;
type Message = super::super::super::FastPathMessage;

/// The most times a leader re-asks for missing recovery reports in one term.
pub const MAX_REPORT_REQUESTS: u32 = 8;

/// An agreed recovery: the plan, its marker proposal, and the view it recovers from.
pub(in super::super) struct Planned {
    pub(in super::super) plan: Plan,
    pub(in super::super) marker: super::super::super::OriginProposal,
    pub(in super::super) last_normal_view: u64,
}

pub(in super::super) fn request_reports<
    D: super::super::AcceptanceDurability,
    B: super::super::ProposalBuffer,
    R: super::super::FastPathRouter,
>(
    node: &mut super::super::FastPathReplica<D, B, R>,
) {
    let peers = node.peers();
    let Some(lead) = node.lead.as_mut() else {
        return;
    };
    if lead.recovery.is_some() || lead.report_requests >= MAX_REPORT_REQUESTS {
        return;
    }
    lead.report_requests = lead.report_requests.saturating_add(1);
    let missing: Vec<String> = peers.into_iter().filter(|peer| !lead.reports.contains_key(peer)).collect();
    for peer in missing {
        let frame = node.frame(&peer, Message::RequestReports);
        node.send(frame);
    }
}

/// Keep one report per admitted replica of this term, and learn the commands it names: a
/// recovered command is proposed with the command its reporters accepted.
pub(in super::super) fn on_report<
    D: super::super::AcceptanceDurability,
    B: super::super::ProposalBuffer,
    R: super::super::FastPathRouter,
>(
    node: &mut super::super::FastPathReplica<D, B, R>,
    from: &str,
    report: Report,
    commands: Vec<super::super::Command>,
) {
    let is_wanted = node.lead.as_ref().is_some_and(|lead| lead.recovery.is_none());
    let is_aligned = commands.len() == report.accepted.len();
    let is_matching_sender = report.replica_id == from && report.base_view == node.term;
    if !is_wanted || !is_aligned || !is_matching_sender {
        node.counters.frames_rejected = node.counters.frames_rejected.saturating_add(1);
        return;
    }
    for (operation, command) in report.accepted.iter().zip(commands) {
        if let Ok(request_ref) = super::super::super::request_ref(operation) {
            node.track(request_ref, operation.clone(), command);
        }
    }
    if let Some(lead) = node.lead.as_mut() {
        lead.reports.insert(from.to_owned(), report);
    }
}

/// Plan once a quorum reported and the leader's own term entry committed every earlier entry;
/// after the view resumes, release held work.
pub(in super::super) fn advance_term<
    D: super::super::AcceptanceDurability,
    B: super::super::ProposalBuffer,
    R: super::super::FastPathRouter,
>(
    node: &mut super::super::FastPathReplica<D, B, R>,
    base: &super::super::super::OriginView,
) -> crate::failures::Result<()> {
    let Some(lead) = node.lead.as_ref() else {
        return Ok(());
    };
    if lead.is_resumed {
        super::lead::drain_held(node);
        return Ok(());
    }
    let is_ready = lead.recovery.is_none() && base.is_term_committed;
    if is_ready && lead.reports.len() >= node.config.quorums.majority {
        return plan_catchup(node);
    }
    if is_ready {
        request_reports(node);
    }
    Ok(())
}

/// The anchored base log as operations: reported or known identities, and for any command no
/// report names an identity that cannot match a report, which only shortens the recovery.
fn base_log<D, B, R>(
    node: &super::super::FastPathReplica<D, B, R>,
    reports: &[Report],
) -> Vec<super::super::Operation> {
    let reported = reports.iter().flat_map(|report| report.accepted.iter());
    let mut identities: std::collections::BTreeMap<String, super::super::Operation> = node
        .known
        .iter()
        .map(|(request_ref, (operation, _))| (request_ref.clone(), operation.clone()))
        .collect();
    for operation in reported {
        if let Ok(request_ref) = super::super::super::request_ref(operation) {
            identities.entry(request_ref).or_insert_with(|| operation.clone());
        }
    }
    let entries: Vec<super::super::Operation> = node
        .anchored
        .iter()
        .map(|entry| {
            identities.get(&entry.request_ref).cloned().unwrap_or_else(|| super::super::Operation {
                command_ref: entry.command_ref.clone(),
                session_ref: entry.request_ref.clone(),
                session_sequence: entry.index,
                group_ref: String::new(),
                extension_generation: 0,
                application_schema_ref: String::new(),
                policy_ref: String::new(),
                authority_ref: String::new(),
                resource_ref: String::new(),
                engine_epoch: 0,
            })
        })
        .collect();
    debug_assert_eq!(entries.len(), node.anchored.len());
    debug_assert!(identities.len() >= node.known.len());
    entries
}

// r[impl molten.consensus.fast_path_acceleration.recovery]
fn plan_catchup<
    D: super::super::AcceptanceDurability,
    B: super::super::ProposalBuffer,
    R: super::super::FastPathRouter,
>(
    node: &mut super::super::FastPathReplica<D, B, R>,
) -> crate::failures::Result<()> {
    let reports: Vec<Report> =
        node.lead.as_ref().map(|lead| lead.reports.values().cloned().collect()).unwrap_or_default();
    let anchored_log = base_log(node, &reports);
    let quorums = molten_fastpath_core::acceleration::recover::RecoveryQuorums {
        replicas: node.config.voters.clone(),
        quorums: node.config.quorums,
    };
    let planned = molten_fastpath_core::acceleration::recover::plan_recovery(&reports, &anchored_log, &quorums);
    let plan = match planned {
        Ok(plan) => plan,
        Err(issue) => {
            node.set_fault(super::super::FastPathFault::Recovery(issue));
            return Ok(());
        }
    };
    let evidence = molten_fastpath_core::acceleration::recover::RecoveryEvidence {
        reports: &reports,
        base_log: &anchored_log,
        quorums: &quorums,
    };
    if let Err(issue) = node.gate.agree(&plan, evidence) {
        node.set_fault(super::super::FastPathFault::Recovery(issue));
        return Ok(());
    }
    if !u32::try_from(plan.ordered.len()).is_ok_and(|len| len <= node.config.resources.max_recovery_set) {
        node.set_fault(super::super::FastPathFault::RecoverySetOverEnvelope);
    }
    let marker = super::super::super::marker_proposal(&plan.marker, node.term)?;
    let last_normal_view = node.gate.state().last_normal_view;
    propose_entries(node, &plan);
    node.effects.push(super::super::FastPathEffect::Propose(marker.clone()));
    if let Some(lead) = node.lead.as_mut() {
        lead.recovery = Some(Planned {
            plan,
            marker,
            last_normal_view,
        });
    }
    drain_duplicates(node);
    debug_assert_eq!(anchored_log.len(), node.anchored.len());
    debug_assert!(!quorums.replicas.is_empty());
    Ok(())
}

/// Propose every recovered command in order, with the command its reporters accepted, except
/// one whose session operation the base engine already committed: that one is observed as
/// committed instead of being applied twice.
// r[impl molten.consensus.fast_path_acceleration.dual_path]
fn propose_entries<D, B, R>(node: &mut super::super::FastPathReplica<D, B, R>, plan: &Plan) {
    let proposals: Vec<super::super::FastPathEffect> = plan
        .ordered
        .iter()
        .filter(|operation| node.committed.applied_session_operation(operation).is_none())
        .filter_map(|operation| entry_proposal(node, operation))
        .map(super::super::FastPathEffect::Propose)
        .collect();
    node.effects.extend(proposals);
}

/// The base proposal of a recovered operation, with the command its reporters accepted.
fn entry_proposal<D, B, R>(
    node: &super::super::FastPathReplica<D, B, R>,
    operation: &super::super::Operation,
) -> Option<super::super::super::OriginProposal> {
    let request_ref = super::super::super::request_ref(operation).ok()?;
    let (_, command) = node.known.get(&request_ref)?;
    Some(super::super::super::OriginProposal {
        command_ref: operation.command_ref.clone(),
        command_schema_ref: command.command_schema_ref.clone(),
        request_ref,
    })
}

/// Observe, in order, every next recovered command that is already committed by session.
pub(in super::super) fn drain_duplicates<
    D: super::super::AcceptanceDurability,
    B: super::super::ProposalBuffer,
    R: super::super::FastPathRouter,
>(
    node: &mut super::super::FastPathReplica<D, B, R>,
) {
    while let Some(next) = node.gate.next_recovery_append().cloned() {
        if node.committed.applied_session_operation(&next).is_none() {
            return;
        }
        if let Err(issue) = node.gate.observe_base_commit(&next) {
            return node.set_fault(super::super::FastPathFault::Recovery(issue));
        }
        node.counters.recovered_duplicates = node.counters.recovered_duplicates.saturating_add(1);
    }
}

/// The leader's own marker committed at `entry`: seal the recovery, resume the view, install it
/// here and on every replica, and record the recovery evidence.
pub(in super::super) fn resume<
    D: super::super::AcceptanceDurability,
    B: super::super::ProposalBuffer,
    R: super::super::FastPathRouter,
>(
    node: &mut super::super::FastPathReplica<D, B, R>,
    entry: &super::super::Entry,
) -> crate::failures::Result<()> {
    let Some(planned) = node.lead.as_mut().and_then(|lead| lead.recovery.take()) else {
        return Ok(());
    };
    drain_duplicates(node);
    let resumed = node.gate.commit_marker(&planned.plan.marker).and_then(|()| node.gate.resume(node.term));
    if let Err(issue) = resumed {
        node.set_fault(super::super::FastPathFault::Recovery(issue));
        return Ok(());
    }
    node.install_view(node.term);
    for peer in node.peers() {
        let frame = node.frame(&peer, Message::Install { view: node.term });
        node.send(frame);
    }
    super::tally::record_recovery(node, &planned, entry.index);
    if let Some(lead) = node.lead.as_mut() {
        lead.is_resumed = true;
    }
    debug_assert!(node.gate.admits_new_view_work());
    debug_assert!(entry.index >= 1);
    Ok(())
}
