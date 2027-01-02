struct TamperInput<'a> {
    fixture: std::path::PathBuf,
    kind: &'a str,
    out: std::path::PathBuf,
}

struct CompareInput {
    expected: std::path::PathBuf,
    actual: std::path::PathBuf,
    receipt_out: Option<std::path::PathBuf>,
}

pub(super) fn run(command: super::command::Top) -> molten::failures::Result<()> {
    match command {
        super::command::Top::Record { out } => record(out),
        super::command::Top::Verify { fixture, receipt_out } => verify(fixture, receipt_out),
        super::command::Top::Tamper { fixture, kind, out } => tamper(TamperInput {
            fixture,
            kind: &kind,
            out,
        }),
        super::command::Top::Rollup { receipts, out } => rollup(receipts, out),
        super::command::Top::Index { receipts, rollups, out } => index(receipts, rollups, out),
        super::command::Top::Compare {
            expected,
            actual,
            receipt_out,
        } => compare(CompareInput {
            expected,
            actual,
            receipt_out,
        }),
        super::command::Top::Explain { receipt, out } => explain(receipt, out),
        super::command::Top::Show { report } => show(report),
    }
}

fn record(out: std::path::PathBuf) -> molten::failures::Result<()> {
    let fixture = molten::playback::record_fixture_value()?;
    super::io::write_file(&out, &molten::codec::to_text(&fixture.value)?)?;
    println!(
        "deterministic replay fixture written to {} ref={} identity={} final_state={}",
        out.display(),
        fixture.record_ref,
        fixture.identity_ref,
        fixture.final_state_ref
    );
    Ok(())
}

fn verify(fixture: std::path::PathBuf, receipt_out: Option<std::path::PathBuf>) -> molten::failures::Result<()> {
    let fixture_value = super::io::read_preserves_file(&fixture)?;
    let receipt = molten::playback::verify_fixture_record_value(&fixture_value)?;
    let is_written_to_file = super::io::write_optional_preserves(receipt_out.as_ref(), &receipt.value)?;
    super::io::print_or_log_summary(
        is_written_to_file,
        &format!(
            "deterministic replay verify ref={} decision={} divergence={}",
            receipt.receipt_ref,
            receipt.decision,
            receipt.divergence.as_str()
        ),
    );
    Ok(())
}

fn tamper(input: TamperInput<'_>) -> molten::failures::Result<()> {
    let TamperInput { fixture, kind, out } = input;
    super::io::read_preserves_file(&fixture)?;
    let variant = replay_fixture_variant_from_kind(kind)?;
    let tampered = molten::playback::tampered_fixture_record_value(variant)?;
    super::io::write_file(&out, &molten::codec::to_text(&tampered.value)?)?;
    println!(
        "deterministic replay tampered fixture written to {} ref={} kind={} final_state={}",
        out.display(),
        tampered.record_ref,
        kind,
        tampered.final_state_ref
    );
    Ok(())
}

fn rollup(receipts: Vec<std::path::PathBuf>, out: std::path::PathBuf) -> molten::failures::Result<()> {
    let mut inputs = Vec::with_capacity(receipts.len());
    for receipt in receipts {
        let value = super::io::read_preserves_file(&receipt)?;
        inputs.push(molten::playback::ReplayRollupInput {
            expected_ref: Some(molten::codec::canonical_hash(&value)?),
            value,
        });
    }
    let rollup = molten::playback::rollup_replay_receipts(&inputs)?;
    debug_assert!(!rollup.rollup_ref.is_empty(), "replay rollup ref must be non-empty");
    debug_assert!(!rollup.decision.is_empty(), "replay rollup decision must be non-empty");
    super::io::write_file(&out, &molten::codec::to_text(&rollup.value)?)?;
    println!(
        "deterministic replay rollup written to {} ref={} decision={} total={} pass={} deny={}",
        out.display(),
        rollup.rollup_ref,
        rollup.decision,
        rollup.total_count,
        rollup.pass_count,
        rollup.deny_count
    );
    Ok(())
}

fn index(
    receipts: Vec<std::path::PathBuf>,
    rollups: Vec<std::path::PathBuf>,
    out: std::path::PathBuf,
) -> molten::failures::Result<()> {
    let mut inputs = Vec::with_capacity(receipts.len().saturating_add(rollups.len()));
    for receipt in receipts {
        let value = super::io::read_preserves_file(&receipt)?;
        inputs.push(molten::playback::ReplayIndexInput {
            expected_ref: Some(molten::codec::canonical_hash(&value)?),
            value,
        });
    }
    for rollup in rollups {
        let value = super::io::read_preserves_file(&rollup)?;
        inputs.push(molten::playback::ReplayIndexInput {
            expected_ref: Some(molten::codec::canonical_hash(&value)?),
            value,
        });
    }
    let index = molten::playback::index_replay_evidence(&inputs)?;
    debug_assert!(!index.index_ref.is_empty(), "replay index ref must be non-empty");
    debug_assert!(!index.decision.is_empty(), "replay index decision must be non-empty");
    super::io::write_file(&out, &molten::codec::to_text(&index.value)?)?;
    println!(
        "deterministic replay index written to {} ref={} decision={} total={} pass={} deny={} raw_receipts={} rollups={}",
        out.display(),
        index.index_ref,
        index.decision,
        index.total_count,
        index.pass_count,
        index.deny_count,
        index.raw_receipt_count,
        index.rollup_count
    );
    Ok(())
}

fn compare(input: CompareInput) -> molten::failures::Result<()> {
    let CompareInput {
        expected,
        actual,
        receipt_out,
    } = input;
    let expected_value = super::io::read_preserves_file(&expected)?;
    let actual_value = super::io::read_preserves_file(&actual)?;
    let receipt = molten::playback::compare_replay_fixture_values(expected_value, actual_value)?;
    debug_assert!(!receipt.receipt_ref.is_empty(), "replay compare receipt ref must be non-empty");
    debug_assert!(!receipt.decision.is_empty(), "replay compare decision must be non-empty");
    let is_written_to_file = super::io::write_optional_preserves(receipt_out.as_ref(), &receipt.value)?;
    super::io::print_or_log_summary(
        is_written_to_file,
        &format!(
            "deterministic replay compare ref={} decision={} first_divergence={}",
            receipt.receipt_ref,
            receipt.decision,
            receipt.first_divergence_ref.as_deref().unwrap_or("none")
        ),
    );
    Ok(())
}

fn explain(receipt: std::path::PathBuf, out: Option<std::path::PathBuf>) -> molten::failures::Result<()> {
    let receipt_value = super::io::read_preserves_file(&receipt)?;
    let explain = molten::playback::explain_replay_comparison_value(receipt_value)?;
    let is_written_to_file = super::io::write_optional_preserves(out.as_ref(), &explain.value)?;
    super::io::print_or_log_summary(
        is_written_to_file,
        &format!(
            "deterministic replay explain ref={} decision={} first_divergence={}",
            explain.receipt_ref,
            explain.decision,
            explain.first_divergence_ref.as_deref().unwrap_or("none")
        ),
    );
    Ok(())
}

fn show(report: std::path::PathBuf) -> molten::failures::Result<()> {
    let value = super::io::read_preserves_file(&report)?;
    let reference = molten::codec::canonical_hash(&value)?;
    println!("deterministic replay artifact ref={reference}");
    println!("{}", molten::codec::to_text(&value)?);
    Ok(())
}

fn replay_fixture_variant_from_kind(kind: &str) -> molten::failures::Result<molten::playback::ReplayFixtureVariant> {
    match kind {
        "identity" => Ok(molten::playback::ReplayFixtureVariant::ChangedIdentity),
        "scheduler" => Ok(molten::playback::ReplayFixtureVariant::ChangedScheduler),
        "input" => Ok(molten::playback::ReplayFixtureVariant::ChangedInput),
        "effect-request" => Ok(molten::playback::ReplayFixtureVariant::ChangedEffectRequest),
        "effect-response" => Ok(molten::playback::ReplayFixtureVariant::ChangedEffectResponse),
        "policy" | "policy-decision" => Ok(molten::playback::ReplayFixtureVariant::ChangedPolicyDecision),
        "action" => Ok(molten::playback::ReplayFixtureVariant::ChangedAction),
        "receipt" => Ok(molten::playback::ReplayFixtureVariant::ChangedReceipt),
        "output" => Ok(molten::playback::ReplayFixtureVariant::ChangedOutput),
        "state" | "state-hash" => Ok(molten::playback::ReplayFixtureVariant::ChangedStateHash),
        "live-effect" | "missing-effect" => Ok(molten::playback::ReplayFixtureVariant::MissingRecordedEffect),
        _ => Err(molten::failures::Failure::invalid_harness(format!("unsupported replay fixture tamper kind {kind}"))),
    }
}
