//! The parent side of a run: spawn one child per voter, hand children numbered commands, and wait
//! for a child's published state to satisfy a predicate. Every wait is bounded and fails closed
//! with every child's log, and fails at once when a child records its own failure.

#![cfg(test)]

use super::*;

/// Waits poll every `FILE_POLL_MILLISECONDS` for at most this many polls: enough for the few
/// 10 s transport timeouts a phase with a crashed peer waits out, on a loaded host.
const PHASE_POLL_LIMIT: usize = 24_000;

pub(super) fn failure_path(run_directory: &std::path::Path, node_id: &str) -> std::path::PathBuf {
    run_directory.join(format!("{node_id}-fastpath-failed.preserves"))
}

pub(super) struct Ensemble {
    _workspace: crate::test_support::ProcessWorkspace,
    run_directory: std::path::PathBuf,
    executable: std::path::PathBuf,
    config: super::codec::script::RunConfig,
    children: std::collections::BTreeMap<&'static str, process::ChildGuard>,
    issued: std::collections::BTreeMap<&'static str, u64>,
    /// Every child process this run spawned, so a restart proves it runs fresh processes.
    process_ids: std::collections::BTreeSet<u32>,
}

impl Ensemble {
    /// Spawn `voters` fresh children under `shell` and wait until each published its first state.
    pub(super) fn start(label: &str, voters: usize, shell: super::codec::script::Shell) -> Self {
        let workspace = crate::test_support::process_workspace(label).expect("process workspace");
        let run_directory = workspace.to_path_buf();
        let config = super::codec::script::RunConfig { voters, shell };
        super::codec::script::write_config(&run_directory, config).expect("run configuration");
        let mut cluster = Self {
            _workspace: workspace,
            run_directory,
            executable: std::env::current_exe().expect("current test executable"),
            config,
            children: std::collections::BTreeMap::new(),
            issued: std::collections::BTreeMap::new(),
            process_ids: std::collections::BTreeSet::new(),
        };
        cluster.spawn_all(ChildMode::Fresh);
        cluster
    }

    fn spawn_all(&mut self, mode: ChildMode) {
        for voter in self.config.voters() {
            let child = process::ChildGuard::spawn_entry(process::SpawnSpec {
                executable: &self.executable,
                run_directory: &self.run_directory,
                node_id: voter,
                mode,
                filter: REPLICA_CHILD_TEST_FILTER,
            })
            .expect("fast-path live child");
            assert!(self.process_ids.insert(child.id()), "{voter} runs in a process of its own");
            self.children.insert(voter, child);
            self.issued.insert(voter, 0);
        }
        for voter in self.config.voters() {
            self.wait(voter, WaitGoal("first published state"), |_| true);
        }
    }

    /// The voters whose processes run.
    pub(super) fn live(&self) -> Vec<&'static str> {
        self.children.keys().copied().collect()
    }

    pub(super) fn send(&mut self, node_id: &'static str, command: &super::codec::script::Command) -> u64 {
        let number = self.issued.get(node_id).copied().unwrap_or_default().saturating_add(1);
        let path = super::codec::script::command_path(&self.run_directory, node_id, number);
        write_value(&path, &super::codec::script::command_value(command)).expect("command file");
        self.issued.insert(node_id, number);
        number
    }

    /// Send `command` and wait until `node_id` applied it.
    pub(super) fn apply(&mut self, node_id: &'static str, command: &super::codec::script::Command) -> super::codec::state::NodeSnapshot {
        let number = self.send(node_id, command);
        let goal = format!("command {number} applied");
        self.wait(node_id, WaitGoal(&goal), |state| state.commands_done >= number)
    }

    /// The first published state of `node_id` that satisfies `predicate`.
    pub(super) fn wait(
        &self,
        node_id: &str,
        what: WaitGoal<'_>,
        predicate: impl Fn(&super::codec::state::NodeSnapshot) -> bool,
    ) -> super::codec::state::NodeSnapshot {
        let what = what.0;
        let path = super::node_file(&self.run_directory, node_id, super::NodeFileKind::Snapshot);
        let mut last = None;
        for _poll in 0..PHASE_POLL_LIMIT {
            let failed = self.config.voters().iter().find(|voter| failure_path(&self.run_directory, voter).is_file());
            if let Some(failed) = failed {
                panic!("{failed} failed while waiting for {node_id}: {what}\n{}", self.diagnostics());
            }
            if let Ok(state) = super::codec::decode::read_state(&path) {
                if predicate(&state) {
                    return state;
                }
                last = Some(state);
            }
            std::thread::sleep(std::time::Duration::from_millis(FILE_POLL_MILLISECONDS));
        }
        panic!("timed out waiting for {node_id}: {what}\nlast state: {last:#?}\n{}", self.diagnostics());
    }

    /// SIGKILL `node_id`'s process.
    pub(super) fn crash(&mut self, node_id: &str) {
        let mut child = self.children.remove(node_id).expect("a running child to crash");
        child.crash().expect("injected child crash");
    }

    /// SIGKILL every running child.
    pub(super) fn crash_all(&mut self) {
        for (_, mut child) in std::mem::take(&mut self.children) {
            child.crash().expect("injected child crash");
        }
    }

    /// Clear the run's endpoints, states, and commands, and restart every voter from its durable
    /// roots in fresh processes.
    pub(super) fn recover_all(&mut self) {
        assert!(self.children.is_empty(), "every child is down before the restart");
        for voter in self.config.voters() {
            let issued = self.issued.get(voter).copied().unwrap_or_default();
            let mut paths = vec![
                endpoint_path(&self.run_directory, voter),
                super::node_file(&self.run_directory, voter, super::NodeFileKind::FastEndpoint),
                super::node_file(&self.run_directory, voter, super::NodeFileKind::Snapshot),
            ];
            paths.extend((1..=issued).map(|number| super::codec::script::command_path(&self.run_directory, voter, number)));
            for path in paths {
                remove_file_if_present(&path).expect("restart cleanup");
            }
        }
        self.spawn_all(ChildMode::Recover);
    }

    /// Remove `node_id`'s fast-acceptance table while its process is down: the disk-loss case the
    /// failure model excludes, used only to show the table is what carries a fast commit.
    pub(super) fn lose_table(&self, node_id: &str) {
        let table = self
            .run_directory
            .join(format!("{node_id}-fastpath"))
            .join(molten_node_host::node_state::NamespaceKind::Storage.as_str())
            .join(crate::fabric_consistency::raft::FAST_ACCEPTANCE_DATABASE_FILE);
        assert!(table.is_file(), "{node_id} wrote its fast-acceptance table");
        std::fs::remove_file(table).expect("remove the fast-acceptance table");
    }

    /// Ask every running child to stop and wait for each clean exit.
    pub(super) fn stop(&mut self) -> std::collections::BTreeMap<&'static str, super::codec::state::NodeSnapshot> {
        let live = self.live();
        for node_id in &live {
            self.send(node_id, &super::codec::script::Command::Stop);
        }
        for child in self.children.values_mut() {
            child
                .wait_success(std::time::Duration::from_secs(CHILD_TIMEOUT_SECONDS))
                .expect("clean child exit");
        }
        self.children.clear();
        live.into_iter()
            .map(|node_id| {
                let path = super::node_file(&self.run_directory, node_id, super::NodeFileKind::Snapshot);
                (node_id, super::codec::decode::read_state(&path).expect("final state"))
            })
            .collect()
    }

    fn diagnostics(&self) -> String {
        self.config
            .voters()
            .iter()
            .map(|node_id| {
                let log = std::fs::read_to_string(self.run_directory.join(format!("{node_id}-child.log")))
                    .unwrap_or_else(|error| format!("log read failed: {error}"));
                format!("{node_id} child log:\n{log}")
            })
            .collect::<Vec<_>>()
            .join("\n")
    }
}
