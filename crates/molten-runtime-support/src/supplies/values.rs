//! The shell's binding of the `molten-resources-core` grant, backpressure, and runtime-limit
//! kernels: each keeps the `molten_node_host::error::Result` signature and converts a kernel
//! refusal with `Failure::from_kernel`, so its class (`InvalidHarness`) and exact text are
//! unchanged. Values are canonical `PackedValue`s; `molten_preserves_shell::iovalue_from_packed`
//! bridges them to `IOValue`.

use molten_resources_core::budgets::*;
use molten_resources_core::grants::*;

type Failure = molten_node_host::error::Failure;
type PackedValue = molten_preserves_core::model::PackedValue;
type Result<T, E = Failure> = std::result::Result<T, E>;

pub fn resource_grant_value(input: &ResourceGrantInput) -> Result<PackedValue> {
    molten_resources_core::grants::resource_grant_value(input).map_err(Failure::from_kernel)
}

pub fn parse_resource_grant(value: &PackedValue) -> Result<ResourceGrant> {
    molten_resources_core::grants::parse_resource_grant(value).map_err(Failure::from_kernel)
}

pub fn consume_resource(input: &ConsumeInput<'_>) -> Result<ResourceDecision> {
    molten_resources_core::grants::consume_resource(input).map_err(Failure::from_kernel)
}

pub fn parse_consumption(value: &PackedValue) -> Result<ResourceConsumption> {
    molten_resources_core::grants::parse_consumption(value).map_err(Failure::from_kernel)
}

pub fn apply_mailbox_backpressure(queue: &[String], message_ref: &str, max_slots: u64) -> Result<MailboxDecision> {
    molten_resources_core::grants::apply_mailbox_backpressure(queue, message_ref, max_slots)
        .map_err(Failure::from_kernel)
}

pub fn enforce_assertion_bound(current: u64, max_assertions: u64, assertion_ref: &str) -> Result<ResourceDecision> {
    molten_resources_core::grants::enforce_assertion_bound(current, max_assertions, assertion_ref)
        .map_err(Failure::from_kernel)
}

pub fn deterministic_schedule(tasks: &[SchedulerTask], quantum: u64) -> Result<PackedValue> {
    molten_resources_core::grants::deterministic_schedule(tasks, quantum).map_err(Failure::from_kernel)
}

pub fn adapter_budget_decision(kind: &str, requested: u64, budget_cap: u64, context: &str) -> Result<ResourceDecision> {
    molten_resources_core::grants::adapter_budget_decision(kind, requested, budget_cap, context)
        .map_err(Failure::from_kernel)
}

/// Place job stages in order while slots remain; the job DAG's stage planner calls this.
pub fn plan_job_stages(stages: &[(&str, u64)], available_slots: u64) -> Result<Vec<String>> {
    molten_resources_core::grants::plan_job_stages(stages, available_slots).map_err(Failure::from_kernel)
}

pub fn admit_limit_profile(input: RuntimeLimitAdmissionInput<'_>) -> Result<RuntimeLimitAdmission> {
    molten_resources_core::budgets::admit_runtime_limits(input).map_err(Failure::from_kernel)
}
