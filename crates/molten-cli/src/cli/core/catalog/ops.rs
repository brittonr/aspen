type Command = super::Command;
type FilePath = std::path::PathBuf;
type Outcome<T> = molten::failures::Result<T>;

pub(super) fn run(command: Command) -> Outcome<()> {
    match command {
        command @ Command::List { .. } => list(command),
        command @ Command::View { .. } => view(command),
        Command::Search(args) => search(*args),
        command @ Command::Deps { .. } => deps(command),
        command @ Command::Dependents { .. } => dependents(command),
        command @ Command::ShortId { .. } => short_id(command),
        command @ Command::Chunks { .. } => chunks(command),
        command @ Command::McpCall { .. } => mcp_call(command),
        Command::Show { artifact } => show(artifact),
    }
}

fn list(command: Command) -> Outcome<()> {
    let Command::List {
        registry,
        ledger,
        kind,
        hidden_refs,
        receipt_out,
    } = command
    else {
        return Err(wrong_handler("list"));
    };
    let result = molten::inventory::list(&registry, ledger.as_deref(), &molten::inventory::ListInput {
        kind,
        visibility: catalog_visibility(hidden_refs),
    })?;
    debug_assert!(!result.result_ref.is_empty(), "catalog list result ref must be non-empty");
    debug_assert!(!registry.as_os_str().is_empty(), "catalog registry path must be non-empty");
    crate::app::shared::io::emit_named_receipt(receipt_out.as_ref(), "catalog receipt", &result.receipt_value)?;
    super::io::print_catalog_items(&result.items)?;
    eprintln!("catalog list items={} result={}", result.items.len(), result.result_ref);
    Ok(())
}

fn view(command: Command) -> Outcome<()> {
    let Command::View {
        reference,
        registry,
        ledger,
        payload_inclusion_enabled,
        redaction_enabled,
        hidden_refs,
        receipt_out,
    } = command
    else {
        return Err(wrong_handler("view"));
    };
    let result = molten::inventory::view(&registry, ledger.as_deref(), &molten::inventory::ViewInput {
        reference,
        include_payload: payload_inclusion_enabled,
        redacted: redaction_enabled,
        visibility: catalog_visibility(hidden_refs),
    })?;
    debug_assert!(!result.result_ref.is_empty(), "catalog view result ref must be non-empty");
    debug_assert!(!registry.as_os_str().is_empty(), "catalog registry path must be non-empty");
    crate::app::shared::io::emit_named_receipt(receipt_out.as_ref(), "catalog receipt", &result.receipt_value)?;
    super::io::print_catalog_items(&result.items)?;
    Ok(())
}

fn search(args: super::def::SearchArgs) -> Outcome<()> {
    let super::def::SearchArgs {
        registry,
        ledger,
        artifact_kind,
        ledger_kind,
        schema_ref,
        structural_fingerprint,
        effect_ref,
        policy_ref,
        capability_ref,
        evidence_ref,
        dependency_ref,
        dependent_ref,
        receipt_operation,
        receipt_decision,
        transcript_status,
        upgrade_status,
        text,
        root_refs,
        dependency_inclusion_enabled,
        dependent_inclusion_enabled,
        hidden_refs,
        receipt_out,
    } = args;
    let filters = super::filter::filters(super::filter::Input {
        artifact_kind,
        ledger_kind,
        schema_ref,
        structural_fingerprint,
        effect_ref,
        policy_ref,
        capability_ref,
        evidence_ref,
        dependency_ref,
        dependent_ref,
        receipt_operation,
        receipt_decision,
        transcript_status,
        upgrade_status,
        text,
    });
    let result = molten::inventory::search(&registry, ledger.as_deref(), &molten::inventory::SearchInput {
        root_refs,
        include_dependencies: dependency_inclusion_enabled,
        include_dependents: dependent_inclusion_enabled,
        filters,
        visibility: catalog_visibility(hidden_refs),
    })?;
    debug_assert!(!result.result_ref.is_empty(), "catalog search result ref must be non-empty");
    debug_assert!(!registry.as_os_str().is_empty(), "catalog registry path must be non-empty");
    crate::app::shared::io::emit_named_receipt(receipt_out.as_ref(), "catalog receipt", &result.receipt_value)?;
    super::io::print_catalog_items(&result.items)?;
    eprintln!("catalog search items={} result={}", result.items.len(), result.result_ref);
    Ok(())
}

fn deps(command: Command) -> Outcome<()> {
    let Command::Deps {
        reference,
        registry,
        ledger,
        transitive,
        hidden_refs,
        receipt_out,
    } = command
    else {
        return Err(wrong_handler("deps"));
    };
    let result = molten::inventory::dependencies(&registry, ledger.as_deref(), &molten::inventory::GraphInput {
        reference,
        transitive,
        visibility: catalog_visibility(hidden_refs),
    })?;
    debug_assert!(!result.result_ref.is_empty(), "catalog deps result ref must be non-empty");
    debug_assert!(!registry.as_os_str().is_empty(), "catalog registry path must be non-empty");
    crate::app::shared::io::emit_named_receipt(receipt_out.as_ref(), "catalog receipt", &result.receipt_value)?;
    super::io::print_catalog_items(&result.items)?;
    Ok(())
}

fn dependents(command: Command) -> Outcome<()> {
    let Command::Dependents {
        reference,
        registry,
        ledger,
        transitive,
        hidden_refs,
        receipt_out,
    } = command
    else {
        return Err(wrong_handler("dependents"));
    };
    let result = molten::inventory::dependents(&registry, ledger.as_deref(), &molten::inventory::GraphInput {
        reference,
        transitive,
        visibility: catalog_visibility(hidden_refs),
    })?;
    debug_assert!(!result.result_ref.is_empty(), "catalog dependents result ref must be non-empty");
    debug_assert!(!registry.as_os_str().is_empty(), "catalog registry path must be non-empty");
    crate::app::shared::io::emit_named_receipt(receipt_out.as_ref(), "catalog receipt", &result.receipt_value)?;
    super::io::print_catalog_items(&result.items)?;
    Ok(())
}

fn short_id(command: Command) -> Outcome<()> {
    let Command::ShortId {
        prefix,
        registry,
        ledger,
        min_chars,
        hidden_refs,
        receipt_out,
    } = command
    else {
        return Err(wrong_handler("short-id"));
    };
    let resolution =
        molten::inventory::resolve_short_id(&registry, ledger.as_deref(), &molten::inventory::ShortIdInput {
            prefix,
            min_chars,
            visibility: catalog_visibility(hidden_refs),
        })?;
    debug_assert!(!resolution.prefix.is_empty(), "resolved short-id prefix must be non-empty");
    debug_assert!(!resolution.decision.is_empty(), "short-id resolution decision must be non-empty");
    crate::app::shared::io::emit_named_receipt(receipt_out.as_ref(), "catalog receipt", &resolution.receipt_value)?;
    println!("{}", molten::codec::to_text(&resolution.value)?);
    if let Some(full_ref) = resolution.full_ref.as_ref() {
        eprintln!("catalog short-id {} -> {}", resolution.prefix, full_ref);
    } else {
        eprintln!("catalog short-id {} decision={}", resolution.prefix, resolution.decision);
    }
    Ok(())
}

fn chunks(command: Command) -> Outcome<()> {
    let Command::Chunks {
        chunks,
        hidden_refs,
        receipt_out,
    } = command
    else {
        return Err(wrong_handler("chunks"));
    };
    let result = molten::inventory::chunk_store(&chunks, &molten::inventory::ChunkStoreInput {
        visibility: catalog_visibility(hidden_refs),
    })?;
    crate::app::shared::io::emit_named_receipt(receipt_out.as_ref(), "catalog receipt", &result.receipt_value)?;
    super::io::print_catalog_items(&result.items)?;
    eprintln!("catalog chunks items={} result={}", result.items.len(), result.result_ref);
    Ok(())
}

fn mcp_call(command: Command) -> Outcome<()> {
    let Command::McpCall {
        request,
        registry,
        ledger,
        chunks,
        out,
        receipt_out,
    } = command
    else {
        return Err(wrong_handler("mcp-call"));
    };
    let request_value = crate::app::shared::io::read_preserves_file(&request)?;
    let call =
        molten::inventory_api::call_with_chunk_store(&registry, ledger.as_deref(), chunks.as_deref(), &request_value)?;
    debug_assert!(!call.decision.is_empty(), "MCP call decision must be non-empty");
    debug_assert!(!call.response_ref.is_empty(), "MCP call response ref must be non-empty");
    if let Some(path) = out.as_ref() {
        crate::app::shared::io::write_file(path, &molten::codec::to_text(&call.response_value)?)?;
    } else {
        println!("{}", molten::codec::to_text(&call.response_value)?);
    }
    crate::app::shared::io::emit_named_receipt(receipt_out.as_ref(), "catalog MCP receipt", &call.receipt_value)?;
    eprintln!("catalog MCP call decision={} response={}", call.decision, call.response_ref);
    Ok(())
}

fn show(artifact: FilePath) -> Outcome<()> {
    let value = crate::app::shared::io::read_preserves_file(&artifact)?;
    match molten::inventory::summary(&value) {
        Ok(summary) => println!("{summary}"),
        Err(_) => println!("{}", molten::inventory_api::summary(&value)?),
    }
    Ok(())
}

fn catalog_visibility(hidden_refs: Vec<String>) -> molten::inventory::VisibilityInput {
    molten::inventory::VisibilityInput {
        policy_refs: Vec::new(),
        capability_refs: Vec::new(),
        hidden_refs,
        redaction_profile_ref: None,
    }
}

fn wrong_handler(name: &str) -> molten::failures::Failure {
    molten::failures::Failure::invalid_harness(format!("catalog {name} handler called with another command"))
}
