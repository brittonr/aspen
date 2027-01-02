type Command = super::UpgradeCommand;
type FilePath = std::path::PathBuf;
type Outcome<T> = molten::failures::Result<T>;

struct CreateInput {
    plan: FilePath,
    store: FilePath,
    receipt_out: Option<FilePath>,
}

struct SetNameInput {
    store: FilePath,
    name: String,
    artifact_ref: String,
    receipt_out: Option<FilePath>,
}

struct RunTaskInput {
    store: FilePath,
    ledger: FilePath,
    plan_ref: String,
    task_id: String,
    receipt_out: Option<FilePath>,
}

struct RollbackInput {
    store: FilePath,
    plan_ref: String,
    task_id: String,
    receipt_out: Option<FilePath>,
}

struct CleanupCheckInput {
    store: FilePath,
    ledger: FilePath,
    registry: Option<FilePath>,
    artifact_ref: String,
    receipt_out: Option<FilePath>,
}

struct RefSpec<'a> {
    kind: &'a str,
    label: &'a str,
}

pub(super) fn run(command: Command) -> Outcome<()> {
    match command {
        command @ Command::PlanNameMove { .. } => plan_name_move(command),
        Command::Create {
            plan,
            store,
            receipt_out,
        } => create(CreateInput {
            plan,
            store,
            receipt_out,
        }),
        Command::SetName {
            store,
            name,
            artifact_ref,
            receipt_out,
        } => set_name(SetNameInput {
            store,
            name,
            artifact_ref,
            receipt_out,
        }),
        Command::RunTask {
            store,
            ledger,
            plan_ref,
            task_id,
            receipt_out,
        } => run_task(RunTaskInput {
            store,
            ledger,
            plan_ref,
            task_id,
            receipt_out,
        }),
        Command::Rollback {
            store,
            plan_ref,
            task_id,
            receipt_out,
        } => rollback(RollbackInput {
            store,
            plan_ref,
            task_id,
            receipt_out,
        }),
        Command::Status { store, plan_ref } => status(store, plan_ref),
        Command::CleanupCheck {
            store,
            ledger,
            registry,
            artifact_ref,
            receipt_out,
        } => cleanup_check(CleanupCheckInput {
            store,
            ledger,
            registry,
            artifact_ref,
            receipt_out,
        }),
    }
}

fn plan_name_move(command: Command) -> Outcome<()> {
    let Command::PlanNameMove {
        ledger,
        registry,
        session_id,
        name,
        from_ref,
        to_ref,
        source_gate_receipts,
        out,
    } = command
    else {
        return Err(wrong_handler("plan-name-move"));
    };
    if source_gate_receipts.is_empty() {
        return Err(molten::failures::Failure::invalid_harness(
            "upgrade plan-name-move requires --source-gate-receipt for strict Octet source-gate validation",
        ));
    }
    let source_gate_receipt_values = source_gate_receipts
        .iter()
        .map(|path| crate::app::shared::io::read_preserves_file(path))
        .collect::<Outcome<Vec<_>>>()?;
    let plan = molten::migrations::name_move_plan_value_with_registry(
        registry.as_deref(),
        &ledger,
        &molten::migrations::NameMovePlanInput {
            session_id,
            name: name.clone(),
            from_ref,
            to_ref,
            initiator_ref: build_upgrade_ref(RefSpec {
                kind: "initiator",
                label: &name,
            })?,
            capability_refs: vec![build_upgrade_ref(RefSpec {
                kind: "capability",
                label: &name,
            })?],
            policy_refs: vec![build_upgrade_ref(RefSpec {
                kind: "policy",
                label: &name,
            })?],
            evidence_refs: vec![build_upgrade_ref(RefSpec {
                kind: "transcript",
                label: &name,
            })?],
            source_gate_receipt_values,
        },
    )?;
    let plan_ref = molten::codec::canonical_hash(&plan)?;
    debug_assert!(!plan_ref.is_empty(), "upgrade plan ref must be non-empty");
    debug_assert!(!source_gate_receipts.is_empty(), "upgrade plan requires source-gate receipts");
    crate::app::shared::io::write_file(&out, &molten::codec::to_text(&plan)?)?;
    println!("upgrade plan-name-move ok plan={} out={}", plan_ref, out.display());
    Ok(())
}

fn create(input: CreateInput) -> Outcome<()> {
    let CreateInput {
        plan,
        store,
        receipt_out,
    } = input;
    let plan_value = crate::app::shared::io::read_preserves_file(&plan)?;
    let created =
        molten::migrations::create_session(&molten::local_store::UpgradeStoreRoot::open(&store)?, &plan_value)?;
    crate::app::shared::io::emit_named_receipt(receipt_out.as_ref(), "upgrade receipt", &created.receipt.value)?;
    println!(
        "upgrade create ok session={} plan={} tasks={} store={}",
        created.plan.session_id,
        created.plan.plan_ref,
        created.plan.tasks.len(),
        store.display()
    );
    Ok(())
}

fn set_name(input: SetNameInput) -> Outcome<()> {
    let SetNameInput {
        store,
        name,
        artifact_ref,
        receipt_out,
    } = input;
    let receipt = molten::migrations::set_name_pointer(
        &molten::local_store::UpgradeStoreRoot::open(&store)?,
        molten::migrations::NamePointerTarget {
            name: &name,
            artifact_ref: &artifact_ref,
        },
    )?;
    crate::app::shared::io::emit_named_receipt(receipt_out.as_ref(), "upgrade receipt", &receipt.value)?;
    println!("upgrade set-name ok name={} artifact={} store={}", name, artifact_ref, store.display());
    Ok(())
}

fn run_task(input: RunTaskInput) -> Outcome<()> {
    let executed = molten::migrations::execute_task(
        &molten::local_store::UpgradeStoreRoot::open(&input.store)?,
        &input.ledger,
        molten::migrations::PlanTaskKey {
            plan_ref: &input.plan_ref,
            task_id: &input.task_id,
        },
    )?;
    crate::app::shared::io::emit_named_receipt(input.receipt_out.as_ref(), "upgrade receipt", &executed.receipt.value)?;
    println!(
        "upgrade run-task ok plan={} task={} kind={} decision={}",
        executed.plan_ref, executed.task_id, executed.task_kind, executed.receipt.decision
    );
    Ok(())
}

fn rollback(input: RollbackInput) -> Outcome<()> {
    let receipt = molten::migrations::rollback_task(
        &molten::local_store::UpgradeStoreRoot::open(&input.store)?,
        molten::migrations::PlanTaskKey {
            plan_ref: &input.plan_ref,
            task_id: &input.task_id,
        },
    )?;
    debug_assert!(!receipt.decision.is_empty(), "upgrade rollback decision must be non-empty");
    debug_assert!(!receipt.receipt_ref.is_empty(), "upgrade rollback receipt ref must be non-empty");
    crate::app::shared::io::emit_named_receipt(input.receipt_out.as_ref(), "upgrade receipt", &receipt.value)?;
    println!(
        "upgrade rollback {} plan={} task={} receipt={}",
        receipt.decision, input.plan_ref, input.task_id, receipt.receipt_ref
    );
    Ok(())
}

fn status(store: FilePath, plan_ref: String) -> Outcome<()> {
    let status = molten::migrations::status(&molten::local_store::UpgradeStoreRoot::open_existing(&store)?, &plan_ref)?;
    println!(
        "upgrade status session={} plan={} remaining={}",
        status.session_id,
        status.plan_ref,
        status.remaining_task_ids.len()
    );
    for task in status.tasks {
        println!(
            "{} {} {} {}",
            task.task_id,
            task.kind,
            if task.done { "done" } else { "todo" },
            task.receipt_ref.as_deref().unwrap_or("-")
        );
    }
    Ok(())
}

fn cleanup_check(input: CleanupCheckInput) -> Outcome<()> {
    let receipt = molten::migrations::cleanup_admission_with_registry(
        &molten::local_store::UpgradeStoreRoot::open(&input.store)?,
        &input.ledger,
        input.registry.as_deref(),
        &input.artifact_ref,
    )?;
    crate::app::shared::io::emit_named_receipt(input.receipt_out.as_ref(), "upgrade receipt", &receipt.value)?;
    println!(
        "upgrade cleanup-check {} artifact={} receipt={}",
        receipt.decision, input.artifact_ref, receipt.receipt_ref
    );
    Ok(())
}

fn build_upgrade_ref(spec: RefSpec<'_>) -> Outcome<String> {
    molten::codec::canonical_hash(&molten::codec::record("upgrade-cli-ref", vec![
        molten::codec::string(spec.kind),
        molten::codec::string(spec.label),
    ]))
}

fn wrong_handler(name: &str) -> molten::failures::Failure {
    molten::failures::Failure::invalid_harness(format!("upgrade {name} handler called with another command"))
}
