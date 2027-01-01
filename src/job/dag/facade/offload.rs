//! `IOValue` faces of the kernel's remote-execution closure descriptors, requests, receiver-side
//! closure plans, and admission receipts.

fn denied(error: molten_job_dag_core::denial::WorkflowError) -> super::super::MoltenError {
    super::super::bridge::convert::denied(error)
}

fn packed_value(value: super::super::IoValue) -> super::super::Result<molten_preserves_core::model::PackedValue> {
    super::super::bridge::convert::packed(&value)
}

pub fn remote_execution_closure_descriptor_value(
    input: &super::super::RemoteExecutionClosureDescriptorInput,
) -> super::super::Result<super::super::IoValue> {
    let value = molten_job_dag_core::offload::remote_execution_closure_descriptor_value(input).map_err(denied)?;
    super::super::bridge::convert::shell(value)
}

pub fn parse_remote_execution_closure_descriptor(
    value: &super::super::IoValue,
) -> super::super::Result<super::super::RemoteExecutionClosureDescriptor> {
    let packed = super::super::bridge::convert::packed(value)?;
    let descriptor =
        molten_job_dag_core::offload::parse_remote_execution_closure_descriptor(&packed).map_err(denied)?;
    descriptor.map_values(&mut super::super::bridge::convert::shell)
}

pub fn remote_execution_request_value(
    input: &super::super::RemoteExecutionRequestInput,
) -> super::super::Result<super::super::IoValue> {
    let input = input.clone().map_values(&mut packed_value)?;
    let value =
        molten_job_dag_core::offload::remote_execution_request_value(&input, &super::super::bridge::ports::ValueOrder)
            .map_err(denied)?;
    super::super::bridge::convert::shell(value)
}

pub fn parse_remote_execution_request(
    value: &super::super::IoValue,
) -> super::super::Result<super::super::RemoteExecutionRequest> {
    let packed = super::super::bridge::convert::packed(value)?;
    let request = molten_job_dag_core::offload::parse_remote_execution_request(&packed).map_err(denied)?;
    request.map_values(&mut super::super::bridge::convert::shell)
}

pub fn plan_remote_execution_closure(
    input: super::super::RemoteExecutionClosurePlanInput,
) -> super::super::Result<super::super::RemoteExecutionClosurePlan> {
    let input = input.map_values(&mut packed_value)?;
    let plan = molten_job_dag_core::offload::plan_remote_execution_closure(input).map_err(denied)?;
    plan.map_values(&mut super::super::bridge::convert::shell)
}

pub fn parse_remote_execution_closure_plan(
    value: &super::super::IoValue,
) -> super::super::Result<super::super::RemoteExecutionClosurePlan> {
    let packed = super::super::bridge::convert::packed(value)?;
    let plan = molten_job_dag_core::offload::parse_remote_execution_closure_plan(&packed).map_err(denied)?;
    plan.map_values(&mut super::super::bridge::convert::shell)
}

pub fn admit_remote_execution(
    input: super::super::RemoteExecutionAdmissionInput,
) -> super::super::Result<super::super::RemoteExecutionAdmissionReceipt> {
    let input = input.map_values(&mut packed_value)?;
    let receipt = molten_job_dag_core::offload::admit_remote_execution(input).map_err(denied)?;
    receipt.map_values(&mut super::super::bridge::convert::shell)
}

pub fn parse_remote_execution_admission_receipt(
    value: &super::super::IoValue,
) -> super::super::Result<super::super::RemoteExecutionAdmissionReceipt> {
    let packed = super::super::bridge::convert::packed(value)?;
    let receipt = molten_job_dag_core::offload::parse_remote_execution_admission_receipt(&packed).map_err(denied)?;
    receipt.map_values(&mut super::super::bridge::convert::shell)
}
