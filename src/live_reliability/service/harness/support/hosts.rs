//! A running three-host cohort: node roots, one host process per node, and the signing client.

#![cfg(test)]

/// Bound on any cluster-wide condition: an election, a commit, a restart's rejoin.
pub(in super::super) const CONVERGENCE: std::time::Duration = std::time::Duration::from_secs(60);
/// Bound on a host exiting once it has been told or forced to stop.
pub(in super::super) const EXIT: std::time::Duration = std::time::Duration::from_secs(30);
/// Bound on a fresh cohort's first commit that every member follows. Every member starts empty, so
/// in its rebuild floor until its own election timer fires (up to 40 s at the slowest harness
/// tick); a member whose floor completes after a commit fences above it and forces one more
/// election.
const FRESH_COHORT: std::time::Duration = std::time::Duration::from_secs(120);

struct Node {
    root: crate::test_support::ProcessWorkspace,
    endpoint: std::net::SocketAddr,
    process: Option<super::super::support::process::Host>,
    starts: usize,
}

/// Fields drop in order: the host processes are killed and reaped before the port claims drop.
pub(in super::super) struct Cluster {
    run: crate::test_support::ProcessWorkspace,
    nodes: std::collections::BTreeMap<String, Node>,
    pub client: super::super::support::client::Session,
    /// Every node's ports stay claimed across its restarts, so no other socket takes one meanwhile.
    _ports: crate::test_loopback::PortClaims,
}

impl Cluster {
    /// Provision three node roots from one signed recipe cohort and start every host.
    pub(in super::super) fn start(
        label: &str,
        tunings: [super::super::support::cohort::Tuning; 3],
    ) -> crate::failures::Result<Self> {
        let mut cluster = Self::provisioned(label, tunings)?;
        for node_id in super::super::support::cohort::NODES {
            cluster.launch(node_id)?;
        }
        Ok(cluster)
    }

    /// Provision three node roots from one signed recipe cohort; no host runs yet.
    pub(in super::super) fn provisioned(
        label: &str,
        tunings: [super::super::support::cohort::Tuning; 3],
    ) -> crate::failures::Result<Self> {
        let material = super::super::support::cohort::materialize(tunings)?;
        let run = crate::test_support::process_workspace(&format!("reliability-harness-{label}"))
            .map_err(crate::failures::Failure::from)?;
        let nodes = material
            .nodes
            .iter()
            .map(|node| {
                let root = super::super::support::provision::node_root(&material, node)?;
                Ok((node.node_id.clone(), Node {
                    root,
                    endpoint: node.endpoint,
                    process: None,
                    starts: 0,
                }))
            })
            .collect::<crate::failures::Result<std::collections::BTreeMap<_, _>>>()?;
        let first = nodes.values().next().ok_or_else(|| super::super::support::cohort::invalid("empty cohort"))?;
        let client = super::super::support::client::Session::new(
            &crate::node_state::DirectoryRoot::open_existing(&first.root)?,
            material.workload,
        )?;
        debug_assert_eq!(nodes.len(), super::super::support::cohort::NODES.len());
        debug_assert!(!label.is_empty());
        Ok(Self {
            run,
            nodes,
            client,
            _ports: material.ports,
        })
    }

    pub(in super::super) fn endpoint(&self, node_id: &str) -> std::net::SocketAddr {
        self.nodes[node_id].endpoint
    }

    /// Start (or, after it exited, restart) the host of `node_id` over its existing node root.
    pub(in super::super) fn launch(&mut self, node_id: &str) -> crate::failures::Result<()> {
        let node = self.nodes.get_mut(node_id).ok_or_else(|| super::super::support::cohort::invalid("unknown node"))?;
        node.starts += 1;
        let label = format!("{node_id}-start-{}", node.starts);
        node.process = Some(super::super::support::process::Host::spawn(&node.root, &self.run, &label)?);
        Ok(())
    }

    /// Whether the host of `node_id` is still running.
    pub(in super::super) fn is_running(&mut self, node_id: &str) -> bool {
        let running = match self.nodes.get_mut(node_id).and_then(|node| node.process.as_mut()) {
            Some(process) => process.is_running(),
            None => Ok(false),
        };
        self.expect(running, "host liveness")
    }

    /// Wait for the host of `node_id` to exit on its own.
    pub(in super::super) fn exit(&mut self, node_id: &str) -> super::super::support::process::Exit {
        let exit = match self.nodes.get_mut(node_id).and_then(|node| node.process.as_mut()) {
            Some(process) => process.wait_exit(EXIT),
            None => Err(super::super::support::cohort::invalid("host not started")),
        };
        self.expect(exit, "host exit")
    }

    pub(in super::super) fn root(&self, node_id: &str) -> crate::failures::Result<crate::node_state::DirectoryRoot> {
        crate::node_state::DirectoryRoot::open_existing(&self.nodes[node_id].root)
    }

    /// The node root directory of `node_id`, for faults that act on its files while it is stopped.
    pub(in super::super) fn root_path(&self, node_id: &str) -> std::path::PathBuf {
        self.nodes[node_id].root.to_path_buf()
    }

    /// Commit a fresh write of `value` through `via` and name the term leader that executed it.
    /// Every admitting host records the invocation's nonce durably before any effect, so its marker
    /// sits on `via` and, when `via` forwarded it, on the leader alone among `others`.
    pub(in super::super) fn leader_via(
        &self,
        via: &str,
        value: i64,
        others: &[&str],
    ) -> crate::failures::Result<Leadership> {
        let (write, term) = self.client.committed_write(self.endpoint(via), value, CONVERGENCE)?;
        let invocation = write
            .authorization
            .clone()
            .ok_or_else(|| super::super::support::cohort::invalid("unsigned write"))?;
        let mut holders = Vec::with_capacity(others.len());
        for node_id in others {
            if self.recorded(node_id, &invocation)? {
                holders.push((*node_id).to_string());
            }
        }
        let leader = match holders.as_slice() {
            [] => via.to_string(),
            [leader] => leader.clone(),
            _ => return Err(super::super::support::cohort::invalid("a forwarded write reached more than one leader")),
        };
        Ok(Leadership { leader, write, term })
    }

    /// A fresh write fenced to the current term, sent to that term's leader itself and committed
    /// by it; the leader is rediscovered when leadership moves between discovery and the write.
    pub(in super::super) fn leader_write(&self, value: i64) -> crate::failures::Result<Leadership> {
        let [via, others @ ..] = super::super::support::cohort::NODES;
        super::super::support::client::eventually(CONVERGENCE, "the term leader commits a write sent to it", || {
            let found = self.leader_via(via, value, &others).ok()?;
            let endpoint = self.endpoint(&found.leader);
            let write = self.client.write(endpoint, value, found.term).ok()?;
            let response = super::super::support::client::send(&write, endpoint);
            (response.outcome == crate::live_reliability::protocol::Outcome::Ok).then_some(Leadership {
                leader: found.leader,
                write,
                term: found.term,
            })
        })
    }

    /// The first commit of a fresh cohort: once `commit` commits, wait without writing until every
    /// member follows the leader of the write's term, and commit again only when a member reports a
    /// newer term. A member still in its rebuild floor follows no leader until its own election
    /// timer fires, and one whose floor completes after a commit fences above that commit's term,
    /// so after the returned commit no member's rebuild changes the term again.
    pub(in super::super) fn settled(
        &self,
        mut commit: impl FnMut(&Self) -> crate::failures::Result<Leadership>,
    ) -> crate::failures::Result<Leadership> {
        super::super::support::client::eventually(
            FRESH_COHORT,
            "every member follows the leader of a committed write",
            || {
                let found = commit(self).ok()?;
                let is_followed =
                    super::super::support::client::eventually(FRESH_COHORT, "the cohort follows or moves on", || {
                        let views = super::super::support::cohort::NODES
                            .map(|node_id| self.client.leader(self.endpoint(node_id)));
                        if views.iter().flatten().any(|(_, term)| *term > found.term) {
                            return Some(false);
                        }
                        let target = Some((found.leader.clone(), found.term));
                        views.iter().all(|view| *view == target).then_some(true)
                    });
                is_followed.ok()?.then_some(found)
            },
        )
    }

    /// Whether the host of `node_id` had durably recorded `invocation`'s nonce. Probing records it
    /// when absent, so it is only used on discovery writes that are never replayed.
    fn recorded(
        &self,
        node_id: &str,
        invocation: &crate::live_reliability::authority::SignedInvocation,
    ) -> crate::failures::Result<bool> {
        Ok(crate::live_reliability::authority::consume_nonce(&self.root(node_id)?, invocation).is_err())
    }

    /// Every host log, for a failure report.
    pub(in super::super) fn logs(&self) -> String {
        let mut report = String::new();
        let Ok(entries) = std::fs::read_dir(&*self.run) else {
            return report;
        };
        let mut paths = entries.filter_map(|entry| entry.ok().map(|entry| entry.path())).collect::<Vec<_>>();
        paths.sort();
        for path in paths {
            let text = std::fs::read_to_string(&path).unwrap_or_default();
            let name = path.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default();
            report.push_str(&format!("==> {name}\n{text}\n"));
        }
        report
    }

    /// Unwrap a harness step, reporting every host log when it failed.
    pub(in super::super) fn expect<T>(&self, result: crate::failures::Result<T>, step: &str) -> T {
        result.unwrap_or_else(|error| panic!("{step}: {error}\n{}", self.logs()))
    }
}

/// The leader that executed a committed write, and the term the write was fenced to.
pub(in super::super) struct Leadership {
    pub leader: String,
    pub write: crate::live_reliability::protocol::Request,
    pub term: u64,
}
