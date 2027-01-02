const MAX_WASM_IMPORT_EVIDENCE: usize = 1024;

const _: () = assert!(MAX_WASM_IMPORT_EVIDENCE <= 16_384);

#[derive(Debug, Clone, PartialEq, Eq)]
struct WasmInspection {
    module_kind: String,
    imports: Vec<super::super::model::observed::WasmImportEvidence>,
}

pub(in super::super) fn wasm_inspection_receipt_value(
    config: &super::super::model::WasmExecutorConfig,
) -> crate::failures::Result<preserves::IOValue> {
    let inspection = inspect_wasm_module(config)?;
    let allowed_hostcalls: &[String] = config.allowed_hostcalls.as_slice();
    debug_assert!(!inspection.module_kind.is_empty());
    debug_assert!(inspection.imports.len() <= MAX_WASM_IMPORT_EVIDENCE);
    Ok(crate::codec::record("wasm-inspection-receipt-v1", vec![
        crate::codec::string(crate::codec::RUNTIME_WASM_INSPECTION_RECEIPT_SCHEMA),
        crate::codec::record("decision", vec![crate::codec::string("pass")]),
        crate::codec::record("module-ref", vec![crate::codec::string(wasm_module_ref(config)?)]),
        crate::codec::record("module-kind", vec![crate::codec::string(&inspection.module_kind)]),
        crate::codec::record("imports", vec![crate::codec::sequence(
            inspection.imports.iter().map(wasm_import_value).collect(),
        )]),
        crate::codec::record("wit-ref", vec![crate::codec::string(wasm_wit_ref(config)?)]),
        crate::codec::record("allowed-hostcalls", vec![crate::codec::sequence(
            allowed_hostcalls
                .iter()
                .map(|hostcall: &String| crate::codec::string(hostcall.as_str()))
                .collect::<Vec<_>>(),
        )]),
        super::super::trace::calls::hostcall_checks_value(&[
            "module-ref-binding",
            "wasmparser-validated",
            "deny-by-default-wasi",
            "allowed-hostcall-contract",
            "wit-interface-binding",
        ]),
    ]))
}

pub(in super::super) fn validate_wasm_executor_config(
    actor_id: &str,
    config: &super::super::model::WasmExecutorConfig,
) -> crate::failures::Result<()> {
    if config.wit.trim().is_empty() {
        return Err(crate::failures::Failure::invalid_harness(format!(
            "Wasm executor WIT interface for actor {actor_id} is empty"
        )));
    }
    let inspection = inspect_wasm_module(config).map_err(|error| {
        crate::failures::Failure::invalid_harness(format!(
            "Wasm executor module for actor {actor_id} failed preflight: {error}"
        ))
    })?;
    validate_wasm_imports(actor_id, &inspection.imports, &config.allowed_hostcalls)
}

fn inspect_wasm_module(config: &super::super::model::WasmExecutorConfig) -> crate::failures::Result<WasmInspection> {
    let bytes = wasm_module_bytes(config)?;
    wasmparser::Validator::new()
        .validate_all(&bytes)
        .map_err(|error| crate::failures::Failure::invalid_harness(format!("wasmparser validation failed: {error}")))?;
    let mut module_kind: Option<&'static str> = None;
    let mut imports = Vec::new();
    for payload in wasmparser::Parser::new(0).parse_all(&bytes) {
        match payload
            .map_err(|error| crate::failures::Failure::invalid_harness(format!("wasmparser parse failed: {error}")))?
        {
            wasmparser::Payload::Version { encoding, .. } => {
                module_kind = Some(match encoding {
                    wasmparser::Encoding::Module => "core-module",
                    wasmparser::Encoding::Component => "component",
                });
            }
            wasmparser::Payload::ImportSection(section) => {
                for import in section {
                    let evidence = parse_core_import(import)?;
                    super::super::trace::tape::push_bounded(
                        &mut imports,
                        evidence,
                        MAX_WASM_IMPORT_EVIDENCE,
                        "wasm import evidence",
                    )?;
                }
            }
            wasmparser::Payload::ComponentImportSection(section) => {
                for import in section {
                    let evidence = parse_component_import(import)?;
                    super::super::trace::tape::push_bounded(
                        &mut imports,
                        evidence,
                        MAX_WASM_IMPORT_EVIDENCE,
                        "wasm import evidence",
                    )?;
                }
            }
            other => {
                drop(other);
            }
        }
    }
    debug_assert!(!bytes.is_empty());
    debug_assert!(imports.len() <= MAX_WASM_IMPORT_EVIDENCE);
    Ok(WasmInspection {
        module_kind: module_kind.unwrap_or("unknown").to_string(),
        imports,
    })
}

fn parse_core_import(
    import: wasmparser::Result<wasmparser::Import<'_>>,
) -> crate::failures::Result<super::super::model::observed::WasmImportEvidence> {
    let import = import
        .map_err(|error| crate::failures::Failure::invalid_harness(format!("wasm import parse failed: {error}")))?;
    Ok(super::super::model::observed::WasmImportEvidence {
        module: import.module.to_string(),
        name: import.name.to_string(),
        kind: wasm_type_ref_kind(&import.ty).to_string(),
    })
}

fn parse_component_import(
    import: wasmparser::Result<wasmparser::ComponentImport<'_>>,
) -> crate::failures::Result<super::super::model::observed::WasmImportEvidence> {
    let import = import.map_err(|error| {
        crate::failures::Failure::invalid_harness(format!("wasm component import parse failed: {error}"))
    })?;
    Ok(super::super::model::observed::WasmImportEvidence {
        module: "component".to_string(),
        name: import.name.0.to_string(),
        kind: format!("component:{:?}", import.ty.kind()),
    })
}

pub(in super::super) fn validate_wasm_imports(
    actor_id: &str,
    imports: &[super::super::model::observed::WasmImportEvidence],
    allowed_hostcalls: &[String],
) -> crate::failures::Result<()> {
    for import in imports {
        if import.module == "molten:hostcall" {
            if import.kind != "func" {
                return Err(crate::failures::Failure::invalid_harness(format!(
                    "Wasm executor import {}::{} for actor {actor_id} must be a function hostcall",
                    import.module, import.name
                )));
            }
            if !allowed_hostcalls.iter().any(|allowed| allowed == &import.name) {
                return Err(crate::failures::Failure::invalid_harness(format!(
                    "Wasm executor import {}::{} for actor {actor_id} is not in allowed hostcalls",
                    import.module, import.name
                )));
            }
            continue;
        }
        if import.module == "component" && allowed_hostcalls.iter().any(|allowed| allowed == &import.name) {
            continue;
        }
        return Err(crate::failures::Failure::invalid_harness(format!(
            "Wasm executor import {}::{} for actor {actor_id} is not an allowed Molten hostcall; WASI and ambient imports remain disabled",
            import.module, import.name
        )));
    }
    debug_assert!(!actor_id.is_empty());
    debug_assert!(imports.iter().all(|import| allowed_hostcalls.iter().any(|allowed| allowed == &import.name)));
    Ok(())
}

fn wasm_type_ref_kind(ty: &wasmparser::TypeRef) -> &'static str {
    match ty {
        wasmparser::TypeRef::Func(_) => "func",
        wasmparser::TypeRef::Table(_) => "table",
        wasmparser::TypeRef::Memory(_) => "memory",
        wasmparser::TypeRef::Global(_) => "global",
        wasmparser::TypeRef::Tag(_) => "tag",
    }
}

fn wasm_import_value(import: &super::super::model::observed::WasmImportEvidence) -> preserves::IOValue {
    crate::codec::record("import", vec![
        crate::codec::string(&import.module),
        crate::codec::string(&import.name),
        crate::codec::string(&import.kind),
    ])
}

pub fn wasm_module_ref(config: &super::super::model::WasmExecutorConfig) -> crate::failures::Result<String> {
    crate::codec::canonical_hash(&crate::codec::record("wasm-module-bytes-v1", vec![crate::codec::string(
        &config.module_hex,
    )]))
}

pub fn wasm_executor_export_name(operation: &str) -> String {
    format!("molten_hostcall_{operation}")
}

pub(in super::super) fn wasm_wit_ref(
    config: &super::super::model::WasmExecutorConfig,
) -> crate::failures::Result<String> {
    crate::codec::canonical_hash(&crate::codec::string(&config.wit))
}

pub fn wasm_module_bytes(config: &super::super::model::WasmExecutorConfig) -> crate::failures::Result<Vec<u8>> {
    decode_hex_bytes(&config.module_hex, crate::codec::FieldLabel("Wasm executor module hex"))
}

pub(in super::super) fn normalize_hex(
    input: &str,
    field: crate::codec::FieldLabel<'_>,
) -> crate::failures::Result<String> {
    let field = field.0;
    let mut normalized = String::new();
    for character in input.chars() {
        if character.is_ascii_whitespace() || character == '_' {
            continue;
        }
        if !character.is_ascii_hexdigit() {
            return Err(crate::failures::Failure::invalid_harness(format!(
                "{field} contains non-hex character {character:?}"
            )));
        }
        normalized.push(character.to_ascii_lowercase());
    }
    if normalized.is_empty() {
        return Err(crate::failures::Failure::invalid_harness(format!("{field} must not be empty")));
    }
    if !normalized.len().is_multiple_of(2) {
        return Err(crate::failures::Failure::invalid_harness(format!(
            "{field} must contain an even number of hex digits"
        )));
    }
    debug_assert!(!normalized.is_empty());
    debug_assert!(normalized.len().is_multiple_of(2));
    Ok(normalized)
}

fn decode_hex_bytes(input: &str, field: crate::codec::FieldLabel<'_>) -> crate::failures::Result<Vec<u8>> {
    let normalized = normalize_hex(input, field)?;
    let mut bytes = Vec::with_capacity(normalized.len() / 2);
    for index in (0..normalized.len()).step_by(2) {
        let byte = u8::from_str_radix(&normalized[index..index.saturating_add(2)], 16).map_err(|error| {
            crate::failures::Failure::invalid_harness(format!(
                "{} contains invalid byte at offset {index}: {error}",
                field.0
            ))
        })?;
        bytes.push(byte);
    }
    Ok(bytes)
}
