type FilePath = std::path::PathBuf;

#[derive(Debug, clap::Subcommand)]
#[octet::sealed_enum]
pub(crate) enum Command {
    Manifest {
        #[arg(long, default_value = "coordination:local")]
        service_id: String,
        #[arg(long = "service")]
        services: Vec<String>,
        #[arg(long)]
        control_group_ref: Option<String>,
        #[arg(id = "queue_capacity", long = "queue-capacity", default_value_t = molten::orchestration::DEFAULT_COORDINATION_QUEUE_CAPACITY)]
        max_queue_items: u64,
        #[arg(id = "semaphore_capacity", long = "semaphore-capacity", default_value_t = molten::orchestration::DEFAULT_COORDINATION_SEMAPHORE_CAPACITY)]
        max_semaphore_holders: u64,
        #[arg(id = "rate_limit", long = "rate-limit", default_value_t = molten::orchestration::DEFAULT_COORDINATION_RATE_LIMIT)]
        max_rate_acquisitions: u64,
        #[arg(long, default_value_t = molten::orchestration::DEFAULT_COORDINATION_BARRIER_PARTIES)]
        barrier_parties: u64,
        #[arg(long = "policy-ref")]
        policy_refs: Vec<String>,
        #[arg(long = "resource-ref")]
        resource_refs: Vec<String>,
        #[arg(long)]
        out: Option<FilePath>,
    },
    Request {
        #[arg(long)]
        service: String,
        #[arg(long)]
        operation: String,
        #[arg(long)]
        key: String,
        #[arg(long)]
        client_session: String,
        #[arg(long)]
        operation_id_ref: String,
        #[arg(long, default_value = molten::orchestration::READ_CONSISTENCY_LOCAL_COMMITTED)]
        read_consistency_mode: String,
        #[arg(long)]
        payload: Option<FilePath>,
        #[arg(long = "authority-ref")]
        authority_refs: Vec<String>,
        #[arg(long = "resource-ref")]
        resource_refs: Vec<String>,
        #[arg(long = "policy-ref")]
        policy_refs: Vec<String>,
        #[arg(long)]
        out: Option<FilePath>,
    },
    Apply {
        #[arg(long)]
        manifest: FilePath,
        #[arg(long = "request")]
        requests: Vec<FilePath>,
        #[arg(long)]
        out: FilePath,
    },
    RunFixture {
        #[arg(long)]
        out: FilePath,
    },
    Show {
        artifact: FilePath,
    },
}
