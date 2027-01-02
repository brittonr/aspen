mod counter;
mod credentials;
mod operations;
mod operator;
mod service;
mod source;

#[derive(clap::Parser)]
#[command(
    about = "Author an Aspen experimental native recovery or addressable-counter cohort from an independently signed actual Nix output"
)]
pub struct Cli {
    #[command(subcommand)]
    pub command: Command,
}

#[derive(clap::Subcommand)]
#[octet::sealed_enum]
pub enum Command {
    Create(Arguments),
    Authorize(credentials::Arguments),
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, clap::ValueEnum)]
#[octet::sealed_enum]
pub enum Profile {
    #[default]
    NativeFixture,
    Counter,
}

impl Profile {
    fn executable(self) -> &'static str {
        match self {
            Self::NativeFixture => "bin/molten-native-extension-fixture",
            Self::Counter => "bin/molten-addressable-counter",
        }
    }
}

#[derive(clap::Args)]
pub struct Arguments {
    /// The existing native fixture remains the default; counter selects its measured effect-free
    /// guest.
    #[arg(long, value_enum, default_value = "native-fixture")]
    pub profile: Profile,
    #[arg(long, required_if_eq("profile", "counter"))]
    pub actor_namespace_ref: Option<String>,
    #[arg(long, required_if_eq("profile", "counter"))]
    pub actor_type: Option<String>,
    #[arg(long, required_if_eq("profile", "counter"))]
    pub actor_key: Option<String>,
    #[arg(long, required_if_eq("profile", "counter"))]
    pub counter_placement: Option<std::path::PathBuf>,
    #[arg(long)]
    pub source_trust: std::path::PathBuf,
    #[arg(long)]
    pub signed_output: std::path::PathBuf,
    #[arg(long)]
    pub issuer_key: std::path::PathBuf,
    #[arg(long)]
    pub holder_key: std::path::PathBuf,
    #[arg(long)]
    pub policy: std::path::PathBuf,
    #[arg(long)]
    pub output_parent: std::path::PathBuf,
    #[arg(long)]
    pub name: String,
}

pub fn run(cli: Cli) -> molten::failures::Result<()> {
    match cli.command {
        Command::Create(args) => create(args),
        Command::Authorize(args) => credentials::authorize(args),
    }
}

fn create(args: Arguments) -> molten::failures::Result<()> {
    let actor_key = counter::selected_key(&args)?;
    let source = source::prepare(&args)?;
    let mut operator = operator::Authority::open(&args.issuer_key, &args.holder_key, &args.policy, &source.root)?;
    let policy_ref =
        source::record(&source.root, "node-service-host-policy-v1", vec![molten::codec::string(&operator.policy)])?;
    let elapsed_ref = source::record(&source.root, "experimental-admitted-logical-time-source-v1", vec![
        molten::codec::string(&source.validation.selected_output_validation_ref),
        molten::codec::string(&policy_ref),
        molten::codec::string(operator.issuer_did()?),
        molten::codec::string("explicit-signed-operation-ticks-not-wall-clock"),
    ])?;
    if let Some(key) = actor_key {
        return counter::create(
            &source,
            &mut operator,
            counter::CreateRefs {
                policy: &policy_ref,
                elapsed: &elapsed_ref,
            },
            key,
        );
    }
    let mut definitions = molten::testbed::composition::group_definitions()?;
    definitions.group.elapsed_source_ref = elapsed_ref.clone();
    let sibling_group = sibling_recovery_group(&definitions.sibling_facade.service_id, elapsed_ref);
    let context = service::Context::new(&source, &operator, &policy_ref)?;
    let mut services = Vec::with_capacity(3);
    for member in &definitions.group.members {
        services.push(service::build(&context, &member.member_id, &definitions.group, false)?);
    }
    services.push(service::build(&context, &definitions.sibling_facade.service_id, &sibling_group, false)?);
    let mut next = service::build(&context, &definitions.group.members[0].member_id, &definitions.group, true)?;
    next.context.instance_id = services[0].context.instance_id.clone();
    let bundle = molten::node_service_host::codec::Bundle {
        replacements: vec![molten::node_service_host::codec::ReplacementInput {
            previous_manifest_ref: services[0].executable.manifest_ref.clone(),
            service: next,
        }],
        services,
    };
    let bytes = molten::node_service_host::codec::encode(&bundle)?;
    operations::publish(&source.root, &bundle)?;
    let bundle_ref = molten::codec::content_ref_from_bytes(&bytes);
    debug_assert!(!bundle.services.is_empty());
    debug_assert!(!bundle_ref.is_empty());
    source.root.write_new(&molten::node_state::RelativePath::parse("admission.preserves")?, &bytes)?;
    operator.publish(&source.root, &bundle_ref, &source.validation)?;
    write_cohort_receipt(&source, &bundle_ref)
}

fn sibling_recovery_group(
    member_id: &str,
    elapsed_source_ref: String,
) -> molten::system_extension::RecoveryGroupDeclaration {
    molten::system_extension::RecoveryGroupDeclaration {
        group_id: "molten.composition.sibling-group".to_string(),
        members: vec![molten::system_extension::RecoveryGroupMember {
            member_id: member_id.to_string(),
            restart_class: molten::system_extension::RestartClass::Permanent,
            after: Vec::new(),
        }],
        window_ticks: 100,
        backoff_ticks: 5,
        max_restarts_per_member: 4,
        max_restarts_per_group: 3,
        elapsed_source_ref,
    }
}

fn write_cohort_receipt(source: &source::Prepared, bundle_ref: &str) -> molten::failures::Result<()> {
    let receipt = molten::codec::record("experimental-service-host-cohort-authored-v1", vec![
        molten::codec::string(bundle_ref),
        molten::codec::string(&source.validation.selected_output_validation_ref),
        molten::codec::string(&source.validation.expected_startup_validation_ref),
        molten::codec::string(&source.callback_ref),
        molten::codec::string("not-a-runtime-test-or-production-admission"),
    ]);
    source.root.write_new(
        &molten::node_state::RelativePath::parse("authoring-receipt.preserves")?,
        &molten::codec::canonical_bytes(&receipt)?,
    )?;
    println!("{}", molten::codec::to_text(&receipt)?);
    Ok(())
}

fn invalid(message: impl Into<String>) -> molten::failures::Failure {
    molten::failures::Failure::invalid_harness(message)
}
