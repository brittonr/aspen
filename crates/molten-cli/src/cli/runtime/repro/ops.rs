type FilePath = std::path::PathBuf;
type Outcome<T> = molten::failures::Result<T>;
type Command = super::ReproCommand;

struct FetchInput {
    ticket: String,
    store: FilePath,
    out: Option<FilePath>,
    ledger: Option<FilePath>,
    expected_bundle_ref: Option<String>,
    peer: String,
    receipt_out: Option<FilePath>,
    failure_out: Option<FilePath>,
}

struct ExportInput {
    report: FilePath,
    out: FilePath,
    profile: String,
    failure_out: Option<FilePath>,
}

struct UnpackInput {
    bundle: FilePath,
    out: FilePath,
    reveal_receipts: Vec<FilePath>,
    failure_out: Option<FilePath>,
}

struct PublishInput {
    bundle: FilePath,
    store: FilePath,
    node: String,
    receipt_out: Option<FilePath>,
    failure_out: Option<FilePath>,
}

pub(super) fn run(command: Command) -> Outcome<()> {
    match command {
        Command::Export {
            report,
            out,
            profile,
            failure_out,
        } => export(ExportInput {
            report,
            out,
            profile,
            failure_out,
        }),
        Command::Verify {
            bundle,
            failure_out,
            receipt_out,
        } => verify(bundle, failure_out, receipt_out),
        Command::Unpack {
            bundle,
            out,
            reveal_receipts,
            failure_out,
        } => unpack(UnpackInput {
            bundle,
            out,
            reveal_receipts,
            failure_out,
        }),
        Command::Publish {
            bundle,
            store,
            node,
            receipt_out,
            failure_out,
        } => publish(PublishInput {
            bundle,
            store,
            node,
            receipt_out,
            failure_out,
        }),
        Command::Fetch {
            ticket,
            store,
            out,
            ledger,
            expected_bundle_ref,
            peer,
            receipt_out,
            failure_out,
        } => fetch(FetchInput {
            ticket,
            store,
            out,
            ledger,
            expected_bundle_ref,
            peer,
            receipt_out,
            failure_out,
        }),
    }
}

fn export(input: ExportInput) -> Outcome<()> {
    let ExportInput {
        report,
        out,
        profile,
        failure_out,
    } = input;
    let artifact_value =
        crate::app::shared::io::read_preserves_file_with_failure(&report, failure_out.as_ref(), "export")?;
    let export_profile = match molten::testbed::ReproExportProfile::parse(&profile) {
        Ok(profile) => profile,
        Err(error) => {
            crate::app::shared::io::write_optional_artifact_failure(
                failure_out.as_ref(),
                "export",
                &error,
                &artifact_value,
            )?;
            return Err(error);
        }
    };
    debug_assert!(!report.as_os_str().is_empty(), "repro export report path must be non-empty");
    debug_assert!(!out.as_os_str().is_empty(), "repro export output path must be non-empty");
    let command = vec![
        "molten".to_string(),
        "test".to_string(),
        "repro".to_string(),
        "export".to_string(),
        report.display().to_string(),
        "--out".to_string(),
        out.display().to_string(),
        "--profile".to_string(),
        profile,
    ];
    if molten::testbed::parse_failure(&artifact_value).is_ok() {
        super::bundle::export_failure(&artifact_value, &out, &command, failure_out.as_ref())
    } else {
        super::bundle::export_report(&artifact_value, &out, &command, export_profile, failure_out.as_ref())
    }
}

fn verify(bundle: FilePath, failure_out: Option<FilePath>, receipt_out: Option<FilePath>) -> Outcome<()> {
    let bundle_value =
        crate::app::shared::io::read_preserves_file_with_failure(&bundle, failure_out.as_ref(), "verify")?;
    let receipt = match molten::testbed::repro_verify_receipt_value(&bundle_value) {
        Ok(receipt) => receipt,
        Err(error) => {
            crate::app::shared::io::write_optional_artifact_failure(
                failure_out.as_ref(),
                "verify",
                &error,
                &bundle_value,
            )?;
            return Err(error);
        }
    };
    debug_assert!(!bundle.as_os_str().is_empty(), "repro verify bundle path must be non-empty");
    debug_assert!(bundle.exists(), "verified repro bundle must exist on disk");
    if let Err(error) =
        crate::app::shared::io::emit_named_receipt(receipt_out.as_ref(), "repro verify receipt", &receipt)
    {
        crate::app::shared::io::write_optional_artifact_failure(failure_out.as_ref(), "export", &error, &bundle_value)?;
        return Err(error);
    }
    Ok(())
}

fn unpack(input: UnpackInput) -> Outcome<()> {
    let UnpackInput {
        bundle,
        out,
        reveal_receipts,
        failure_out,
    } = input;
    let bundle_value =
        crate::app::shared::io::read_preserves_file_with_failure(&bundle, failure_out.as_ref(), "unpack")?;
    let reveal_receipt_values = reveal_receipts
        .iter()
        .map(|path| crate::app::shared::io::read_preserves_file(path))
        .collect::<Outcome<Vec<_>>>()?;
    super::bundle::unpack_report(&bundle_value, &out, &reveal_receipt_values, failure_out.as_ref())
}

fn publish(input: PublishInput) -> Outcome<()> {
    let PublishInput {
        bundle,
        store,
        node,
        receipt_out,
        failure_out,
    } = input;
    let bundle_value =
        crate::app::shared::io::read_preserves_file_with_failure(&bundle, failure_out.as_ref(), "publish")?;
    let published = match molten::netlink::publish_bundle(&store, &bundle_value, &node) {
        Ok(published) => published,
        Err(error) => {
            crate::app::shared::io::write_optional_artifact_failure(
                failure_out.as_ref(),
                "publish",
                &error,
                &bundle_value,
            )?;
            return Err(error);
        }
    };
    debug_assert!(!published.ticket.is_empty(), "published repro ticket must be non-empty");
    debug_assert!(!published.bundle_ref.is_empty(), "published repro bundle ref must be non-empty");
    crate::app::shared::io::emit_named_receipt(
        receipt_out.as_ref(),
        "iroh repro exchange receipt",
        &published.receipt_value,
    )?;
    println!("repro publish ok ticket={} bundle={}", published.ticket, published.bundle_ref);
    Ok(())
}

fn fetch(input: FetchInput) -> Outcome<()> {
    let fetched = match molten::netlink::fetch_bundle(&molten::netlink::FetchBundleInput {
        root: &input.store,
        ticket: &input.ticket,
        expected_bundle_ref: input.expected_bundle_ref.as_deref(),
        peer: &input.peer,
        out: input.out.as_deref(),
        ledger_root: input.ledger.as_deref(),
    }) {
        Ok(fetched) => fetched,
        Err(error) => {
            crate::app::shared::io::write_optional_failure(input.failure_out.as_ref(), "fetch", &error, None)?;
            return Err(error);
        }
    };
    debug_assert!(!fetched.ticket.is_empty(), "fetched repro ticket must be non-empty");
    debug_assert!(!fetched.bundle_ref.is_empty(), "fetched repro bundle ref must be non-empty");
    crate::app::shared::io::emit_named_receipt(
        input.receipt_out.as_ref(),
        "iroh repro exchange receipt",
        &fetched.receipt_value,
    )?;
    println!("repro fetch ok ticket={} bundle={}", fetched.ticket, fetched.bundle_ref);
    Ok(())
}
