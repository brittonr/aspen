type FilePath = std::path::PathBuf;

#[derive(Debug, clap::Subcommand)]
#[octet::sealed_enum]
pub(crate) enum Command {
    Show {
        report: FilePath,
    },
    Validate {
        report: FilePath,
        #[arg(long)]
        failure_out: Option<FilePath>,
    },
}
