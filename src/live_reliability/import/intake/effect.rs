//! Binds the single retained fault effect record to the operator-selected fault policy and to the
//! history's fault stages before its digest becomes the expected `effect_ref`.

type Nodes = std::collections::BTreeSet<String>;

pub(super) struct Input<'a> {
    pub effects: &'a std::collections::BTreeMap<String, Vec<u8>>,
    pub rail: &'a super::rail::Profile,
    pub targets: &'a super::rail::Targets,
    pub policy: &'a crate::live_reliability::fault::Profile,
    pub endpoints: &'a std::collections::BTreeSet<String>,
    pub events: &'a [serde_json::Value],
}

/// Policy-derived expectations for the one admitted fault.
struct Selected<'a> {
    mechanism: &'static str,
    class: &'static str,
    hold_ms: u64,
    fault: &'a super::rail::Fault,
}

/// The one admitted fault's observation, or `None` for a no-fault campaign that retained no fault
/// evidence at all.
pub(super) fn observe(
    input: &Input<'_>,
) -> Result<Option<crate::live_reliability::evidence::FaultObservation>, super::Issue> {
    crate::live_reliability::fault::admit(input.policy, input.endpoints).map_err(|_| super::Issue::FaultPolicy)?;
    if input.policy.fault == crate::live_reliability::fault::Mechanism::NoFault {
        return require_no_fault(input).map(|()| None);
    }
    let [fault] = input.rail.faults.as_slice() else {
        return Err(super::Issue::FaultCount);
    };
    if input.effects.len() != 1 {
        return Err(super::Issue::FaultCount);
    }
    let selected = select(input.policy, fault)?;
    let bytes = input.effects.get(&fault.fault_id).ok_or(super::Issue::FaultCount)?;
    let record: super::rail::Effect = super::parse(bytes)?;
    let is_identity_mismatch = record.schema != "onixos.live-fault-effect.v1"
        || record.run_id != input.rail.authority.run_scope_id
        || record.fault_id != fault.fault_id;
    let is_target_mismatch = record.class != selected.class
        || record.mechanism != selected.mechanism
        || record.target_node != fault.target_node;
    if is_identity_mismatch || is_target_mismatch || !record.is_observed_and_healed(input.targets) {
        return Err(super::Issue::EffectRecord);
    }
    if record.hold_ms != selected.hold_ms || fault.hold_ms != selected.hold_ms {
        return Err(super::Issue::EffectHold);
    }
    bind_sides(input, &record, fault)?;
    let mut fault = stages(input.events, &selected, super::digest(bytes))?;
    fault.effect_record = Some(String::from_utf8(bytes.clone()).map_err(|_| super::Issue::EffectRecord)?);
    debug_assert_eq!(fault.mechanism, selected.mechanism);
    debug_assert!(fault.effect_record.is_some());
    Ok(Some(fault))
}

/// A no-fault campaign selects no rail fault, retains no effect record, and its history records
/// no fault stage, heal or recovery.
fn require_no_fault(input: &Input<'_>) -> Result<(), super::Issue> {
    if !input.rail.faults.is_empty() || !input.effects.is_empty() {
        return Err(super::Issue::FaultCount);
    }
    let is_fault_stage = |event: &serde_json::Value| {
        let is_lifecycle_stage = event["phase"] == "heal" || event["phase"] == "recovery";
        event["kind"] == "fault" || (event["kind"] == "lifecycle" && is_lifecycle_stage)
    };
    if input.events.iter().any(is_fault_stage) {
        return Err(super::Issue::FaultPolicy);
    }
    Ok(())
}

fn select<'a>(
    policy: &crate::live_reliability::fault::Profile,
    fault: &'a super::rail::Fault,
) -> Result<Selected<'a>, super::Issue> {
    let (mechanism, class, hold_ms) = match &policy.fault {
        crate::live_reliability::fault::Mechanism::ProcessRestart { down_ms, .. } => {
            ("process-restart", "process_restart", *down_ms)
        }
        crate::live_reliability::fault::Mechanism::TemporaryPartition { duration_ms, .. } => {
            ("temporary-partition", "network_partition", *duration_ms)
        }
        crate::live_reliability::fault::Mechanism::MajorityStop { down_ms, .. } => {
            ("majority-stop", "majority_stop", *down_ms)
        }
        crate::live_reliability::fault::Mechanism::VmReboot { down_ms, .. } => ("vm-reboot", "vm_reboot", *down_ms),
        crate::live_reliability::fault::Mechanism::VmPowerLoss { down_ms, .. } => {
            ("vm-power-loss", "vm_power_loss", *down_ms)
        }
        crate::live_reliability::fault::Mechanism::DiskLoss { down_ms, .. } => ("disk-loss", "disk_loss", *down_ms),
        crate::live_reliability::fault::Mechanism::NoFault => return Err(super::Issue::FaultPolicy),
    };
    if fault.class != class {
        return Err(super::Issue::FaultPolicy);
    }
    debug_assert!(!mechanism.is_empty());
    debug_assert_eq!(fault.class, class);
    Ok(Selected {
        mechanism,
        class,
        hold_ms,
        fault,
    })
}

/// The record's nodes and sides must be the policy's endpoints mapped through `targets.json`.
fn bind_sides(input: &Input<'_>, record: &super::rail::Effect, fault: &super::rail::Fault) -> Result<(), super::Issue> {
    let nodes = |endpoints: &[String]| -> Result<Nodes, super::Issue> {
        endpoints
            .iter()
            .map(|endpoint| input.targets.serving(endpoint).map(|target| target.facts.node_id.clone()))
            .collect::<Option<_>>()
            .ok_or(super::Issue::EffectSides)
    };
    let result = match &input.policy.fault {
        crate::live_reliability::fault::Mechanism::ProcessRestart { endpoint, .. }
        | crate::live_reliability::fault::Mechanism::DiskLoss { endpoint, .. }
        | crate::live_reliability::fault::Mechanism::VmReboot { endpoint, .. }
        | crate::live_reliability::fault::Mechanism::VmPowerLoss { endpoint, .. } => {
            bind_stopped(record, fault, &nodes(std::slice::from_ref(endpoint))?)
        }
        crate::live_reliability::fault::Mechanism::MajorityStop { endpoints, .. } => {
            bind_stopped(record, fault, &nodes(endpoints)?)
        }
        crate::live_reliability::fault::Mechanism::TemporaryPartition { left, right, .. } => {
            bind_partition(input.targets, record, fault, (nodes(left)?, nodes(right)?))
        }
        crate::live_reliability::fault::Mechanism::NoFault => Err(super::Issue::FaultPolicy),
    };
    result?;
    debug_assert!(!record.nodes.is_empty());
    debug_assert_eq!(record.fault_id, fault.fault_id);
    Ok(())
}

/// Process-level faults have no sides and one record entry per stopped node, exactly `stopped`,
/// with the rail's target among them.
fn bind_stopped(record: &super::rail::Effect, fault: &super::rail::Fault, stopped: &Nodes) -> Result<(), super::Issue> {
    let affected: Nodes = record.nodes.iter().map(|node| node.node.clone()).collect();
    let is_bound = record.sides.is_none()
        && fault.partition.is_none()
        && record.nodes.len() == stopped.len()
        && affected == *stopped
        && stopped.contains(&record.target_node);
    if is_bound {
        Ok(())
    } else {
        Err(super::Issue::EffectSides)
    }
}

fn bind_partition(
    targets: &super::rail::Targets,
    record: &super::rail::Effect,
    fault: &super::rail::Fault,
    expected: (Nodes, Nodes),
) -> Result<(), super::Issue> {
    let as_sets = |sides: &super::rail::Sides| -> (Nodes, Nodes) {
        (sides.left.iter().cloned().collect(), sides.right.iter().cloned().collect())
    };
    if record.sides.as_ref().map(as_sets).as_ref() != Some(&expected)
        || fault.partition.as_ref().map(as_sets).as_ref() != Some(&expected)
        || record.sides.as_ref() != fault.partition.as_ref()
    {
        return Err(super::Issue::EffectSides);
    }
    let peers = |side: &Nodes| -> Option<Nodes> {
        side.iter().map(|node| targets.node(node).map(|target| target.peer_address.clone())).collect()
    };
    let (left_peers, right_peers) = (peers(&expected.0), peers(&expected.1));
    let is_bound = |effect: &super::rail::NodeEffect| {
        let opposite = if expected.0.contains(&effect.node) {
            &right_peers
        } else {
            &left_peers
        };
        let address = targets.node(&effect.node).map(|target| &target.peer_address);
        effect.rule.as_ref().is_some_and(|rule| {
            let drops: Nodes = rule.drop_addresses.iter().cloned().collect();
            rule.node == effect.node && opposite.as_ref() == Some(&drops) && address == Some(&effect.peer_address)
        })
    };
    let covered: Nodes = record.nodes.iter().map(|effect| effect.node.clone()).collect();
    let all: Nodes = expected.0.union(&expected.1).cloned().collect();
    if covered.len() != record.nodes.len() || covered != all || !record.nodes.iter().all(is_bound) {
        return Err(super::Issue::EffectSides);
    }
    debug_assert_eq!(covered, all);
    debug_assert_eq!(record.sides, fault.partition);
    Ok(())
}

/// Selected/applied/observed fault events, then the heal and recovery lifecycle events after them.
fn stages(
    events: &[serde_json::Value],
    selected: &Selected<'_>,
    effect_ref: String,
) -> Result<crate::live_reliability::evidence::FaultObservation, super::Issue> {
    let id = selected.fault.fault_id.as_str();
    let fault_events = events.iter().filter(|event| event["kind"] == "fault");
    if fault_events.clone().any(|event| event["fault_attempt_id"] != id) {
        return Err(super::Issue::FaultCount);
    }
    if fault_events
        .filter(|event| event["phase"] != "selected")
        .any(|event| event["effect_record_ref"] != effect_ref.as_str())
    {
        return Err(super::Issue::EffectDigest);
    }
    let position = |kind: &str, phase: &str, after: Option<u64>| {
        events
            .iter()
            .zip(0_u64..)
            .find(|(event, index)| {
                after.is_none_or(|after| *index > after) && event["kind"] == kind && event["phase"] == phase
            })
            .map(|(_, index)| index)
            .ok_or(super::Issue::FaultEvents)
    };
    let observed = position("fault", "observed", None)?;
    let healed = position("lifecycle", "heal", Some(observed))?;
    let recovered = position("lifecycle", "recovery", Some(healed))?;
    debug_assert!(healed > observed);
    debug_assert!(recovered > healed);
    Ok(crate::live_reliability::evidence::FaultObservation {
        id: id.to_owned(),
        mechanism: selected.mechanism.to_owned(),
        selected: position("fault", "selected", None)?,
        applied: position("fault", "applied", None)?,
        observed,
        healed,
        recovered,
        effect_ref,
        effect_record: None,
    })
}

/// Whether `record` is a disk-loss effect record for fault `fault_id` that shows, on every node,
/// the process stopped, exactly the Raft namespace under one state root deleted, both PIDs and the
/// rebuild entered and finished. Standalone import judges a disk loss by this record; intake has
/// already bound its state root to the member's admitted one.
// r[impl molten.testing.live_disk_loss_evidence]
pub fn is_disk_loss_record(record: &[u8], fault_id: &str) -> bool {
    let Ok(effect) = super::parse::<super::rail::Effect>(record) else {
        return false;
    };
    let store = crate::live_reliability::campaign::faults::diskloss::RAFT_NAMESPACE[0];
    let root = |wipe: &super::rail::Wipe| wipe.paths.first()?.strip_suffix(store)?.strip_suffix('/').map(str::to_owned);
    let targets = effect.nodes.iter().map(|node| super::rail::Target {
        facts: super::rail::Facts {
            node_id: node.node.clone(),
        },
        peer_address: node.peer_address.clone(),
        endpoints: Vec::new(),
        state_root: node.wipe.as_ref().and_then(root),
    });
    let targets = super::rail::Targets {
        targets: targets.collect(),
    };
    let is_kind = effect.class == "disk_loss" && effect.mechanism == "disk-loss" && effect.fault_id == fault_id;
    let is_valid = effect.schema == "onixos.live-fault-effect.v1" && is_kind && effect.is_observed_and_healed(&targets);
    debug_assert_eq!(targets.targets.len(), effect.nodes.len());
    debug_assert!(!is_valid || effect.class == "disk_loss");
    is_valid
}
