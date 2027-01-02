//! Single-member disk loss: the stopped member's Raft namespace is deleted, and nothing else under
//! its state root. Started again, it rebuilds its Raft state from its peers before it votes
//! (`recover-single-member-disk-loss`), which its unchallenged probe reports.

/// The Raft namespace under a member's state root, as its coordination service opens it: the
/// ledger store's `coordination` namespace (`recipe::cohort` `STORAGE_NAMESPACE`) holding the
/// durability adapter's store file and snapshot directory (`fabric_durability` `STORE_FILE` and
/// `SNAPSHOT_DIRECTORY`). These are the files the operator's full-cohort reset deletes; identity,
/// grants, authority and receipts live elsewhere under the state root.
pub const RAFT_NAMESPACE: [&str; 2] = [
    "ledger/coordination/fabric-durability.redb",
    "ledger/coordination/snapshots",
];

/// The exact paths a disk loss deletes on a member whose state root is `state_root`.
// r[impl molten.testing.live_cohort_disk_loss]
pub fn raft_namespace(state_root: &str) -> Vec<String> {
    let root = state_root.trim_end_matches('/');
    RAFT_NAMESPACE.iter().map(|relative| format!("{root}/{relative}")).collect()
}

/// What the wipe of one member did, as its effect record states it.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct Wipe {
    /// Exactly the member's Raft namespace.
    pub paths: Vec<String>,
    /// The paths that existed and were deleted.
    pub removed: Vec<String>,
    /// Whether none of `paths` remained afterwards.
    pub absent: bool,
    /// Why nothing was stopped or deleted: the ssh destination is not the selected member.
    pub refusal: Option<String>,
}

impl Wipe {
    /// The member held Raft state (its store file existed) and holds none now.
    pub fn has_lost_state(&self) -> bool {
        let has_removed_store = self.paths.first().is_some_and(|store| self.removed.contains(store));
        self.refusal.is_none() && self.absent && has_removed_store
    }
}

/// Why the identity `Identify` printed is not `host`'s, or `None` when its ssh destination holds
/// the member's peer address (the address its endpoint binds) and its unit serves the member's
/// state root.
// r[impl molten.testing.live_cohort_disk_loss]
pub fn refusal(identity: &str, host: &super::super::super::config::Host) -> Option<&'static str> {
    fn field<'a>(identity: &'a str, name: crate::codec::FieldLabel<'_>) -> Option<&'a str> {
        identity.lines().find_map(|line| line.strip_prefix(name.0)?.strip_prefix('='))
    }
    let has_address = field(identity, crate::codec::FieldLabel("addresses"))
        .is_some_and(|list| list.split(',').any(|address| address == host.peer_address));
    let mut exec = field(identity, crate::codec::FieldLabel("exec")).unwrap_or_default().split_whitespace();
    let state_root = exec.by_ref().find(|token| *token == "--state-root").and_then(|_| exec.next());
    if !has_address {
        return Some("ssh-destination-is-not-the-member");
    }
    (state_root != Some(host.state_root.as_str())).then_some("unit-state-root-differs")
}

/// Binds the ssh destination to `host`, then stops it and deletes exactly its Raft namespace. A
/// destination that is not the member is refused before anything is stopped.
pub fn lose(
    session: &super::super::super::effects::Session<'_>,
    host: &super::super::super::config::Host,
    pid: Option<u32>,
) -> Wipe {
    let identity = session.run(host, &super::super::super::actions::Action::Identify);
    let refused = if identity.is_success() {
        refusal(identity.text(), host)
    } else {
        Some("identity-unreadable")
    };
    if let Some(refused) = refused {
        return Wipe {
            paths: raft_namespace(&host.state_root),
            removed: Vec::new(),
            absent: false,
            refusal: Some(refused.to_owned()),
        };
    }
    let is_stopped = session.run(host, &super::super::super::actions::Action::KillStop).is_success();
    wipe(session, host, pid.filter(|_| is_stopped))
}

/// What the restarted member's unchallenged probe reported of its rebuild.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, serde::Serialize)]
pub struct Rebuild {
    /// It reported a rebuild: its process started without Raft state.
    pub entered: bool,
    /// It reported the rebuild finished: it is a voter again.
    pub finished: bool,
}

/// Deletes exactly `host`'s Raft namespace once its process `pid` is gone. Without a stopped
/// process to name, nothing is deleted and the wipe states that nothing was lost.
fn wipe(
    session: &super::super::super::effects::Session<'_>,
    host: &super::super::super::config::Host,
    pid: Option<u32>,
) -> Wipe {
    let paths = raft_namespace(&host.state_root);
    let Some(pid) = pid.filter(|pid| *pid != 0) else {
        return Wipe {
            paths,
            removed: Vec::new(),
            absent: false,
            refusal: None,
        };
    };
    let output = session.run(host, &super::super::super::actions::Action::Wipe {
        pid,
        paths: paths.clone(),
    });
    let removed: Vec<String> = output
        .text()
        .lines()
        .filter(|line| paths.iter().any(|path| path == line))
        .map(str::to_owned)
        .collect();
    debug_assert_ne!(pid, 0);
    debug_assert_eq!(paths.len(), RAFT_NAMESPACE.len());
    Wipe {
        removed,
        absent: output.is_success(),
        paths,
        refusal: None,
    }
}

/// Polls `host`'s unchallenged probe until it reports its rebuild finished, within `bound_ms`.
/// A process that reports no rebuild never entered one.
// r[impl molten.testing.live_cohort_disk_loss]
pub fn rebuild(
    session: &super::super::super::effects::Session<'_>,
    host: &super::super::super::config::Host,
    bound_ms: u64,
) -> Rebuild {
    let mut seen = Rebuild::default();
    session.wait_until(bound_ms, |session| {
        let status = status(session, &host.endpoint);
        seen.entered |= status.is_some();
        seen.finished = status == Some(crate::live_reliability::protocol::RebuildStatus::Rebuilt);
        seen.finished
    });
    seen
}

fn status(
    session: &super::super::super::effects::Session<'_>,
    endpoint: &str,
) -> Option<crate::live_reliability::protocol::RebuildStatus> {
    let probe = super::super::super::workload::unsigned(
        session,
        crate::live_reliability::protocol::Phase::Probe,
        endpoint,
        None,
    );
    let response = session.ports.client.send(&probe, endpoint);
    (response.outcome == crate::live_reliability::protocol::Outcome::Ok)
        .then_some(response.rebuild)
        .flatten()
}
