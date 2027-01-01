type FilePath = std::path::PathBuf;

#[derive(Debug, clap::Subcommand)]
#[octet::sealed_enum]
pub(crate) enum Top {
    RunFixture {
        #[arg(long)]
        out: FilePath,
    },
    Show {
        artifact: FilePath,
    },
}
