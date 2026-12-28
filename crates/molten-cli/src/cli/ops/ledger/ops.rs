type Chain = super::command::Chain;
type Command = super::command::Command;
type Outcome<T> = molten::failures::Result<T>;

pub(super) fn run_ledger(command: Command) -> Outcome<()> {
    match command {
        Command::Import {
            artifact,
            ledger,
            receipt_out,
        } => {
            let artifact_value = crate::cli::shared::io::read_preserves_file(&artifact)?;
            let imported = molten::journal::import_artifact(&ledger, &artifact_value)?;
            crate::cli::shared::io::emit_named_receipt(
                receipt_out.as_ref(),
                "ledger import receipt",
                &imported.receipt_value,
            )?;
            println!(
                "ledger import ok artifact={} kind={} ledger={}",
                imported.artifact_ref,
                imported.artifact_kind,
                ledger.display()
            );
            Ok(())
        }
        Command::Export {
            artifact_ref,
            ledger,
            out,
            receipt_out,
        } => {
            let exported = molten::journal::export_artifact(&ledger, &artifact_ref, &out)?;
            crate::cli::shared::io::emit_named_receipt(
                receipt_out.as_ref(),
                "ledger export receipt",
                &exported.receipt_value,
            )?;
            println!(
                "ledger export ok artifact={} kind={} out={}",
                exported.artifact_ref,
                exported.artifact_kind,
                out.display()
            );
            Ok(())
        }
        Command::List { ledger } => {
            for entry in molten::journal::list_artifacts(&ledger)? {
                println!("{} {}", entry.artifact_ref, entry.artifact_kind);
            }
            Ok(())
        }
        Command::Pin { artifact_ref, ledger } => {
            molten::journal::pin_artifact(&ledger, &artifact_ref)?;
            println!("ledger pin ok artifact={} ledger={}", artifact_ref, ledger.display());
            Ok(())
        }
        Command::Gc(args) => {
            let super::command::GcArgs {
                ledger,
                dry_run,
                apply_refs,
                retention,
                receipt_out,
            } = *args;
            run_gc(&ledger, dry_run, &apply_refs, retention, receipt_out.as_ref())
        }
    }
}

fn run_gc(
    ledger: &std::path::Path,
    dry_run: bool,
    apply_refs: &[String],
    retention: crate::RetentionEvidenceArgs,
    receipt_out: Option<&std::path::PathBuf>,
) -> Outcome<()> {
    let retention_evidence = retention.into_retention_evidence();
    let gc = molten::journal::gc(ledger, molten::journal::GcInput {
        dry_run,
        retention_evidence: &retention_evidence,
        apply_refs,
    })?;
    crate::cli::shared::io::emit_named_receipt(receipt_out, "ledger gc receipt", &gc.receipt_value)?;
    println!(
        "ledger gc ok decision={} dry_run={} removed={} retention_receipts={}",
        gc.decision,
        gc.dry_run,
        gc.removed_refs.len(),
        gc.retention_receipt_refs.len()
    );
    Ok(())
}

pub(super) fn run_chain(command: Chain) -> Outcome<()> {
    match command {
        Chain::Publish {
            ledger,
            iroh_store,
            scope,
            id,
            epoch,
            anchor,
            head,
            node,
            fork_policy,
            receipt_out,
        } => {
            let chain = molten::lineage::ChainScope::new(scope, id, epoch);
            let policy = parse_policy(&fork_policy)?;
            let published = molten::netlink::publish_chain_segment(&molten::netlink::PublishChainSegmentInput {
                iroh_root: &iroh_store,
                ledger_root: &ledger,
                chain: &chain,
                anchor_ref: anchor.as_deref(),
                expected_head: head.as_deref(),
                node: &node,
                fork_policy: policy,
            })?;
            emit_chain_exchange_receipt(receipt_out.as_ref(), &published.receipt_value)?;
            println!(
                "chain publish ok ticket={} bundle={} chain={}/{}/{}",
                published.ticket,
                published.bundle_ref,
                published.chain.scope,
                published.chain.id,
                published.chain.epoch
            );
            Ok(())
        }
        Chain::Fetch {
            ticket,
            ledger,
            iroh_store,
            expected_bundle_ref,
            peer,
            fork_policy,
            receipt_out,
        } => {
            let policy = parse_policy(&fork_policy)?;
            let fetched = molten::netlink::fetch_chain_segment(&molten::netlink::FetchChainSegmentInput {
                iroh_root: &iroh_store,
                ticket: &ticket,
                expected_bundle_ref: expected_bundle_ref.as_deref(),
                peer: &peer,
                ledger_root: &ledger,
                fork_policy: policy,
            })?;
            emit_chain_exchange_receipt(receipt_out.as_ref(), &fetched.receipt_value)?;
            println!(
                "chain fetch ok ticket={} bundle={} chain={}/{}/{}",
                fetched.ticket, fetched.bundle_ref, fetched.chain.scope, fetched.chain.id, fetched.chain.epoch
            );
            Ok(())
        }
    }
}

fn emit_chain_exchange_receipt(receipt_out: Option<&std::path::PathBuf>, receipt: &preserves::IOValue) -> Outcome<()> {
    crate::cli::shared::io::emit_named_receipt(receipt_out, "iroh chain exchange receipt", receipt)
}

fn parse_policy(value: &str) -> Outcome<molten::lineage::ChainForkPolicy> {
    match value {
        "reject-unexpected-forks" | "production" | "reject" => {
            Ok(molten::lineage::ChainForkPolicy::RejectUnexpectedForks)
        }
        "retain-fork-evidence" | "diagnostic" | "retain" => Ok(molten::lineage::ChainForkPolicy::RetainForkEvidence),
        other => Err(molten::failures::Failure::invalid_harness(format!(
            "unsupported chain fork policy {other}; expected reject-unexpected-forks or retain-fork-evidence"
        ))),
    }
}
