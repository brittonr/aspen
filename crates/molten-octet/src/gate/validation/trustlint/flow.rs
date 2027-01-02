use super::predicates::*;
use super::*;

#[derive(Default)]
pub(super) struct TaintState {
    pub(super) untrusted_payload_vars: std::collections::BTreeSet<String>,
    pub(super) tainted_pubkey_vars: std::collections::BTreeSet<String>,
    pub(super) pinned_root_vars: std::collections::BTreeSet<String>,
}

struct CallSite<'a> {
    file_label: &'a str,
    symbol: &'a str,
    tokens: &'a [super::super::scanner::Token],
    callee_idx: usize,
    callee: &'a str,
    args: &'a [super::super::scanner::Token],
}

pub(super) fn analyze_function(
    file_label: &str,
    function: &super::super::syntax::ParsedFunction<'_>,
    deserializable_types: &std::collections::BTreeSet<String>,
    findings: &mut FindingSink,
) {
    let mut state = TaintState::default();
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
    debug_assert!(!function.symbol.is_empty());
    debug_assert!(state.pinned_root_vars.len() <= function.params.len());
    let loc = ScanLocation {
        file_label,
        symbol: &function.symbol,
    };
    analyze_block(loc, function.body, &mut state, findings);
}

#[derive(Clone, Copy)]
struct ScanLocation<'a> {
    file_label: &'a str,
    symbol: &'a str,
}

struct BlockScanFrame<'a> {
    stmts: Vec<&'a [super::super::scanner::Token]>,
    stmt_idx: usize,
    scan_idx: usize,
    is_stmt_analyzed: bool,
}

fn find_next_nested_block<'a>(
    stmt: &'a [super::super::scanner::Token],
    scan_idx: &mut usize,
) -> Option<(&'a [super::super::scanner::Token], u64)> {
    while *scan_idx < stmt.len() {
        let idx = *scan_idx;
        if stmt[idx].is_punct('{')
            && let Some(close) =
                super::super::scanner::find_matching_delim(stmt, idx, super::super::scanner::DelimPair::BRACES)
        {
            *scan_idx = close.saturating_add(1);
            return Some((&stmt[idx.saturating_add(1)..close], stmt[idx].line));
        }
        *scan_idx = idx.saturating_add(1);
    }
    None
}

fn build_block_frame<'a>(
    loc: ScanLocation<'_>,
    inner_tokens: &'a [super::super::scanner::Token],
) -> std::result::Result<BlockScanFrame<'a>, SelfReferentialPubkeyFinding> {
    let stmts = super::super::syntax::split_top_level(inner_tokens, ';').map_err(|exceeded| {
        bound_exceeded_finding(BoundExceededSpec {
            file_label: loc.file_label,
            symbol: loc.symbol,
            line: exceeded.line,
            kind: exceeded.kind,
            max_items: exceeded.max_items,
        })
    })?;
    Ok(BlockScanFrame {
        stmts,
        stmt_idx: 0,
        scan_idx: 0,
        is_stmt_analyzed: false,
    })
}

fn analyze_block(
    loc: ScanLocation<'_>,
    tokens: &[super::super::scanner::Token],
    state: &mut TaintState,
    findings: &mut FindingSink,
) {
    let Ok(initial) = build_block_frame(loc, tokens).map_err(|f| findings.push(f)) else {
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
                process_let_statement(loc, stmt, state, findings);
            }
            scan_calls_in_tokens(loc, stmt, state, findings);
            frame.is_stmt_analyzed = true;
        }
        if let Some((inner_tokens, line)) = find_next_nested_block(stmt, &mut frame.scan_idx) {
            if stack.len() >= MAX_BLOCK_NESTING_DEPTH {
                findings.push(bound_exceeded_finding(BoundExceededSpec {
                    file_label: loc.file_label,
                    symbol: loc.symbol,
                    line,
                    kind: "block_nesting_depth",
                    max_items: MAX_BLOCK_NESTING_DEPTH,
                }));
                return;
            }
            match build_block_frame(loc, inner_tokens) {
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
    debug_assert!(stack.is_empty());
    debug_assert!(!loc.symbol.is_empty());
}

fn process_let_statement(
    loc: ScanLocation<'_>,
    stmt: &[super::super::scanner::Token],
    state: &mut TaintState,
    findings: &mut FindingSink,
) {
    let Some(eq_pos) = super::super::syntax::find_top_level_punct(stmt, '=') else {
        return;
    };
    let pat = &stmt[1..eq_pos];
    let rhs = &stmt[eq_pos.saturating_add(1)..];
    debug_assert!(eq_pos < stmt.len());
    debug_assert!(!stmt.is_empty());
    let bound_names = match super::super::syntax::extract_bound_identifiers(pat) {
        Ok(names) => names,
        Err(exceeded) => {
            findings.push(bound_exceeded_finding(BoundExceededSpec {
                file_label: loc.file_label,
                symbol: loc.symbol,
                line: exceeded.line,
                kind: exceeded.kind,
                max_items: exceeded.max_items,
            }));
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
    loc: ScanLocation<'_>,
    tokens: &[super::super::scanner::Token],
    state: &TaintState,
    findings: &mut FindingSink,
) {
    let mut idx = 0_usize;
    while idx < tokens.len() {
        let is_call_open = idx > 0 && tokens[idx].is_punct('(');
        if is_call_open
            && let Some(close_paren) =
                super::super::scanner::find_matching_delim(tokens, idx, super::super::scanner::DelimPair::PARENS)
            && let Some(callee) = tokens[idx.saturating_sub(1)].as_ident()
        {
            debug_assert!(close_paren < tokens.len());
            debug_assert!(idx < close_paren);
            let site = CallSite {
                file_label: loc.file_label,
                symbol: loc.symbol,
                tokens,
                callee_idx: idx.saturating_sub(1),
                callee,
                args: &tokens[idx.saturating_add(1)..close_paren],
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
    debug_assert!(site.callee_idx < site.tokens.len());
    debug_assert!(!site.callee.is_empty());
    let line = site.tokens[site.callee_idx].line;
    if is_verify_call && site.callee_idx >= 2 && site.tokens[site.callee_idx.saturating_sub(1)].is_punct('.') {
        let receiver = super::super::syntax::extract_receiver_slice(site.tokens, site.callee_idx.saturating_sub(1));
        if is_pinned_root_expression(receiver, state) {
            return;
        }
        if expression_carries_tainted_pubkey(receiver, state) {
            let expr = format!("{}.{}(...)", super::super::syntax::render_tokens(receiver), site.callee);
            findings.push(SelfReferentialPubkeyFinding {
                rule: SELF_REFERENTIAL_PUBKEY_VERIFY_RULE,
                file: site.file_label.to_owned(),
                line,
                symbol: site.symbol.to_owned(),
                offending_expression: expr,
                remediation: SELF_REFERENTIAL_PUBKEY_REMEDIATION,
            });
            return;
        }
    }
    let args = match super::super::syntax::split_top_level(site.args, ',') {
        Ok(args) => args,
        Err(ex) => {
            findings.push(bound_exceeded_finding(BoundExceededSpec {
                file_label: site.file_label,
                symbol: site.symbol,
                line: ex.line,
                kind: ex.kind,
                max_items: ex.max_items,
            }));
            return;
        }
    };
    let Some(arg) = args
        .into_iter()
        .find(|a| !is_pinned_root_expression(a, state) && expression_carries_tainted_pubkey(a, state))
    else {
        return;
    };
    findings.push(SelfReferentialPubkeyFinding {
        rule: SELF_REFERENTIAL_PUBKEY_VERIFY_RULE,
        file: site.file_label.to_owned(),
        line,
        symbol: site.symbol.to_owned(),
        offending_expression: format!("{}({})", site.callee, super::super::syntax::render_tokens(arg)),
        remediation: SELF_REFERENTIAL_PUBKEY_REMEDIATION,
    });
}
