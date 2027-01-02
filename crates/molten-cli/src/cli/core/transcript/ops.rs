pub(super) fn parse(args: super::command::ParseArgs) -> molten::failures::Result<()> {
    let super::command::ParseArgs {
        markdown,
        out,
        dependency_refs,
        dependency_closure_hash,
        artifact_refs,
        schema_refs,
        handler_profile_ref,
        policy_refs,
        capability_refs,
        resource_refs,
        effect_manifest_refs,
        revocation_refs,
        seed_ref,
        logical_time,
        expected_refs,
        resolution_refs,
    } = args;
    let source = std::fs::read_to_string(&markdown).map_err(molten::failures::Failure::from)?;
    let transcript = molten::narratives::parse_markdown(&source, &molten::narratives::TranscriptParseInput {
        dependency_refs,
        dependency_closure_hash,
        artifact_refs,
        schema_refs,
        handler_profile_ref,
        policy_refs,
        capability_refs,
        resource_refs,
        effect_manifest_refs,
        revocation_refs,
        seed_ref,
        logical_time,
        expected_refs,
        resolution_refs,
    })?;
    let text = molten::codec::to_text(&transcript.value)?;
    debug_assert!(!transcript.transcript_ref.is_empty(), "parsed transcript ref must be non-empty");
    debug_assert!(!text.is_empty(), "encoded transcript artifact must be non-empty");
    crate::app::shared::io::write_file(&out, &text)?;
    println!(
        "transcript parse ok transcript={} stanzas={} out={}",
        transcript.transcript_ref,
        transcript.stanzas.len(),
        out.display()
    );
    Ok(())
}

pub(super) fn run(command: super::Command) -> molten::failures::Result<()> {
    let super::Command::Run {
        transcript,
        cache,
        state,
        save_root,
        out,
        receipt_out,
        failure_out,
    } = command
    else {
        return dispatch_mismatch("run");
    };
    let artifact = match super::io::read_transcript_input(&transcript) {
        Ok(artifact) => artifact,
        Err(error) => {
            crate::app::shared::io::write_optional_failure(failure_out.as_ref(), "parse", &error, None)?;
            return Err(error);
        }
    };
    let mode = molten::narratives::TranscriptRunMode::parse(&state)?;
    let run = molten::narratives::run_transcript(
        &artifact,
        &molten::narratives::TranscriptRunInput {
            mode,
            cache_root: cache,
            save_root,
        },
        allocate_state_root,
    )?;
    debug_assert!(!run.decision.is_empty(), "transcript run decision must be non-empty");
    debug_assert!(!run.receipt_ref.is_empty(), "transcript run receipt ref must be non-empty");
    if let Some(path) = out.as_ref() {
        crate::app::shared::io::write_file(path, &molten::narratives::render_transcript(&artifact, Some(&run))?)?;
    }
    crate::app::shared::io::emit_named_receipt(receipt_out.as_ref(), "transcript run receipt", &run.receipt_value)?;
    eprintln!(
        "transcript run decision={} transcript={} receipt={}",
        run.decision, run.transcript_ref, run.receipt_ref
    );
    if run.decision == "deny" || run.decision == "error" {
        let error = molten::failures::Failure::invalid_harness(format!("transcript run decision {}", run.decision));
        crate::app::shared::io::write_optional_failure(
            failure_out.as_ref(),
            "run",
            &error,
            Some(vec![run.receipt_value]),
        )?;
        return Err(error);
    }
    Ok(())
}

fn allocate_state_root(label: &str) -> molten::failures::Result<std::path::PathBuf> {
    let temporary = tempfile::Builder::new().prefix("molten-transcript-").suffix(label).tempdir()?;
    // Save mode can return this root to the caller, so preserve the prior persistent
    // allocation lifetime. Fresh mode never exposes the host path in its receipt.
    Ok(temporary.keep())
}

pub(super) fn show(command: super::Command) -> molten::failures::Result<()> {
    let super::Command::Show { transcript } = command else {
        return dispatch_mismatch("show");
    };
    let artifact = super::io::read_transcript_input(&transcript)?;
    println!("{}", molten::codec::to_text(&artifact.value)?);
    Ok(())
}

pub(super) fn render(command: super::Command) -> molten::failures::Result<()> {
    let super::Command::Render {
        transcript,
        receipt,
        out,
    } = command
    else {
        return dispatch_mismatch("render");
    };
    let artifact = super::io::read_transcript_input(&transcript)?;
    let run = receipt
        .as_ref()
        .map(|path| {
            let receipt_value = crate::app::shared::io::read_preserves_file(path)?;
            let receipt = molten::narratives::parse_transcript_run_receipt(&receipt_value)?;
            Ok::<molten::narratives::TranscriptRun, molten::failures::Failure>(molten::narratives::TranscriptRun {
                transcript_ref: receipt.transcript_ref,
                decision: receipt.decision,
                stanza_outcomes: Vec::new(),
                receipt_ref: receipt.receipt_ref,
                receipt_value,
                cache_receipt_value: None,
                state_root: None,
            })
        })
        .transpose()?;
    let rendered = molten::narratives::render_transcript(&artifact, run.as_ref())?;
    debug_assert!(!artifact.transcript_ref.is_empty(), "rendered transcript ref must be non-empty");
    debug_assert!(!rendered.is_empty(), "rendered transcript text must be non-empty");
    crate::app::shared::io::write_file(&out, &rendered)?;
    println!("transcript render ok transcript={} out={}", artifact.transcript_ref, out.display());
    Ok(())
}

fn dispatch_mismatch(command: &str) -> molten::failures::Result<()> {
    Err(molten::failures::Failure::invalid_harness(format!("transcript {command} dispatch mismatch")))
}
