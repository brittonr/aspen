//! The collaboration `committed_index` must equal the Raft applied index, because admission
//! stages a mutation against a quorum read of that index. A failover commits a leader no-op that
//! carries no command, so the index stays equal only if every handler sees no-op-only batches.

use super::*;
use crate::fabric_consistency::raft::CommittedBatchHandler;
use crate::fabric_consistency::raft::ReplicaApplicationEffects;

const FIRST_TERM: u64 = 1;
const FAILOVER_TERM: u64 = 2;

/// A handler that drops batches holding only leader no-ops: the defect the contract rules out.
struct DropsNoopBatches(Application);

impl CommittedBatchHandler for DropsNoopBatches {
    fn restore_snapshot(
        &mut self,
        snapshot: &crate::fabric_consistency::raft::SnapshotRestore,
    ) -> crate::failures::Result<String> {
        self.0.restore_snapshot(snapshot)
    }

    fn apply_batch(
        &mut self,
        batch: &crate::fabric_consistency::raft::CommittedBatch,
    ) -> crate::failures::Result<String> {
        if batch.commands.is_empty() {
            return crate::codec::canonical_hash(&crate::codec::record("dropped-noop-batch", vec![]));
        }
        self.0.apply_batch(batch)
    }
}

struct Cluster<H: CommittedBatchHandler> {
    _workspace: crate::test_support::ProcessWorkspace,
    port: crate::fabric_consistency::raft::AdmittedReplicaPort<H>,
    authority: fixtures::Signers,
    replay: NonceLedger,
}

impl<H: CommittedBatchHandler> Cluster<H> {
    fn open(label: &str, handler: impl FnOnce(Application) -> H) -> Self {
        let workspace = crate::test_support::process_workspace(label).expect("workspace");
        let application =
            fixtures::open_application(&workspace.join("scope"), &workspace.join("values")).expect("application");
        let replay = NonceLedger::new(fixtures::open_store(&workspace.join("replay")).expect("replay"));
        let port = crate::fabric_consistency::raft::AdmittedReplicaPort::new(
            crate::fabric_consistency::raft::ServiceReplicaConfig {
                group_binding_ref: fixtures::reference("index-group"),
                application_manifest_ref: fixtures::reference("index-manifest"),
                handler_ref: fixtures::reference("index-handler"),
                command_schema_refs: [command_schema_ref().expect("schema")].into(),
                initial_applied_index: 0,
            },
            handler(application),
        )
        .expect("application port");
        debug_assert!(!label.is_empty());
        debug_assert_eq!(port.last_applied_index(), 0);
        Self {
            _workspace: workspace,
            port,
            authority: fixtures::Signers::new(),
            replay,
        }
    }

    fn commit_noop(&mut self, term: u64) {
        let index = self.port.last_applied_index() + 1;
        let noop =
            crate::fabric_consistency::raft::ReplicatedEntry::leader_noop(molten_raft_core::model::LogPosition {
                index,
                term,
            });
        self.port.apply_committed(&[noop]).expect("leader no-op batch");
    }

    /// Stage a membership change against a quorum read of the Raft applied index, as the
    /// live admission boundary does, then commit it at the next index.
    fn add_member(
        &mut self,
        application: impl Fn(&mut H) -> &mut Application,
        term: u64,
        label: &str,
    ) -> crate::failures::Result<()> {
        let applied_index = self.port.last_applied_index();
        let scope = application(self.port.handler_mut());
        let current = raft_current(scope, RaftPosition { applied_index, term });
        let mutation = fixtures::add_member(scope.state(), label)?;
        let command = self.authority.stage(scope, current, mutation, &self.replay)?;
        let entry = crate::fabric_consistency::raft::ReplicatedEntry {
            index: applied_index + 1,
            term,
            request_ref: command.request_ref,
            command_ref: command.command_ref,
            command_schema_ref: command.command_schema_ref,
        };
        self.port.apply_committed(&[entry]).map(|_| ())
    }
}

struct RaftPosition {
    applied_index: u64,
    term: u64,
}

fn raft_current(application: &Application, position: RaftPosition) -> CurrentState {
    let mut currentness = application.state().currentness.clone();
    currentness.consistency_epoch = position.term;
    currentness.committed_index = position.applied_index;
    currentness.logical_now = position.applied_index;
    CurrentState {
        currentness,
        state: application.state_ref().clone(),
    }
}

fn direct(application: &mut Application) -> &mut Application {
    application
}

fn dropping(handler: &mut DropsNoopBatches) -> &mut Application {
    &mut handler.0
}

// r[verify molten.collaboration_scope.membership_currentness]
#[test]
fn applied_index_tracks_the_raft_applied_index_across_a_failover_leader_noop() {
    let mut cluster = Cluster::open("collaboration-index-failover", |application| application);
    cluster.commit_noop(FIRST_TERM);
    assert_eq!(cluster.port.handler().state().currentness.committed_index, cluster.port.last_applied_index());
    cluster.add_member(direct, FIRST_TERM, "before-failover").expect("first-term membership");
    cluster.commit_noop(FAILOVER_TERM);
    assert_eq!(cluster.port.last_applied_index(), 3);
    assert_eq!(cluster.port.handler().state().currentness.committed_index, 3);
    cluster.add_member(direct, FAILOVER_TERM, "after-failover").expect("membership after failover");
    let state = cluster.port.handler().state();
    assert_eq!(state.currentness.committed_index, cluster.port.last_applied_index());
    assert_eq!(state.scopes[&fixtures::space_ref()].membership_epoch, 3);
}

// r[verify molten.collaboration_scope.membership_currentness]
#[test]
fn a_handler_that_drops_noop_batches_is_denied_by_the_currentness_check() {
    let mut cluster = Cluster::open("collaboration-index-dropped-noop", DropsNoopBatches);
    cluster.commit_noop(FIRST_TERM);
    assert_eq!(cluster.port.last_applied_index(), 1);
    assert_eq!(cluster.port.handler().0.state().currentness.committed_index, 0);
    let error = cluster.add_member(dropping, FIRST_TERM, "after-dropped-noop").expect_err("drifted index admitted");
    assert_eq!(error.to_string(), denied(Denial::Stale).to_string());
    assert_eq!(cluster.port.last_applied_index(), 1);
}
