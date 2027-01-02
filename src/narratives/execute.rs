use super::*;

pub(super) fn parse_markdown_stanzas(source: &str) -> Result<Vec<TranscriptStanza>> {
    let mut stanzas = Vec::new();
    let mut prose = String::new();
    let mut fence_info = None::<&str>;
    let mut fence_content = String::new();
    for line in source.lines() {
        if let Some(info) = fence_info {
            if line.trim() == "```" {
                push_stanza_from_fence(StanzaFenceInput {
                    info,
                    content: fence_content.trim_end_matches('\n'),
                    stanzas: &mut stanzas,
                })?;
                fence_info = None;
                fence_content.clear();
            } else {
                fence_content.push_str(line);
                fence_content.push('\n');
            }
            continue;
        }
        if let Some(info) = line.strip_prefix("```") {
            flush_prose(FlushProseInput {
                prose: &mut prose,
                stanzas: &mut stanzas,
            })?;
            fence_info = Some(info.trim());
        } else {
            prose.push_str(line);
            prose.push('\n');
        }
    }
    if fence_info.is_some() {
        return Err(Failure::invalid_harness("unterminated transcript fenced block"));
    }
    flush_prose(FlushProseInput {
        prose: &mut prose,
        stanzas: &mut stanzas,
    })?;
    debug_assert!(fence_info.is_none());
    debug_assert!(prose.is_empty());
    Ok(stanzas)
}

struct FlushProseInput<'a> {
    prose: &'a mut String,
    stanzas: &'a mut Vec<TranscriptStanza>,
}

fn flush_prose(input: FlushProseInput<'_>) -> Result<()> {
    let trimmed = input.prose.trim();
    if !trimmed.is_empty() {
        push_stanza(PushStanzaInput {
            kind: KIND_COMMENT,
            modifiers: Vec::new(),
            content: trimmed.to_string(),
            declared_refs: Vec::new(),
            stanzas: input.stanzas,
        })?;
    }
    input.prose.clear();
    Ok(())
}

struct StanzaFenceInput<'a> {
    info: &'a str,
    content: &'a str,
    stanzas: &'a mut Vec<TranscriptStanza>,
}

fn push_stanza_from_fence(input: StanzaFenceInput<'_>) -> Result<()> {
    if input.info.is_empty() {
        return push_stanza(PushStanzaInput {
            kind: KIND_COMMENT,
            modifiers: Vec::new(),
            content: input.content.to_string(),
            declared_refs: Vec::new(),
            stanzas: input.stanzas,
        });
    }
    let mut tokens = input.info.split_whitespace();
    let first = tokens.next().unwrap_or_default();
    let mut first_parts = first.split(':');
    let kind = first_parts.next().unwrap_or_default();
    validate_kind(kind)?;
    debug_assert!(!kind.is_empty());
    debug_assert!(!input.info.is_empty());
    let mut modifiers = first_parts.map(parse_modifier_token).collect::<Result<Vec<_>>>()?;
    for token in tokens {
        modifiers.push(parse_modifier_token(token)?);
    }
    let declared_refs = declared_refs_from_modifiers(&modifiers)?;
    push_stanza(PushStanzaInput {
        kind,
        modifiers,
        content: input.content.to_string(),
        declared_refs,
        stanzas: input.stanzas,
    })
}

struct PushStanzaInput<'a> {
    kind: &'a str,
    modifiers: Vec<TranscriptModifier>,
    content: String,
    declared_refs: Vec<String>,
    stanzas: &'a mut Vec<TranscriptStanza>,
}

fn push_stanza(input: PushStanzaInput<'_>) -> Result<()> {
    let index = input.stanzas.len() as u64;
    let content_ref = canonical_hash(&string(&input.content))?;
    let modifier_values = input.modifiers.iter().map(modifier_value).collect::<Vec<_>>();
    let value = record("transcript-stanza-v1", vec![
        string(TRANSCRIPT_STANZA_SCHEMA),
        record("index", vec![u64_value(index)]),
        record("kind", vec![string(input.kind)]),
        record("modifiers", vec![sequence(modifier_values)]),
        record("input", vec![record("inline", vec![string(&content_ref), string(&input.content)])]),
        record("refs", vec![refs_sequence(&input.declared_refs)]),
        checks_value(&["bounded-stanza", "no-ambient-shell"]),
    ]);
    input.stanzas.push(parse_transcript_stanza(&value)?);
    Ok(())
}

pub(super) fn run_stanza(
    state: &mut RunnerState,
    transcript: &TranscriptArtifact,
    stanza: &TranscriptStanza,
) -> Result<StanzaOutcome> {
    debug_assert!(!transcript.transcript_ref.is_empty());
    debug_assert!(!stanza.stanza_ref.is_empty());
    if stanza.has_modifier("skip") {
        return stanza_outcome(stanza, DECISION_SKIP, None, vec!["stanza skipped by modifier".to_string()]);
    }
    if let Some(diagnostic) = stanza_binding_denial(transcript, stanza)? {
        return stanza_outcome(stanza, DECISION_DENY, None, vec![diagnostic]);
    }
    match execute_stanza(state, transcript, stanza) {
        Ok(output) => {
            if stanza.has_modifier("error") {
                stanza_outcome(stanza, DECISION_DENY, output, vec![
                    "stanza succeeded but :error expected failure".to_string(),
                ])
            } else if stanza.has_modifier("bug") {
                stanza_outcome(stanza, DECISION_KNOWN_BUG, output, vec!["known bug stanza recorded".to_string()])
            } else {
                stanza_outcome(stanza, DECISION_PASS, output, Vec::new())
            }
        }
        Err(error) => {
            let diagnostic = error.to_string();
            if stanza.has_modifier("error") {
                stanza_outcome(stanza, DECISION_PASS, None, vec![diagnostic])
            } else if stanza.has_modifier("bug") {
                stanza_outcome(stanza, DECISION_KNOWN_BUG, None, vec![diagnostic])
            } else {
                stanza_outcome(stanza, DECISION_ERROR, None, vec![diagnostic])
            }
        }
    }
}

fn execute_stanza(
    state: &mut RunnerState,
    transcript: &TranscriptArtifact,
    stanza: &TranscriptStanza,
) -> Result<Option<IoValue>> {
    match stanza.kind.as_str() {
        KIND_COMMENT => Ok(None),
        KIND_POLICY => {
            let value = parse_text(&stanza.content)?;
            Ok(Some(value))
        }
        KIND_ARTIFACT | KIND_PRESERVES => {
            let value = parse_text(&stanza.content)?;
            if let Some(record) = value.collect_simple_record("artifact-v1", None) {
                let artifact_ref = canonical_hash(&value)?;
                state.last_artifact_ref = Some(artifact_ref);
                drop(record);
            }
            Ok(Some(value))
        }
        KIND_MOLTEN_CLI => {
            let admission = stanza_admission_refs(transcript, stanza)?;
            run_cli_command(state, &stanza.content, &admission)
        }
        KIND_EXPECT => execute_expectation(state, &stanza.content),
        other => Err(Failure::invalid_harness(format!("unsupported transcript stanza kind {other}"))),
    }
}

fn run_cli_command(state: &mut RunnerState, content: &str, admission: &StanzaAdmissionRefs) -> Result<Option<IoValue>> {
    let args = content.split_whitespace().collect::<Vec<_>>();
    match args.as_slice() {
        [] => Err(Failure::invalid_harness("empty molten-cli stanza")),
        ["test"] => Err(Failure::invalid_harness("missing molten-cli test subcommand")),
        ["test", "artifact", rest @ ..] => execute_artifact_cli(state, rest, admission),
        ["test", "schema", rest @ ..] => execute_schema_cli(state, rest),
        ["test", "storage", rest @ ..] => execute_storage_cli(state, rest),
        ["test", "cache", rest @ ..] => execute_cache_cli(state, rest),
        ["test", "report", ..] => execute_report_cli(state),
        ["test", "nondeterministic", ..] => Err(Failure::invalid_harness(
            "nondeterministic transcript output is denied unless canonicalized by an admitted handler",
        )),
        ["test", other, ..] => {
            Err(Failure::invalid_harness(format!("unsupported transcript molten-cli test command {other}")))
        }
        [..] => Err(Failure::invalid_harness("molten-cli stanzas must start with `test`")),
    }
}

fn execute_artifact_cli(
    state: &mut RunnerState,
    args: &[&str],
    admission: &StanzaAdmissionRefs,
) -> Result<Option<IoValue>> {
    match args.first().copied() {
        Some("install") => {
            let kind = option_value(args, "--kind").unwrap_or("artifact");
            let payload = state.last_output.clone().ok_or_else(|| {
                Failure::invalid_harness("artifact install requires prior preserves/artifact stanza output")
            })?;
            let spec = |prefix| LocalRefSpec {
                kind: prefix,
                label: kind,
            };
            let install = crate::objects::install_artifact(&state.registry, &crate::objects::ArtifactInstallInput {
                kind: kind.to_string(),
                payload,
                schema_refs: ref_binding_or_default(&admission.schema_refs, spec("transcript-artifact-schema"))?,
                dependency_refs: Vec::new(),
                effect_manifest_ref: optional_first_ref(&admission.effect_manifest_refs),
                policy_refs: ref_binding_or_default(&admission.policy_refs, spec("transcript-artifact-policy"))?,
                evidence_refs: install_evidence_refs(admission, kind)?,
                installer_ref: local_ref(spec("transcript-runner"))?,
                capability_refs: ref_binding_or_default(
                    &admission.capability_refs,
                    spec("transcript-artifact-capability"),
                )?,
            })?;
            state.last_artifact_ref = Some(install.artifact_ref.clone());
            Ok(Some(install.artifact.value))
        }
        Some("list") => {
            let refs = crate::objects::list_entries(&state.registry, None)?
                .iter()
                .map(|artifact| string(&artifact.artifact_ref))
                .collect();
            Ok(Some(record("artifact-list", vec![sequence(refs)])))
        }
        Some("closure") => {
            let artifact_ref = args
                .get(1)
                .map(|value| (*value).to_string())
                .or_else(|| state.last_artifact_ref.clone())
                .ok_or_else(|| Failure::invalid_harness("artifact closure requires an artifact ref"))?;
            let closure = crate::objects::dependency_closure(&state.registry, &[artifact_ref])?;
            Ok(Some(closure.receipt_value))
        }
        Some(other) => Err(Failure::invalid_harness(format!("unsupported transcript artifact command {other}"))),
        None => Err(Failure::invalid_harness("missing transcript artifact command")),
    }
}

fn execute_schema_cli(state: &mut RunnerState, args: &[&str]) -> Result<Option<IoValue>> {
    match args.first().copied() {
        Some("identity") => {
            let identity_ref = |kind| {
                local_ref(LocalRefSpec {
                    kind,
                    label: "identity",
                })
            };
            let schema_ref =
                option_value(args, "--schema-ref").map(str::to_string).unwrap_or(identity_ref("transcript-schema")?);
            let mode = option_value(args, "--mode").unwrap_or(crate::descriptor::MODE_STRUCTURAL).to_string();
            let shape = state
                .last_output
                .clone()
                .ok_or_else(|| Failure::invalid_harness("schema identity requires prior preserves shape output"))?;
            let value = crate::descriptor::identity_value(&crate::descriptor::IdentityInput {
                mode,
                schema_ref,
                shape,
                brand_ref: None,
                metadata_refs: vec![identity_ref("transcript-schema-metadata")?],
                policy_refs: vec![identity_ref("transcript-schema-policy")?],
                evidence_refs: vec![identity_ref("transcript-schema-evidence")?],
            })?;
            Ok(Some(value))
        }
        Some(other) => Err(Failure::invalid_harness(format!("unsupported transcript schema command {other}"))),
        None => Err(Failure::invalid_harness("missing transcript schema command")),
    }
}
