//! The public job records: the kernel's record types, instantiated with the shell's `IOValue`
//! where they carry values, and re-exported unchanged where they carry none.

type IoValue = preserves::IOValue;

pub use molten_job_dag_core::delegation::JobWorkerRequestValueInput;
pub use molten_job_dag_core::delegation::JobWorkerScheduleReceiptValueInput;
pub use molten_job_dag_core::graph::EdgeValueInput;
pub use molten_job_dag_core::graph::JobEdge;
pub use molten_job_dag_core::intake::AdmissionRequestValueInput;
pub use molten_job_dag_core::intake::BlobRefJobSubmissionValueInput;
pub use molten_job_dag_core::intake::ExecutionRequestValueInput;
pub use molten_job_dag_core::intake::JobContentRef;
pub use molten_job_dag_core::intake::OutputRequestValueInput;
pub use molten_job_dag_core::intake::SyncRequestValueInput;
pub use molten_job_dag_core::offload::RemoteExecutionClosureDescriptorInput;
pub use molten_job_dag_core::outcomes::JobAdmissionStageVerdict;

pub type JobDag = molten_job_dag_core::graph::JobDag<IoValue>;
pub type JobNode = molten_job_dag_core::graph::JobNode<IoValue>;
pub type NodeValueInput<'a> = molten_job_dag_core::graph::NodeValueInput<'a, IoValue>;
pub type DagValueInput<'a> = molten_job_dag_core::graph::DagValueInput<'a, IoValue>;

pub type JobOutputRequest = molten_job_dag_core::intake::JobOutputRequest<IoValue>;
pub type JobSyncRequest = molten_job_dag_core::intake::JobSyncRequest<IoValue>;
pub type JobAdmissionRequest = molten_job_dag_core::intake::JobAdmissionRequest<IoValue>;
pub type JobExecutionRequest = molten_job_dag_core::intake::JobExecutionRequest<IoValue>;
pub type BlobRefJobSubmission = molten_job_dag_core::intake::BlobRefJobSubmission<IoValue>;

pub type JobPlan = molten_job_dag_core::estimates::JobPlan<IoValue>;
pub type JobProfile = molten_job_dag_core::estimates::JobProfile<IoValue>;
pub type JobFusionPreview = molten_job_dag_core::estimates::JobFusionPreview<IoValue>;

pub type JobReceipt = molten_job_dag_core::outcomes::JobReceipt<IoValue>;
pub type JobAdmissionReceipt = molten_job_dag_core::outcomes::JobAdmissionReceipt<IoValue>;

pub type JobWorkerRequest = molten_job_dag_core::delegation::JobWorkerRequest<IoValue>;
pub type JobWorkerResult = molten_job_dag_core::delegation::JobWorkerResult<IoValue>;
pub type JobWorkerReceipt = molten_job_dag_core::delegation::JobWorkerReceipt<IoValue>;
pub type JobWorkerScheduleReceipt = molten_job_dag_core::delegation::JobWorkerScheduleReceipt<IoValue>;
pub type JobWorkerScheduleReplayInput<'a> = molten_job_dag_core::delegation::JobWorkerScheduleReplayInput<'a, IoValue>;
pub type JobWorkerScheduleReplayReport = molten_job_dag_core::delegation::JobWorkerScheduleReplayReport<IoValue>;

pub type RemoteExecutionClosureDescriptor = molten_job_dag_core::offload::RemoteExecutionClosureDescriptor<IoValue>;
pub type RemoteExecutionRequestInput = molten_job_dag_core::offload::RemoteExecutionRequestInput<IoValue>;
pub type RemoteExecutionRequest = molten_job_dag_core::offload::RemoteExecutionRequest<IoValue>;
pub type RemoteExecutionClosurePlanInput = molten_job_dag_core::offload::RemoteExecutionClosurePlanInput<IoValue>;
pub type RemoteExecutionClosurePlan = molten_job_dag_core::offload::RemoteExecutionClosurePlan<IoValue>;
pub type RemoteExecutionAdmissionInput = molten_job_dag_core::offload::RemoteExecutionAdmissionInput<IoValue>;
pub type RemoteExecutionAdmissionReceipt = molten_job_dag_core::offload::RemoteExecutionAdmissionReceipt<IoValue>;
