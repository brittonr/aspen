use molten_core::world_operator::*;

#[path = "world/document.rs"]
mod document;
#[path = "world/output.rs"]
mod output;

#[derive(Debug, clap::Subcommand)]
#[octet::sealed_enum]
pub(crate) enum OperatorCommand {
    Plan(PlanArgs),
    Inspect(ReadArgs),
    Checkpoint(MutationArgs),
    Branch(MutationArgs),
    Run(MutationArgs),
    Diff(ReadArgs),
    Conflicts(ReadArgs),
    Replay(ReadArgs),
    Simulate(ReadArgs),
    Verify(ReadArgs),
    Promote(MutationArgs),
    Export(ReadArgs),
    Import(MutationArgs),
    #[command(name = "gc-plan")]
    GarbageCollectionPlan(ReadArgs),
}

#[derive(Debug, clap::Args)]
pub(crate) struct PlanArgs {
    #[arg(long)]
    request: std::path::PathBuf,
    #[arg(long)]
    out: std::path::PathBuf,
    #[arg(long)]
    receipt_out: Option<std::path::PathBuf>,
    #[arg(long)]
    summary_out: Option<std::path::PathBuf>,
}

#[derive(Debug, clap::Args)]
pub(crate) struct ReadArgs {
    #[arg(long)]
    request: std::path::PathBuf,
    #[arg(long)]
    plan_out: std::path::PathBuf,
    #[arg(long)]
    receipt_out: Option<std::path::PathBuf>,
    #[arg(long)]
    summary_out: Option<std::path::PathBuf>,
}

#[derive(Debug, clap::Args)]
pub(crate) struct MutationArgs {
    #[arg(long)]
    request: std::path::PathBuf,
    #[arg(long)]
    plan_out: std::path::PathBuf,
    #[arg(long)]
    summary_out: Option<std::path::PathBuf>,
    #[arg(long)]
    apply_plan_ref: Option<String>,
    #[arg(long)]
    receipt_out: Option<std::path::PathBuf>,
}

// r[impl molten.world_operator.commands]
pub(crate) fn run_operator_command(command: OperatorCommand) -> molten::failures::Result<()> {
    match command {
        OperatorCommand::Plan(args) => plan_complete(args),
        OperatorCommand::Inspect(args) => plan_one(OpsOperationKind::Inspect, args),
        OperatorCommand::Checkpoint(args) => plan_mutation(OpsOperationKind::Checkpoint, args),
        OperatorCommand::Branch(args) => plan_mutation(OpsOperationKind::Branch, args),
        OperatorCommand::Run(args) => plan_mutation(OpsOperationKind::Run, args),
        OperatorCommand::Diff(args) => plan_one(OpsOperationKind::Diff, args),
        OperatorCommand::Conflicts(args) => plan_one(OpsOperationKind::Conflicts, args),
        OperatorCommand::Replay(args) => plan_one(OpsOperationKind::Replay, args),
        OperatorCommand::Simulate(args) => plan_one(OpsOperationKind::Simulate, args),
        OperatorCommand::Verify(args) => plan_one(OpsOperationKind::Verify, args),
        OperatorCommand::Promote(args) => plan_mutation(OpsOperationKind::Promote, args),
        OperatorCommand::Export(args) => plan_one(OpsOperationKind::Export, args),
        OperatorCommand::Import(args) => plan_mutation(OpsOperationKind::Import, args),
        OperatorCommand::GarbageCollectionPlan(args) => plan_one(OpsOperationKind::GarbageCollectionPlan, args),
    }
}

fn plan_complete(args: PlanArgs) -> molten::failures::Result<()> {
    let request = document::read_workflow_request(&args.request)?;
    let run = molten::world_operator::plan_workflow_request(&request)?;
    output::write_plan(&run, &args.out, args.receipt_out.as_deref(), args.summary_out.as_deref())
}

fn plan_one(kind: OpsOperationKind, args: ReadArgs) -> molten::failures::Result<()> {
    let request = document::read_workflow_request(&args.request)?;
    require_one_operation(&request, kind)?;
    let run = molten::world_operator::plan_workflow_request(&request)?;
    output::write_plan(&run, &args.plan_out, args.receipt_out.as_deref(), args.summary_out.as_deref())
}

fn plan_mutation(kind: OpsOperationKind, args: MutationArgs) -> molten::failures::Result<()> {
    let request = document::read_workflow_request(&args.request)?;
    require_one_operation(&request, kind)?;
    let run = molten::world_operator::plan_workflow_request(&request)?;
    output::write_plan(&run, &args.plan_out, args.receipt_out.as_deref(), args.summary_out.as_deref())?;
    let Some(submitted_plan_ref) = args.apply_plan_ref else {
        return Ok(());
    };
    let receipt_out = args.receipt_out.ok_or_else(|| {
        molten::failures::Failure::invalid_harness("world mutation apply requires an explicit receipt output")
    })?;
    output::write_apply_denial(&run, &submitted_plan_ref, &receipt_out)
}

fn require_one_operation(request: &OpsWorkflowCall, expected: OpsOperationKind) -> molten::failures::Result<()> {
    let Some(operation) = request.operations.first() else {
        return Err(molten::failures::Failure::invalid_harness("typed world command requires exactly one operation"));
    };
    if request.operations.len() != 1 || operation.kind != expected {
        return Err(molten::failures::Failure::invalid_harness(
            "typed world command does not match its request operation",
        ));
    }
    Ok(())
}

#[cfg(test)]
#[path = "world/tests.rs"]
mod tests;
