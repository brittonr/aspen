type Outcome<T> = molten::failures::Result<T>;
type FilePath = std::path::PathBuf;

const CLI_TICK: u64 = 1;

#[derive(Debug, clap::Subcommand)]
#[octet::sealed_enum]
pub(crate) enum Command {
    InviteCreate {
        #[arg(long)]
        peer: String,
        #[arg(long)]
        out: FilePath,
    },
    InviteAccept {
        #[arg(long)]
        peer: String,
        #[arg(long)]
        out: FilePath,
    },
    Connect {
        #[arg(long)]
        peer: String,
        #[arg(long)]
        out: FilePath,
    },
    Status {
        #[arg(long)]
        peer: String,
    },
    Revoke {
        #[arg(long)]
        peer: String,
        #[arg(long)]
        out: FilePath,
    },
    Diagnose {
        #[arg(long)]
        peer: String,
    },
}

pub(crate) fn run(command: Command) -> Outcome<()> {
    match command {
        Command::InviteCreate { peer, out } => write_transition(peer, molten::peering::StateKind::Invited, out),
        Command::InviteAccept { peer, out } => write_transition(peer, molten::peering::StateKind::Admitted, out),
        Command::Connect { peer, out } => write_transition(peer, molten::peering::StateKind::Connected, out),
        Command::Status { peer } => {
            let session = base_record(&peer, molten::peering::StateKind::Discovered)?;
            println!("peer status peer={} state={} session={}", peer, session.state.as_str(), session.session_ref);
            Ok(())
        }
        Command::Revoke { peer, out } => write_transition(peer, molten::peering::StateKind::Revoked, out),
        Command::Diagnose { peer } => {
            let session_ref = synthetic_ref(&peer)?;
            let denial = molten::peering::record_as_authority_denial(molten::peering::SessionDenialRequest {
                session_ref: &session_ref,
                operation: "diagnose",
            })?;
            println!(
                "peer diagnose peer={} decision={} diagnostics={}",
                peer,
                denial.decision,
                denial.diagnostics.len()
            );
            Ok(())
        }
    }
}

fn write_transition(peer: String, target: molten::peering::StateKind, out: FilePath) -> Outcome<()> {
    let authority_ref = synthetic_ref("authority")?;
    let bootstrap_ref = synthetic_ref("bootstrap")?;
    let prior = base_record(&peer, prior_state(target))?;
    let receipt = molten::peering::apply_transition(&molten::peering::TransitionInput {
        prior,
        event: event_for_target(target),
        target,
        observed_topic: "node-control".to_string(),
        at_tick: CLI_TICK,
        required_bootstrap_ref: Some(bootstrap_ref),
        required_authority_ref: Some(authority_ref.clone()),
        required_recovery_ref: None,
        revocation_ref: revocation_for_target(target, authority_ref),
    })?;
    std::fs::write(&out, molten::codec::to_text(&receipt.value)?)?;
    println!(
        "peer transition peer={} target={} decision={} receipt={} out={}",
        peer,
        target.as_str(),
        receipt.decision,
        receipt.receipt_ref,
        out.display()
    );
    debug_assert!(!receipt.receipt_ref.is_empty());
    debug_assert!(out.exists());
    Ok(())
}

fn event_for_target(target: molten::peering::StateKind) -> molten::peering::EventKind {
    match target {
        molten::peering::StateKind::Invited => molten::peering::EventKind::Invite,
        molten::peering::StateKind::Admitted => molten::peering::EventKind::Admit,
        molten::peering::StateKind::Connected => molten::peering::EventKind::Connect,
        molten::peering::StateKind::Revoked => molten::peering::EventKind::Revoke,
        molten::peering::StateKind::Expired => molten::peering::EventKind::Expire,
        molten::peering::StateKind::Quarantined => molten::peering::EventKind::Quarantine,
        molten::peering::StateKind::Discovered
        | molten::peering::StateKind::Handshaking
        | molten::peering::StateKind::Negotiated => molten::peering::EventKind::Recover,
    }
}

fn revocation_for_target(target: molten::peering::StateKind, authority_ref: String) -> Option<String> {
    if target == molten::peering::StateKind::Revoked {
        Some(authority_ref)
    } else {
        None
    }
}

fn prior_state(target: molten::peering::StateKind) -> molten::peering::StateKind {
    match target {
        molten::peering::StateKind::Invited => molten::peering::StateKind::Discovered,
        molten::peering::StateKind::Admitted => molten::peering::StateKind::Negotiated,
        molten::peering::StateKind::Connected => molten::peering::StateKind::Admitted,
        molten::peering::StateKind::Revoked => molten::peering::StateKind::Connected,
        other => other,
    }
}

fn base_record(peer: &str, state: molten::peering::StateKind) -> Outcome<molten::peering::Record> {
    Ok(molten::peering::Record {
        peer_ref: synthetic_ref(peer)?,
        session_ref: synthetic_ref(&format!("session:{peer}"))?,
        topic: "node-control".to_string(),
        state,
        bootstrap_refs: vec![synthetic_ref("bootstrap")?],
        capability_refs: vec![synthetic_ref("capability")?],
        authority_refs: vec![synthetic_ref("authority")?],
        policy_refs: vec![synthetic_ref("policy")?],
        resource_refs: vec![synthetic_ref("resource")?],
        diagnostics: Vec::new(),
    })
}

fn synthetic_ref(label: &str) -> Outcome<String> {
    molten::codec::canonical_hash(&molten::codec::record("peer-cli-ref", vec![molten::codec::string(label)]))
}
