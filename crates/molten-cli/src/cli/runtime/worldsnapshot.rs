#![cfg_attr(
    molten_nightly,
    allow(
        tigerstyle::non_trait_imports,
        reason = "the world-snapshot CLI visibly composes closed operator DTOs and canonical artifacts"
    )
)]
#![cfg_attr(
    molten_nightly,
    allow(
        tigerstyle::path_segment_repetition,
        reason = "the public world-snapshot spelling remains searchable at the command boundary"
    )
)]

use std::path::Path;
use std::path::PathBuf;

use molten::failures::Failure;
use molten::failures::Result;
use molten::world_snapshot::canonical_snapshot_clone_plan;
use molten::world_snapshot::canonical_snapshot_compatibility;
use molten_core::world_snapshot::ClonePlanRequest;
use molten_core::world_snapshot::CompatibilityVerdict;
use molten_core::world_snapshot::MAX_CLONE_CHILDREN;
use molten_core::world_snapshot::plan_restore;
use molten_core::world_snapshot::validate_snapshot;

#[path = "worldsnapshot/ops.rs"]
mod ops;

#[derive(Debug, clap::Subcommand)]
pub(crate) enum WorldSnapshotCommand {
    /// Capture the closed committed-turn runtime-spine image (no authority grant).
    Capture {
        #[arg(long)]
        image: PathBuf,
        #[arg(long)]
        state_root: PathBuf,
        #[arg(long)]
        trusted_signer: String,
        #[arg(long)]
        commit_ref: String,
        #[arg(long)]
        descriptor_out: PathBuf,
    },
    /// Reconstruct and read back activated state without dispatching effects.
    Readback {
        #[arg(long)]
        state_root: PathBuf,
        #[arg(long)]
        out: PathBuf,
    },
    Inspect {
        #[arg(long)]
        descriptor: PathBuf,
    },
    Compatibility {
        #[arg(long)]
        descriptor: PathBuf,
        #[arg(long)]
        destination: PathBuf,
    },
    RestorePlan {
        #[arg(long)]
        descriptor: PathBuf,
        #[arg(long)]
        destination: PathBuf,
        #[arg(long)]
        current_admission: bool,
        #[arg(long)]
        out: Option<PathBuf>,
    },
    ClonePlan {
        #[arg(long)]
        descriptor: PathBuf,
        #[arg(long)]
        children: u32,
        #[arg(long)]
        out: Option<PathBuf>,
    },
    Restore {
        #[arg(long)]
        descriptor: PathBuf,
        #[arg(long)]
        destination: PathBuf,
        #[arg(long)]
        state_root: PathBuf,
        #[arg(long)]
        trusted_signer: String,
        #[arg(long)]
        receipt_out: PathBuf,
    },
}

pub(crate) fn run_world_snapshot_command(command: WorldSnapshotCommand) -> Result<()> {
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

fn inspect(path: &Path) -> Result<()> {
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

fn compatibility(source: &Path, destination: &Path) -> Result<()> {
    let (descriptor, _) = ops::load_descriptor(source)?;
    let (target, _) = ops::load_descriptor(destination)?;
    let report = validate_snapshot(&descriptor, &target.cohort);
    let canonical = canonical_snapshot_compatibility(&report)?;
    println!("compatibility_ref={}", canonical.artifact_ref);
    println!("verdict={}", report.verdict.as_str());
    for issue in &report.issues {
        println!("issue={issue:?}");
    }
    if report.verdict != CompatibilityVerdict::Compatible {
        return Err(Failure::invalid_harness("world snapshot compatibility denied"));
    }
    Ok(())
}

fn restore_plan(source: &Path, destination: &Path, current_admission: bool, out: Option<&Path>) -> Result<()> {
    let (descriptor, _) = ops::load_descriptor(source)?;
    let (target, _) = ops::load_descriptor(destination)?;
    let plan = plan_restore(&descriptor, &target.cohort, current_admission).map_err(|report| {
        Failure::invalid_harness(format!("world snapshot restore planning denied: {:?}", report.issues))
    })?;
    let canonical = molten::world_snapshot::canonical_snapshot_restore_plan(&plan)?;
    ops::write_optional(out, &canonical.bytes)?;
    println!("restore_plan_ref={}", canonical.artifact_ref);
    println!("step_count={}", plan.steps.len());
    for step in plan.steps {
        println!("step={}", step.as_str());
    }
    Ok(())
}

fn clone_plan(source: &Path, children: u32, out: Option<&Path>) -> Result<()> {
    let (descriptor, _) = ops::load_descriptor(source)?;
    let child_count =
        usize::try_from(children).map_err(|_| Failure::invalid_harness("world snapshot child count exceeds usize"))?;
    if child_count == 0 || child_count > MAX_CLONE_CHILDREN {
        return Err(Failure::invalid_harness("world snapshot child count is outside the reviewed bound"));
    }
    let request = ClonePlanRequest {
        parent_ref: descriptor.commit_ref.clone(),
        children: (0..children).map(|index| ops::clone_child(&descriptor, index)).collect::<Result<Vec<_>>>()?,
    };
    let canonical = canonical_snapshot_clone_plan(&request)?;
    ops::write_optional(out, &canonical.bytes)?;
    println!("clone_plan_ref={}", canonical.artifact_ref);
    println!("child_count={children}");
    Ok(())
}

fn restore(
    source: &Path,
    destination: &Path,
    state_root: &Path,
    trusted_signer: &str,
    receipt_out: &Path,
) -> Result<()> {
    let (descriptor, canonical_descriptor) = ops::load_descriptor(source)?;
    let (target, _) = ops::load_descriptor(destination)?;
    let adapter = molten::world_snapshot::LocalLogicalSnapshot::open(state_root, ops::parse_signer(trusted_signer)?)?;
    let outcome = molten::world_snapshot::restore_local_logical_snapshot(adapter, &descriptor, &target.cohort)?;
    std::fs::write(receipt_out, &outcome.restore.receipt.bytes).map_err(|error| Failure::invalid_harness(format!(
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
