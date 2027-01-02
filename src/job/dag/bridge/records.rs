//! The public job records: the kernel's record types, instantiated with the shell's `IOValue`
//! where they carry values, and re-exported unchanged where they carry none.

type IoValue = preserves::IOValue;

mod core_inputs {
    pub use molten_job_dag_core::delegation::WorkerRequestValueInput;
    pub use molten_job_dag_core::delegation::WorkerScheduleReceiptValueInput;
    pub use molten_job_dag_core::graph::EdgeValueInput;
    pub use molten_job_dag_core::graph::StageEdge;
    pub use molten_job_dag_core::intake::AdmissionRequestValueInput;
    pub use molten_job_dag_core::intake::ArtifactContentRef;
    pub use molten_job_dag_core::intake::BlobRefSubmissionValueInput;
    pub use molten_job_dag_core::intake::ExecutionRequestValueInput;
    pub use molten_job_dag_core::intake::OutputRequestValueInput;
    pub use molten_job_dag_core::intake::SyncRequestValueInput;
    pub use molten_job_dag_core::offload::RemoteExecutionClosureDescriptorInput;
    pub use molten_job_dag_core::outcomes::AdmissionStageVerdict;
}

mod graph_types {
    use super::*;

    pub type JobDag = molten_job_dag_core::graph::WorkflowTopology<IoValue>;
    pub type JobNode = molten_job_dag_core::graph::StageNode<IoValue>;
    pub type NodeValueInput<'a> = molten_job_dag_core::graph::NodeValueInput<'a, IoValue>;
    pub type DagValueInput<'a> = molten_job_dag_core::graph::WorkflowValueInput<'a, IoValue>;

    pub type JobOutputRequest = molten_job_dag_core::intake::OutputRequest<IoValue>;
    pub type JobSyncRequest = molten_job_dag_core::intake::SyncRequest<IoValue>;
    pub type JobAdmissionRequest = molten_job_dag_core::intake::AdmissionRequest<IoValue>;
    pub type JobExecutionRequest = molten_job_dag_core::intake::ExecutionRequest<IoValue>;
    pub type BlobRefJobSubmission = molten_job_dag_core::intake::BlobRefSubmission<IoValue>;

    pub type JobPlan = molten_job_dag_core::estimates::WorkflowPlan<IoValue>;
    pub type JobProfile = molten_job_dag_core::estimates::WorkflowProfile<IoValue>;
    pub type JobFusionPreview = molten_job_dag_core::estimates::WorkflowFusionPreview<IoValue>;
}

mod delegation_types {
    use super::*;

    pub type JobReceipt = molten_job_dag_core::outcomes::WorkflowReceipt<IoValue>;
    pub type JobAdmissionReceipt = molten_job_dag_core::outcomes::AdmissionReceipt<IoValue>;

    pub type JobWorkerRequest = molten_job_dag_core::delegation::WorkerRequest<IoValue>;
    pub type JobWorkerResult = molten_job_dag_core::delegation::WorkerResult<IoValue>;
    pub type JobWorkerReceipt = molten_job_dag_core::delegation::WorkerReceipt<IoValue>;
    pub type JobWorkerScheduleReceipt = molten_job_dag_core::delegation::WorkerScheduleReceipt<IoValue>;
    pub type JobWorkerScheduleReplayInput<'a> = molten_job_dag_core::delegation::WorkerScheduleReplayInput<'a, IoValue>;
    pub type JobWorkerScheduleReplayReport = molten_job_dag_core::delegation::WorkerScheduleReplayReport<IoValue>;
}

mod offload_types {
    use super::*;

    pub type RemoteExecutionClosureDescriptor = molten_job_dag_core::offload::RemoteExecutionClosureDescriptor<IoValue>;
    pub type RemoteExecutionRequestInput = molten_job_dag_core::offload::RemoteExecutionRequestInput<IoValue>;
    pub type RemoteExecutionRequest = molten_job_dag_core::offload::RemoteExecutionRequest<IoValue>;
    pub type RemoteExecutionClosurePlanInput = molten_job_dag_core::offload::RemoteExecutionClosurePlanInput<IoValue>;
    pub type RemoteExecutionClosurePlan = molten_job_dag_core::offload::RemoteExecutionClosurePlan<IoValue>;
    pub type RemoteExecutionAdmissionInput = molten_job_dag_core::offload::RemoteExecutionAdmissionInput<IoValue>;
    pub type RemoteExecutionAdmissionReceipt = molten_job_dag_core::offload::RemoteExecutionAdmissionReceipt<IoValue>;
}

pub use self::core_inputs::*;
pub use self::delegation_types::*;
pub use self::graph_types::*;
pub use self::offload_types::*;
