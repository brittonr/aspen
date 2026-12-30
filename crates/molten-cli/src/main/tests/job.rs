#[path = "job/worker.rs"]
mod agent;
#[path = "job/setup.rs"]
mod env;
#[path = "job/run.rs"]
mod exec;
#[path = "job/stale.rs"]
mod expired;
#[path = "job/admission.rs"]
mod gate;
#[path = "job/sync.rs"]
mod mirror;

use self::agent::*;
use self::env::*;
use self::exec::*;
use self::expired::*;
use self::gate::*;
use self::mirror::*;
use crate::tests::*;

pub(super) struct JobSetup {
    pub(super) dir: crate::test_support::ProcessWorkspace,
    pub(super) registry: PathBuf,
    pub(super) storage: PathBuf,
    pub(super) cache: PathBuf,
    pub(super) chunks: PathBuf,
    pub(super) ledger_root: PathBuf,
    pub(super) output: PathBuf,
    pub(super) run_receipt: PathBuf,
    pub(super) dag: molten::workload::JobDag,
    pub(super) target_registry: PathBuf,
}

pub(super) struct JobSync {
    pub(super) sync_ref: String,
    pub(super) source_gate_ref: String,
    pub(super) admission_policy_ref: String,
    pub(super) context_ref: String,
    pub(super) worker_resource_refs: Vec<String>,
}

pub(super) struct JobAdmission {
    pub(super) admit_loopback_receipt: PathBuf,
    pub(super) worker_execution_request: PathBuf,
}

#[test]
fn cli_job_dag_commands_work() {
    let setup = setup_job_cli_fixture();
    exercise_job_planning(&setup);
    let sync = exercise_job_sync(&setup);
    let admission = exercise_job_admission(&setup, &sync);
    exercise_job_worker(&setup, &sync, &admission);
    exercise_job_run_status(&setup);
}
