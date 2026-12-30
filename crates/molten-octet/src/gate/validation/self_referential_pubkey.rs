//! Static structural Rust lint banning self-referential public-key signature verification.
//!
//! Parses Rust tokens, `#[derive(Deserialize)]` structs, `impl` blocks, `fn` parameter lists,
//! `let` taint bindings (including struct destructuring and key-decoding helpers), and call
//! expressions to detect signature verification callsites whose verifying public key originates
//! from an untrusted deserialized payload rather than an externally supplied `PinnedTrustRoot`
//! verified through `noble_admit_core`.
//!
//! Scope note: this rule runs deterministically inside `molten-octet` with zero third-party parser
//! crates (mirroring rule `self_referential_pubkey_verification` in upstream `cargo-octet`).
// r[impl molten.trust.octet_ban_self_referential_pubkey_verify]

use super::super::*;

pub const SELF_REFERENTIAL_PUBKEY_VERIFY_RULE: &str = "self_referential_pubkey_verification";
pub const SELF_REFERENTIAL_PUBKEY_REMEDIATION: &str = "Route signature verification through `noble_admit_core` accepting an externally supplied `&PinnedTrustRoot` (or `&PinnedTrustRootSet`), never a public key extracted from the untrusted payload.";

const MAX_SCAN_RUST_FILES: usize = 4_096;
const MAX_SCAN_DIR_DEPTH: usize = 32;
const MAX_SCAN_DIR_ENTRIES: usize = 4_096;
const MAX_SELF_REFERENTIAL_PUBKEY_FINDINGS: usize = 4_096;
const MAX_BLOCK_NESTING_DEPTH: usize = 256;

const fn usize_to_u64(value: usize) -> u64 {
    const { assert!(usize::BITS <= u64::BITS) };
    value as u64
}

const PUBKEY_FIELD_NAMES: &[&str] = &[
    "pubkey",
    "public_key",
    "ed25519_public_key",
    "verifying_key",
    "signer_key",
    "signer_key_id",
    "signer_pubkey",
    "claimed_signer_pubkey",
    "root_pubkey",
    "key_hex",
];

const SIGNATURE_VERIFY_CALLEES: &[&str] = &[
    "verify",
    "verify_strict",
    "verify_signature",
    "verify_signature_strict",
    "verify_ed25519",
    "verify_ed25519_strict",
    "verify_detached",
    "verify_trust",
    "verify_source_gate_trust_envelope",
    "verify_source_gate_trust_envelope_with_set",
    "verify_against_pinned_root",
];

const DESERIALIZE_CALLEES: &[&str] = &[
    "from_slice",
    "from_str",
    "from_reader",
    "from_bytes",
    "from_value",
    "deserialize",
    "decode_canonical",
    "parse_and_validate_mantle_trust",
    "parse_untrusted",
];

const PINNED_ROOT_TYPES: &[&str] = &["PinnedTrustRoot", "PinnedTrustRootSet", "PinnedEd25519Allowlist"];

const SAFE_PINNED_LOOKUP_METHODS: &[&str] = &["lookup", "find_matching_root", "matches_public_key"];

const PINNED_ANCHOR_CONSTRUCTORS: &[&str] = &[
    "from_compiled_anchor",
    "from_attested_store",
    "from_pinned_roots",
    "from_hex_keys",
];

const TAINT_SOURCE_CALLEES: &[&str] = &["leak"];

/// A single violation of the self-referential public-key signature verification rule.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SelfReferentialPubkeyFinding {
    pub rule: &'static str,
    pub file: String,
    pub line: u64,
    pub symbol: String,
    pub offending_expression: String,
    pub remediation: &'static str,
}

impl SelfReferentialPubkeyFinding {
    pub fn format_diagnostic(&self) -> String {
        format!(
            "[{}] {}:{}: in `{}`: self-referential public-key signature verification via `{}`; {}",
            self.rule, self.file, self.line, self.symbol, self.offending_expression, self.remediation
        )
    }
}

/// Deterministic summary emitted by scanning one or more Rust source units.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SelfReferentialPubkeyScanReport {
    pub decision: String,
    pub files_scanned: u64,
    pub findings: Vec<SelfReferentialPubkeyFinding>,
    pub diagnostics: Vec<String>,
}

fn bound_exceeded_finding(
    file_label: &str,
    symbol: &str,
    line: u64,
    kind: &str,
    limit: usize,
) -> SelfReferentialPubkeyFinding {
    SelfReferentialPubkeyFinding {
        rule: SELF_REFERENTIAL_PUBKEY_VERIFY_RULE,
        file: file_label.to_owned(),
        line,
        symbol: symbol.to_owned(),
        offending_expression: format!("scanner_bound_exceeded({kind} > {limit})"),
        remediation: SELF_REFERENTIAL_PUBKEY_REMEDIATION,
    }
}

/// Lints a single Rust source string for self-referential public-key signature verification.
///
/// Fails closed by emitting a finding if any lexer or parser capacity bound is exceeded.
pub fn lint_rust_source_for_self_referential_pubkey(
    file_label: &str,
    source: &str,
) -> Vec<SelfReferentialPubkeyFinding> {
    let tokens = match super::rust_lexer::tokenize_rust(source) {
        Ok(tokens) => tokens,
        Err(exceeded) => {
            return vec![bound_exceeded_finding(
                file_label,
                "<file>",
                exceeded.line,
                "lexed_tokens",
                exceeded.limit,
            )];
        }
    };
    let deserializable_types = super::rust_parser::collect_deserializable_types(&tokens);
    let functions = match super::rust_parser::collect_functions(&tokens, None) {
        Ok(functions) => functions,
        Err(exceeded) => {
            return vec![bound_exceeded_finding(
                file_label,
                "<file>",
                exceeded.line,
                exceeded.kind,
                exceeded.limit,
            )];
        }
    };
    let mut findings = FindingSink::new();
    for function in functions {
        analyze_function(file_label, &function, &deserializable_types, &mut findings);
    }
    findings.into_vec()
}

struct FindingSink {
    items: Vec<SelfReferentialPubkeyFinding>,
}

impl FindingSink {
    fn new() -> Self {
        Self { items: Vec::new() }
    }

    fn push(&mut self, finding: SelfReferentialPubkeyFinding) {
        self.items.push(finding);
    }

    fn extend(&mut self, findings: Vec<SelfReferentialPubkeyFinding>) {
        self.items.extend(findings);
    }

    fn into_vec(self) -> Vec<SelfReferentialPubkeyFinding> {
        self.items
    }
}

/// Scans an explicit list of `(file_label, rust_source)` pairs and emits a fail-closed report.
pub fn scan_rust_sources_for_self_referential_pubkey(sources: &[(&str, &str)]) -> SelfReferentialPubkeyScanReport {
    let mut findings = Vec::with_capacity(sources.len().min(MAX_SELF_REFERENTIAL_PUBKEY_FINDINGS));
    for &(file_label, source) in sources {
        if findings.len() >= MAX_SELF_REFERENTIAL_PUBKEY_FINDINGS {
            break;
        }
        let remaining = MAX_SELF_REFERENTIAL_PUBKEY_FINDINGS.saturating_sub(findings.len());
        findings.extend(lint_rust_source_for_self_referential_pubkey(file_label, source).into_iter().take(remaining));
    }
    let diagnostics = findings.iter().map(SelfReferentialPubkeyFinding::format_diagnostic).collect();
    let decision = if findings.is_empty() { "pass" } else { "deny" }.to_owned();
    let files_scanned = usize_to_u64(sources.len());
    SelfReferentialPubkeyScanReport {
        decision,
        files_scanned,
        findings,
        diagnostics,
    }
}

/// Bounded iterative directory scan checking every `.rs` file under `root` for self-referential
/// public-key signature verification.
pub fn scan_directory_for_self_referential_pubkey(root: &cap_std::fs::Dir) -> Result<SelfReferentialPubkeyScanReport> {
    let mut findings = FindingSink::new();
    let mut files_scanned = 0_u64;
    scan_dir_bounded(root, &mut files_scanned, &mut findings)?;
    let findings = findings.into_vec();
    let diagnostics = findings.iter().map(SelfReferentialPubkeyFinding::format_diagnostic).collect();
    let decision = if findings.is_empty() { "pass" } else { "deny" }.to_owned();
    Ok(SelfReferentialPubkeyScanReport {
        decision,
        files_scanned,
        findings,
        diagnostics,
    })
}

enum ScanDir<'a> {
    Root(&'a cap_std::fs::Dir),
    Child(cap_std::fs::Dir),
}

impl ScanDir<'_> {
    fn as_dir(&self) -> &cap_std::fs::Dir {
        match self {
            Self::Root(dir) => dir,
            Self::Child(dir) => dir,
        }
    }
}

struct DirScanFrame<'a> {
    dir: ScanDir<'a>,
    prefix: String,
    depth: usize,
    entries: std::vec::IntoIter<(String, cap_std::fs::FileType)>,
}

fn read_sorted_dir_entries(dir: &cap_std::fs::Dir, prefix: &str) -> Result<Vec<(String, cap_std::fs::FileType)>> {
    let mut entries = Vec::with_capacity(64);
    for entry in dir
        .entries()
        .map_err(|error| MoltenError::invalid_harness(format!("read dir `{prefix}`: {error}")))?
    {
        if entries.len() >= MAX_SCAN_DIR_ENTRIES {
            return Err(MoltenError::invalid_harness("self-referential pubkey scan exceeded directory entry bound"));
        }
        let entry = entry.map_err(|error| MoltenError::invalid_harness(format!("dir entry `{prefix}`: {error}")))?;
        let name = entry.file_name().to_string_lossy().into_owned();
        if name == "target" || name == ".git" {
            continue;
        }
        let file_type = entry
            .file_type()
            .map_err(|error| MoltenError::invalid_harness(format!("file type `{name}`: {error}")))?;
        entries.push((name, file_type));
    }
    entries.sort_by(|left, right| left.0.cmp(&right.0));
    Ok(entries)
}

fn scan_dir_bounded(root: &cap_std::fs::Dir, files_scanned: &mut u64, findings: &mut FindingSink) -> Result<()> {
    let max_stack = MAX_SCAN_DIR_DEPTH.saturating_add(1);
    let mut stack = Vec::with_capacity(max_stack);
    let root_entries = read_sorted_dir_entries(root, "")?;
    stack.push(DirScanFrame {
        dir: ScanDir::Root(root),
        prefix: String::new(),
        depth: 0,
        entries: root_entries.into_iter(),
    });

    while !stack.is_empty() {
        let stack_len = stack.len();
        let Some(frame) = stack.last_mut() else {
            break;
        };
        let Some((name, file_type)) = frame.entries.next() else {
            stack.pop();
            continue;
        };
        let rel_path = if frame.prefix.is_empty() {
            name.clone()
        } else {
            format!("{}/{name}", frame.prefix)
        };
        if file_type.is_dir() {
            let next_depth = frame.depth.saturating_add(1);
            if next_depth > MAX_SCAN_DIR_DEPTH || stack_len >= max_stack {
                return Err(MoltenError::invalid_harness(
                    "self-referential pubkey scan exceeded directory depth bound",
                ));
            }
            let child = frame
                .dir
                .as_dir()
                .open_dir(&name)
                .map_err(|error| MoltenError::invalid_harness(format!("open dir `{rel_path}`: {error}")))?;
            let child_entries = read_sorted_dir_entries(&child, &rel_path)?;
            stack.push(DirScanFrame {
                dir: ScanDir::Child(child),
                prefix: rel_path,
                depth: next_depth,
                entries: child_entries.into_iter(),
            });
        } else if file_type.is_file() && name.ends_with(RUST_SOURCE_EXTENSION) {
            if *files_scanned >= usize_to_u64(MAX_SCAN_RUST_FILES) {
                return Err(MoltenError::invalid_harness("self-referential pubkey scan exceeded file count bound"));
            }
            let source = frame
                .dir
                .as_dir()
                .read_to_string(&name)
                .map_err(|error| MoltenError::invalid_harness(format!("read `{rel_path}`: {error}")))?;
            *files_scanned = files_scanned.saturating_add(1);
            findings.extend(lint_rust_source_for_self_referential_pubkey(&rel_path, &source));
        }
    }
    Ok(())
}

struct TaintState {
    untrusted_payload_vars: std::collections::BTreeSet<String>,
    tainted_pubkey_vars: std::collections::BTreeSet<String>,
    pinned_root_vars: std::collections::BTreeSet<String>,
}

struct CallSite<'a> {
    file_label: &'a str,
    symbol: &'a str,
    tokens: &'a [super::rust_lexer::Token],
    callee_idx: usize,
    callee: &'a str,
    args: &'a [super::rust_lexer::Token],
}

fn analyze_function(
    file_label: &str,
    function: &super::rust_parser::ParsedFunction<'_>,
    deserializable_types: &std::collections::BTreeSet<String>,
    findings: &mut FindingSink,
) {
    let mut state = TaintState {
        untrusted_payload_vars: std::collections::BTreeSet::new(),
        tainted_pubkey_vars: std::collections::BTreeSet::new(),
        pinned_root_vars: std::collections::BTreeSet::new(),
    };
    if let Some(self_ty) = function.enclosing_self_type.as_deref()
        && deserializable_types.contains(self_ty)
    {
        state.untrusted_payload_vars.insert("self".to_owned());
    }
    for (name, ty_tokens) in &function.params {
        if tokens_mention_any(ty_tokens, PINNED_ROOT_TYPES) {
            state.pinned_root_vars.insert(name.clone());
        } else if ty_tokens.iter().any(|tok| tok.as_ident().is_some_and(|id| deserializable_types.contains(id))) {
            state.untrusted_payload_vars.insert(name.clone());
        }
    }
    analyze_block(file_label, &function.symbol, function.body, &mut state, findings);
}

struct BlockScanFrame<'a> {
    stmts: Vec<&'a [super::rust_lexer::Token]>,
    stmt_idx: usize,
    scan_idx: usize,
    is_stmt_analyzed: bool,
}

fn find_next_nested_block<'a>(
    stmt: &'a [super::rust_lexer::Token],
    scan_idx: &mut usize,
) -> Option<(&'a [super::rust_lexer::Token], u64)> {
    while *scan_idx < stmt.len() {
        let idx = *scan_idx;
        if stmt[idx].is_punct('{')
            && let Some(close) = super::rust_lexer::find_matching_delim(stmt, idx, '{', '}')
        {
            *scan_idx = close.saturating_add(1);
            return Some((&stmt[idx + 1..close], stmt[idx].line));
        }
        *scan_idx = idx.saturating_add(1);
    }
    None
}

fn build_block_frame<'a>(
    file_label: &str,
    symbol: &str,
    inner_tokens: &'a [super::rust_lexer::Token],
) -> std::result::Result<BlockScanFrame<'a>, SelfReferentialPubkeyFinding> {
    let stmts = super::rust_parser::split_top_level(inner_tokens, ';')
        .map_err(|exceeded| bound_exceeded_finding(file_label, symbol, exceeded.line, exceeded.kind, exceeded.limit))?;
    Ok(BlockScanFrame {
        stmts,
        stmt_idx: 0,
        scan_idx: 0,
        is_stmt_analyzed: false,
    })
}

fn analyze_block(
    file_label: &str,
    symbol: &str,
    tokens: &[super::rust_lexer::Token],
    state: &mut TaintState,
    findings: &mut FindingSink,
) {
    let Ok(initial) = build_block_frame(file_label, symbol, tokens).map_err(|f| findings.push(f)) else {
        return;
    };
    let mut stack = Vec::with_capacity(MAX_BLOCK_NESTING_DEPTH);
    stack.push(initial);

    while let Some(frame) = stack.last_mut() {
        if frame.stmt_idx >= frame.stmts.len() {
            stack.pop();
            continue;
        }
        let stmt = frame.stmts[frame.stmt_idx];
        if stmt.is_empty() {
            frame.stmt_idx = frame.stmt_idx.saturating_add(1);
            frame.scan_idx = 0;
            frame.is_stmt_analyzed = false;
            continue;
        }
        if !frame.is_stmt_analyzed {
            if stmt.first().is_some_and(|tok| tok.is_ident("let")) {
                process_let_statement(file_label, symbol, stmt, state, findings);
            }
            scan_calls_in_tokens(file_label, symbol, stmt, state, findings);
            frame.is_stmt_analyzed = true;
        }
        if let Some((inner_tokens, line)) = find_next_nested_block(stmt, &mut frame.scan_idx) {
            if stack.len() >= MAX_BLOCK_NESTING_DEPTH {
                findings.push(bound_exceeded_finding(
                    file_label,
                    symbol,
                    line,
                    "block_nesting_depth",
                    MAX_BLOCK_NESTING_DEPTH,
                ));
                return;
            }
            match build_block_frame(file_label, symbol, inner_tokens) {
                Ok(child) => stack.push(child),
                Err(finding) => {
                    findings.push(finding);
                    return;
                }
            }
            continue;
        }
        frame.stmt_idx = frame.stmt_idx.saturating_add(1);
        frame.scan_idx = 0;
        frame.is_stmt_analyzed = false;
    }
}

fn process_let_statement(
    file_label: &str,
    symbol: &str,
    stmt: &[super::rust_lexer::Token],
    state: &mut TaintState,
    findings: &mut FindingSink,
) {
    let Some(eq_pos) = super::rust_parser::find_top_level_punct(stmt, '=') else {
        return;
    };
    let pat = &stmt[1..eq_pos];
    let rhs = &stmt[eq_pos + 1..];
    let bound_names = match super::rust_parser::extract_bound_identifiers(pat) {
        Ok(names) => names,
        Err(exceeded) => {
            findings.push(bound_exceeded_finding(file_label, symbol, exceeded.line, exceeded.kind, exceeded.limit));
            return;
        }
    };

    if is_pinned_root_expression(rhs, state) {
        for name in bound_names {
            state.pinned_root_vars.insert(name.clone());
            state.tainted_pubkey_vars.remove(&name);
        }
        return;
    }
    if expression_carries_tainted_pubkey(rhs, state) {
        for name in bound_names {
            state.tainted_pubkey_vars.insert(name);
        }
        return;
    }
    if is_deserialization_expression(rhs) {
        for name in bound_names {
            state.untrusted_payload_vars.insert(name);
        }
        return;
    }
    if pat.iter().any(|tok| tok.is_punct('{')) && rhs_mentions_untrusted_var(rhs, state) {
        for name in bound_names {
            if PUBKEY_FIELD_NAMES.contains(&name.as_str()) {
                state.tainted_pubkey_vars.insert(name);
            }
        }
    }
}

fn scan_calls_in_tokens(
    file_label: &str,
    symbol: &str,
    tokens: &[super::rust_lexer::Token],
    state: &TaintState,
    findings: &mut FindingSink,
) {
    let mut idx = 0_usize;
    while idx < tokens.len() {
        if tokens[idx].is_punct('(')
            && idx > 0
            && let Some(close_paren) = super::rust_lexer::find_matching_delim(tokens, idx, '(', ')')
            && let Some(callee) = tokens[idx - 1].as_ident()
        {
            let site = CallSite {
                file_label,
                symbol,
                tokens,
                callee_idx: idx - 1,
                callee,
                args: &tokens[idx + 1..close_paren],
            };
            check_call_site(&site, state, findings);
        }
        idx = idx.saturating_add(1);
    }
}

fn check_call_site(site: &CallSite<'_>, state: &TaintState, findings: &mut FindingSink) {
    let is_verify_call = SIGNATURE_VERIFY_CALLEES.contains(&site.callee);
    let is_anchor_ctor = PINNED_ANCHOR_CONSTRUCTORS.contains(&site.callee);
    if !is_verify_call && !is_anchor_ctor {
        return;
    }
    let line = site.tokens[site.callee_idx].line;

    if is_verify_call && site.callee_idx >= 2 && site.tokens[site.callee_idx - 1].is_punct('.') {
        let receiver = super::rust_parser::extract_receiver_slice(site.tokens, site.callee_idx - 1);
        if is_pinned_root_expression(receiver, state) {
            return;
        }
        if expression_carries_tainted_pubkey(receiver, state) {
            findings.push(SelfReferentialPubkeyFinding {
                rule: SELF_REFERENTIAL_PUBKEY_VERIFY_RULE,
                file: site.file_label.to_owned(),
                line,
                symbol: site.symbol.to_owned(),
                offending_expression: format!("{}.{}(...)", super::rust_parser::render_tokens(receiver), site.callee),
                remediation: SELF_REFERENTIAL_PUBKEY_REMEDIATION,
            });
            return;
        }
    }

    let args = match super::rust_parser::split_top_level(site.args, ',') {
        Ok(args) => args,
        Err(exceeded) => {
            findings.push(bound_exceeded_finding(
                site.file_label,
                site.symbol,
                exceeded.line,
                exceeded.kind,
                exceeded.limit,
            ));
            return;
        }
    };
    for arg in args {
        if is_pinned_root_expression(arg, state) {
            continue;
        }
        if expression_carries_tainted_pubkey(arg, state) {
            findings.push(SelfReferentialPubkeyFinding {
                rule: SELF_REFERENTIAL_PUBKEY_VERIFY_RULE,
                file: site.file_label.to_owned(),
                line,
                symbol: site.symbol.to_owned(),
                offending_expression: format!("{}({})", site.callee, super::rust_parser::render_tokens(arg)),
                remediation: SELF_REFERENTIAL_PUBKEY_REMEDIATION,
            });
            return;
        }
    }
}

fn is_pinned_root_expression(tokens: &[super::rust_lexer::Token], state: &TaintState) -> bool {
    // 1. Safe allowlist lookup on an already-pinned variable: `<pinned_var>.lookup(...)` or
    //    `<pinned_var>.find_matching_root(...)`. The argument is the untrusted key hint being checked
    //    against the pinned set, and the return value is the pinned root itself.
    for (idx, tok) in tokens.iter().enumerate() {
        if tok.is_punct('.')
            && let Some(method) = tokens.get(idx + 1).and_then(super::rust_lexer::Token::as_ident)
            && SAFE_PINNED_LOOKUP_METHODS.contains(&method)
            && idx > 0
            && tokens[idx - 1].as_ident().is_some_and(|recv| state.pinned_root_vars.contains(recv))
        {
            return true;
        }
    }

    // 2. If the expression carries ANY tainted pubkey (e.g., wrapping `&doc.ed25519_public_key` inside
    //    `PinnedTrustRoot::from_compiled_anchor(...)`), it is NEVER a safe pinned root!
    if expression_carries_tainted_pubkey(tokens, state) {
        return false;
    }

    // 3. Untainted pinned root variable or untainted anchor constructor call.
    if tokens.iter().any(|tok| tok.as_ident().is_some_and(|id| state.pinned_root_vars.contains(id))) {
        return true;
    }
    tokens_mention_any(tokens, PINNED_ROOT_TYPES)
        && tokens.iter().any(|tok| tok.as_ident().is_some_and(|id| PINNED_ANCHOR_CONSTRUCTORS.contains(&id)))
}

fn is_deserialization_expression(tokens: &[super::rust_lexer::Token]) -> bool {
    tokens.iter().any(|tok| tok.as_ident().is_some_and(|id| DESERIALIZE_CALLEES.contains(&id)))
}

fn rhs_mentions_untrusted_var(tokens: &[super::rust_lexer::Token], state: &TaintState) -> bool {
    tokens.iter().any(|tok| tok.as_ident().is_some_and(|id| state.untrusted_payload_vars.contains(id)))
}

fn expression_carries_tainted_pubkey(tokens: &[super::rust_lexer::Token], state: &TaintState) -> bool {
    for (idx, tok) in tokens.iter().enumerate() {
        if let Some(ident) = tok.as_ident() {
            if TAINT_SOURCE_CALLEES.contains(&ident) && is_call_invocation_at(tokens, idx) {
                return true;
            }
            if state.tainted_pubkey_vars.contains(ident)
                && !tokens.get(idx.saturating_sub(1)).is_some_and(|prev| prev.is_punct('.'))
            {
                return true;
            }
        }
        if tok.is_punct('.')
            && let Some(field) = tokens.get(idx + 1).and_then(super::rust_lexer::Token::as_ident)
            && PUBKEY_FIELD_NAMES.contains(&field)
            && idx > 0
        {
            if tokens[idx - 1].as_ident().is_some_and(|id| state.untrusted_payload_vars.contains(id)) {
                return true;
            }
            if idx >= 3
                && tokens[idx - 2].is_punct('.')
                && tokens[idx - 3].as_ident().is_some_and(|id| state.untrusted_payload_vars.contains(id))
            {
                return true;
            }
        }
    }
    false
}

fn is_call_invocation_at(tokens: &[super::rust_lexer::Token], ident_idx: usize) -> bool {
    let mut next = ident_idx.saturating_add(1);
    if tokens.get(next).is_some_and(|tok| tok.is_punct('(')) {
        return true;
    }
    if tokens.get(next).is_some_and(|tok| matches!(tok.kind, super::rust_lexer::TokenKind::ColonColon))
        && tokens.get(next + 1).is_some_and(|tok| tok.is_punct('<'))
    {
        next += 2;
        let mut depth = 1_usize;
        while next < tokens.len() && depth > 0 {
            if tokens[next].is_punct('<') {
                depth = depth.saturating_add(1);
            } else if tokens[next].is_punct('>') {
                depth = depth.saturating_sub(1);
            }
            next = next.saturating_add(1);
        }
        return depth == 0 && tokens.get(next).is_some_and(|tok| tok.is_punct('('));
    }
    false
}

fn tokens_mention_any(tokens: &[super::rust_lexer::Token], needles: &[&str]) -> bool {
    tokens.iter().any(|tok| tok.as_ident().is_some_and(|id| needles.contains(&id)))
}
