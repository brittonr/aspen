type FilePath = std::path::PathBuf;
type Outcome<T> = molten::failures::Result<T>;

#[derive(Debug, clap::Subcommand)]
#[octet::sealed_enum]
pub(crate) enum Command {
    Compare {
        #[arg(long)]
        workflow: String,
        #[arg(long)]
        left: FilePath,
        #[arg(long)]
        right: FilePath,
        #[arg(long)]
        out: Option<FilePath>,
    },
    CompareSummary {
        #[arg(long)]
        workflow: String,
        #[arg(long = "left-ref")]
        left_refs: Vec<String>,
        #[arg(long = "right-ref")]
        right_refs: Vec<String>,
        #[arg(long = "left-field")]
        left_fields: Vec<String>,
        #[arg(long = "right-field")]
        right_fields: Vec<String>,
        #[arg(long = "variance")]
        variances: Vec<String>,
        #[arg(long)]
        out: Option<FilePath>,
    },
    Rerun {
        #[arg(long)]
        workflow: String,
        #[arg(long = "left-root")]
        left_root: FilePath,
        #[arg(long = "right-root")]
        right_root: FilePath,
        #[arg(long)]
        command: String,
        #[arg(long = "arg")]
        args: Vec<String>,
        #[arg(long)]
        artifact: FilePath,
        #[arg(long)]
        out: Option<FilePath>,
    },
}

pub(crate) fn run_command(command: Command) -> Outcome<()> {
    match command {
        Command::Compare {
            workflow,
            left,
            right,
            out,
        } => run_compare(CompareInput {
            workflow,
            left,
            right,
            out,
        }),
        Command::CompareSummary {
            workflow,
            left_refs,
            right_refs,
            left_fields,
            right_fields,
            variances,
            out,
        } => run_compare_summary(CompareSummaryInput {
            workflow,
            left_refs,
            right_refs,
            left_fields,
            right_fields,
            variances,
            out,
        }),
        Command::Rerun {
            workflow,
            left_root,
            right_root,
            command,
            args,
            artifact,
            out,
        } => run_rerun(RerunInput {
            workflow,
            left_root,
            right_root,
            command,
            args,
            artifact,
            out,
        }),
    }
}

struct RerunInput {
    workflow: String,
    left_root: FilePath,
    right_root: FilePath,
    command: String,
    args: Vec<String>,
    artifact: FilePath,
    out: Option<FilePath>,
}

struct CompareSummaryInput {
    workflow: String,
    left_refs: Vec<String>,
    right_refs: Vec<String>,
    left_fields: Vec<String>,
    right_fields: Vec<String>,
    variances: Vec<String>,
    out: Option<FilePath>,
}

struct CompareInput {
    workflow: String,
    left: FilePath,
    right: FilePath,
    out: Option<FilePath>,
}

fn run_compare(input: CompareInput) -> Outcome<()> {
    let CompareInput {
        workflow,
        left,
        right,
        out,
    } = input;
    let left_value = crate::app::shared::io::read_preserves_file(&left)?;
    let right_value = crate::app::shared::io::read_preserves_file(&right)?;
    let comparison = molten::drift_core::compare(&molten::drift_core::ComparisonInput {
        left: molten::drift_core::artifact_summary(&workflow, &left_value)?,
        right: molten::drift_core::artifact_summary(&workflow, &right_value)?,
        allowed_variances: Vec::new(),
    })?;
    finish_comparison(comparison, out)
}

fn run_compare_summary(input: CompareSummaryInput) -> Outcome<()> {
    let comparison = molten::drift_core::compare(&molten::drift_core::ComparisonInput {
        left: molten::drift_core::ReceiptSummary {
            workflow: input.workflow.clone(),
            fields: parse_fields(input.left_refs, input.left_fields)?,
        },
        right: molten::drift_core::ReceiptSummary {
            workflow: input.workflow,
            fields: parse_fields(input.right_refs, input.right_fields)?,
        },
        allowed_variances: parse_variances(input.variances)?,
    })?;
    finish_comparison(comparison, input.out)
}

fn run_rerun(input: RerunInput) -> Outcome<()> {
    ensure_fresh_root(&input.left_root)?;
    ensure_fresh_root(&input.right_root)?;
    run_workflow(&input.command, &input.args, &input.left_root, SideLabel("left"))?;
    run_workflow(&input.command, &input.args, &input.right_root, SideLabel("right"))?;
    let left_artifact = input.left_root.join(&input.artifact);
    let right_artifact = input.right_root.join(&input.artifact);
    run_compare(CompareInput {
        workflow: input.workflow,
        left: left_artifact,
        right: right_artifact,
        out: input.out,
    })
}

fn finish_comparison(comparison: molten::drift_core::Comparison, out: Option<FilePath>) -> Outcome<()> {
    let _ = crate::app::shared::io::write_optional_preserves(out.as_ref(), &comparison.value)?;
    println!(
        "deterministic-drift ref={} decision={} diagnostics={}",
        comparison.receipt_ref,
        comparison.decision,
        comparison.diagnostics.len()
    );
    if comparison.decision == "pass" {
        debug_assert!(!comparison.receipt_ref.is_empty());
        debug_assert_eq!(comparison.decision, "pass");
        Ok(())
    } else {
        Err(molten::failures::Failure::invalid_harness(format!(
            "deterministic drift denied: {}",
            comparison
                .diagnostics
                .iter()
                .map(|diagnostic| format!("{}:{}", diagnostic.path, diagnostic.kind))
                .collect::<Vec<_>>()
                .join(",")
        )))
    }
}

fn ensure_fresh_root(root: &std::path::Path) -> Outcome<()> {
    if root.exists() {
        let mut entries = std::fs::read_dir(root).map_err(molten::failures::Failure::from)?;
        if entries.next().is_some() {
            return Err(molten::failures::Failure::invalid_harness(format!(
                "drift rerun root {} must be empty",
                root.display()
            )));
        }
    }
    std::fs::create_dir_all(root).map_err(molten::failures::Failure::from)
}

struct SideLabel<'a>(&'a str);

fn run_workflow(command: &str, args: &[String], root: &std::path::Path, label: SideLabel<'_>) -> Outcome<()> {
    let label = label.0;
    let root_text = root.display().to_string();
    let resolved_args = args.iter().map(|arg| arg.replace("{root}", &root_text)).collect::<Vec<_>>();
    let output = std::process::Command::new(command)
        .args(&resolved_args)
        .output()
        .map_err(molten::failures::Failure::from)?;
    if output.status.success() {
        Ok(())
    } else {
        Err(molten::failures::Failure::invalid_harness(format!(
            "drift rerun {label} command failed with status {}: {}",
            output.status,
            String::from_utf8_lossy(&output.stderr)
        )))
    }
}

fn parse_fields(refs: Vec<String>, fields: Vec<String>) -> Outcome<Vec<molten::drift_core::ReceiptField>> {
    let expected_len = refs.len().saturating_add(fields.len());
    let mut output = Vec::with_capacity(expected_len);
    for pair in refs {
        let (path, value) = split_pair(&pair, PairLabel("left/right ref"))?;
        output.push(molten::drift_core::ReceiptField {
            path,
            value,
            is_ref: true,
        });
    }
    for pair in fields {
        let (path, value) = split_pair(&pair, PairLabel("left/right field"))?;
        output.push(molten::drift_core::ReceiptField {
            path,
            value,
            is_ref: false,
        });
    }
    debug_assert_eq!(output.len(), expected_len);
    debug_assert!(output.iter().all(|f| !f.path.is_empty()));
    Ok(output)
}

fn parse_variances(items: Vec<String>) -> Outcome<Vec<molten::drift_core::AllowedVariance>> {
    let mut output = Vec::with_capacity(items.len());
    for item in items {
        let (path, reason) = split_pair(&item, PairLabel("variance"))?;
        output.push(molten::drift_core::AllowedVariance { path, reason });
    }
    Ok(output)
}

struct PairLabel<'a>(&'a str);

fn split_pair(pair: &str, label: PairLabel<'_>) -> Outcome<(String, String)> {
    let label = label.0;
    let Some((key, value)) = pair.split_once('=') else {
        return Err(molten::failures::Failure::invalid_harness(format!("{label} must use path=value syntax")));
    };
    if key.trim().is_empty() || value.trim().is_empty() {
        return Err(molten::failures::Failure::invalid_harness(format!("{label} path and value must not be empty")));
    }
    Ok((key.to_string(), value.to_string()))
}
