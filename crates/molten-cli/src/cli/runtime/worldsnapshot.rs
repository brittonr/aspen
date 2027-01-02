#[path = "worldsnapshot/ops.rs"]
mod ops;

#[derive(Debug, clap::Subcommand)]
#[octet::sealed_enum]
pub(crate) enum WorldSnapshotCommand {
    /// Capture the closed committed-turn runtime-spine image (no authority grant).
    Capture {
        #[arg(long)]
        image: std::path::PathBuf,
        #[arg(long)]
        state_root: std::path::PathBuf,
        #[arg(long)]
        trusted_signer: String,
        #[arg(long)]
        commit_ref: String,
        #[arg(long)]
        descriptor_out: std::path::PathBuf,
    },
    /// Reconstruct and read back activated state without dispatching effects.
    Readback {
        #[arg(long)]
        state_root: std::path::PathBuf,
        #[arg(long)]
        out: std::path::PathBuf,
    },
    Inspect {
        #[arg(long)]
        descriptor: std::path::PathBuf,
    },
    Compatibility {
        #[arg(long)]
        descriptor: std::path::PathBuf,
        #[arg(long)]
        destination: std::path::PathBuf,
    },
    RestorePlan {
        #[arg(long)]
        descriptor: std::path::PathBuf,
        #[arg(long)]
        destination: std::path::PathBuf,
        #[arg(long)]
        current_admission: bool,
        #[arg(long)]
        out: Option<std::path::PathBuf>,
    },
    ClonePlan {
        #[arg(long)]
        descriptor: std::path::PathBuf,
        #[arg(long)]
        children: u32,
        #[arg(long)]
        out: Option<std::path::PathBuf>,
    },
    Restore {
        #[arg(long)]
        descriptor: std::path::PathBuf,
        #[arg(long)]
        destination: std::path::PathBuf,
        #[arg(long)]
        state_root: std::path::PathBuf,
        #[arg(long)]
        trusted_signer: String,
        #[arg(long)]
        receipt_out: std::path::PathBuf,
    },
}

pub(crate) fn run_world_snapshot_command(command: WorldSnapshotCommand) -> molten::failures::Result<()> {
    match command {
        WorldSnapshotCommand::Capture {
            image,
            state_root,
            trusted_signer,
            commit_ref,
            descriptor_out,
        } => ops::capture(ops::CaptureInput {
            image: &image,
            state_root: &state_root,
            signer: &trusted_signer,
            commit_ref: &commit_ref,
            out: &descriptor_out,
        }),
        WorldSnapshotCommand::Readback { state_root, out } => ops::readback(&state_root, &out),
        WorldSnapshotCommand::Inspect { descriptor } => inspect(&descriptor),
        WorldSnapshotCommand::Compatibility {
            descriptor,
            destination,
        } => compatibility(&descriptor, &destination),
        WorldSnapshotCommand::RestorePlan {
            descriptor,
            destination,
            current_admission,
            out,
        } => restore_plan(&descriptor, &destination, current_admission, out.as_deref()),
        WorldSnapshotCommand::ClonePlan {
            descriptor,
            children,
            out,
        } => clone_plan(&descriptor, children, out.as_deref()),
        WorldSnapshotCommand::Restore {
            descriptor,
            destination,
            state_root,
            trusted_signer,
            receipt_out,
        } => restore(&descriptor, &destination, &state_root, &trusted_signer, &receipt_out),
    }
}

fn inspect(path: &std::path::Path) -> molten::failures::Result<()> {
    let (descriptor, canonical) = ops::load_descriptor(path)?;
    println!("descriptor_ref={}", canonical.artifact_ref);
    println!("class={}", descriptor.class.as_str());
    println!("commit_ref={}", descriptor.commit_ref);
    println!("profile_ref={}", descriptor.profile_ref);
    println!("cohort_ref={}", descriptor.cohort.cohort_ref);
    println!("component_count={}", descriptor.components.len());
    println!("contains_live_handle={}", descriptor.contains_live_handle);
    Ok(())
}

fn compatibility(source: &std::path::Path, destination: &std::path::Path) -> molten::failures::Result<()> {
    let (descriptor, _) = ops::load_descriptor(source)?;
    let (target, _) = ops::load_descriptor(destination)?;
    let report = molten_core::world_snapshot::validate_checkpoint(&descriptor, &target.cohort);
    let canonical = molten::world_snapshot::canonical_checkpoint_compatibility(&report)?;
    println!("compatibility_ref={}", canonical.artifact_ref);
    println!("verdict={}", report.verdict.as_str());
    for issue in &report.issues {
        println!("issue={issue:?}");
    }
    if report.verdict != molten_core::world_snapshot::CompatibilityVerdict::Compatible {
        return Err(molten::failures::Failure::invalid_harness("world snapshot compatibility denied"));
    }
    Ok(())
}

fn restore_plan(
    source: &std::path::Path,
    destination: &std::path::Path,
    current_admission: bool,
    out: Option<&std::path::Path>,
) -> molten::failures::Result<()> {
    let (descriptor, _) = ops::load_descriptor(source)?;
    let (target, _) = ops::load_descriptor(destination)?;
    let admission = if current_admission {
        molten_core::world_snapshot::CurrentAdmission::Admitted
    } else {
        molten_core::world_snapshot::CurrentAdmission::Denied
    };
    let plan = molten_core::world_snapshot::plan_recover(&descriptor, &target.cohort, admission).map_err(|report| {
        molten::failures::Failure::invalid_harness(format!(
            "world snapshot restore planning denied: {:?}",
            report.issues
        ))
    })?;
    let canonical = molten::world_snapshot::canonical_checkpoint_restore_plan(&plan)?;
    debug_assert!(!canonical.artifact_ref.is_empty(), "restore plan artifact_ref must be non-empty");
    debug_assert!(!canonical.bytes.is_empty(), "canonical restore plan bytes must be non-empty");
    ops::write_optional(out, &canonical.bytes)?;
    println!("restore_plan_ref={}", canonical.artifact_ref);
    println!("step_count={}", plan.steps.len());
    for step in plan.steps {
        println!("step={}", step.as_str());
    }
    Ok(())
}

fn clone_plan(source: &std::path::Path, children: u32, out: Option<&std::path::Path>) -> molten::failures::Result<()> {
    let (descriptor, _) = ops::load_descriptor(source)?;
    let child_count = usize::try_from(children)
        .map_err(|_| molten::failures::Failure::invalid_harness("world snapshot child count exceeds usize"))?;
    if child_count == 0 || child_count > molten_core::world_snapshot::MAX_CLONE_CHILDREN {
        return Err(molten::failures::Failure::invalid_harness(
            "world snapshot child count is outside the reviewed bound",
        ));
    }
    let request = molten_core::world_snapshot::ClonePlanRequest {
        parent_ref: descriptor.commit_ref.clone(),
        children: (0..children)
            .map(|index| ops::clone_child(&descriptor, index))
            .collect::<molten::failures::Result<Vec<_>>>()?,
    };
    let canonical = molten::world_snapshot::canonical_checkpoint_clone_plan(&request)?;
    debug_assert_eq!(request.children.len(), child_count, "clone plan children must match requested count");
    debug_assert!(!canonical.bytes.is_empty(), "canonical clone plan bytes must be non-empty");
    ops::write_optional(out, &canonical.bytes)?;
    println!("clone_plan_ref={}", canonical.artifact_ref);
    println!("child_count={children}");
    Ok(())
}

fn restore(
    source: &std::path::Path,
    destination: &std::path::Path,
    state_root: &std::path::Path,
    trusted_signer: &str,
    receipt_out: &std::path::Path,
) -> molten::failures::Result<()> {
    let (descriptor, canonical_descriptor) = ops::load_descriptor(source)?;
    let (target, _) = ops::load_descriptor(destination)?;
    let adapter =
        molten::world_snapshot::EmbeddedLogicalCheckpoint::open(state_root, ops::parse_signer(trusted_signer)?)?;
    let outcome = molten::world_snapshot::restore_local_logical_snapshot(adapter, &descriptor, &target.cohort)?;
    std::fs::write(receipt_out, &outcome.restore.receipt.bytes).map_err(|error| molten::failures::Failure::invalid_harness(format!(
        "activation=completed canonical-receipt=stored receipt-output=failed cleanup=retained-for-reconciliation: {error}"
    )))?;
    println!("decision=restored");
    println!("profile={}", molten::world_snapshot::LOCAL_LOGICAL_RUNTIME_PROFILE);
    println!("descriptor_ref={}", canonical_descriptor.artifact_ref);
    println!("receipt_ref={}", outcome.restore.receipt.artifact_ref);
    println!("runtime_state_ref={}", outcome.runtime.snapshot().snapshot_ref());
    println!("observation_count={}", outcome.restore.observations.len());
    Ok(())
}
