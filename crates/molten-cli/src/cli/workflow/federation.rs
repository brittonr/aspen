type FilePath = std::path::PathBuf;
type Outcome<T> = molten::failures::Result<T>;

#[derive(Debug, clap::Args)]
pub(crate) struct LiveInput {
    #[arg(long)]
    run_root: FilePath,
    /// Independently reviewed DAG conformance execution artifact.
    #[arg(long)]
    dag_conformance_ref: String,
    #[arg(long)]
    fault: Option<String>,
}

#[derive(Debug, clap::Subcommand)]
#[octet::sealed_enum]
pub(crate) enum Command {
    LiveLoopback(LiveInput),
    DistinctProcess {
        #[command(flatten)]
        input: LiveInput,
        #[arg(long)]
        process_binary: FilePath,
    },
    VerifyDetached {
        #[arg(long)]
        receiver_root: FilePath,
        #[arg(long)]
        trusted_context_ref: String,
    },
    #[command(hide = true)]
    FixtureRole {
        #[arg(long)]
        role: String,
        #[arg(long)]
        state_root: FilePath,
        #[arg(long)]
        exchange_root: FilePath,
    },
}

pub(crate) fn run(command: Command) -> Outcome<()> {
    let value = match command {
        Command::LiveLoopback(input) => {
            let run = molten::mesh::liveproof::RunInput {
                run_directory: input.run_root,
                dag_conformance_ref: input.dag_conformance_ref,
            };
            match input.fault.as_deref() {
                Some(fault) => molten::mesh::liveproof::loopback_denial(&run, fault)?,
                None => molten::mesh::liveproof::loopback(&run)?,
            }
        }
        Command::DistinctProcess { input, process_binary } => {
            let run = molten::mesh::liveproof::RunInput {
                run_directory: input.run_root,
                dag_conformance_ref: input.dag_conformance_ref,
            };
            match input.fault.as_deref() {
                Some(fault) => molten::mesh::liveproof::distinct_process_denial(&run, &process_binary, fault)?,
                None => molten::mesh::liveproof::distinct_process(&run, &process_binary)?,
            }
        }
        Command::VerifyDetached {
            receiver_root,
            trusted_context_ref,
        } => molten::mesh::liveproof::verify_detached(&receiver_root, &trusted_context_ref)?,
        Command::FixtureRole {
            role,
            state_root,
            exchange_root,
        } => {
            return molten::mesh::liveproof::role(&role, &state_root, &exchange_root);
        }
    };
    let text = molten::codec::to_text(&value)?;
    let value_ref = molten::codec::canonical_hash(&value)?;
    debug_assert!(!text.is_empty(), "federation output must be non-empty");
    debug_assert!(!value_ref.is_empty(), "federation output canonical hash must be non-empty");
    println!("{text}");
    Ok(())
}
