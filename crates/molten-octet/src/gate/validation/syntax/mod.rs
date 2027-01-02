//! Structural Rust item & statement parser helpers for `molten-octet` static source rules.
// r[impl molten.trust.octet_ban_self_referential_pubkey_verify]

mod items;

pub(super) struct ParsedFunction<'a> {
    pub(super) symbol: String,
    pub(super) enclosing_self_type: Option<String>,
    pub(super) params: Vec<(String, &'a [super::scanner::Token])>,
    pub(super) body: &'a [super::scanner::Token],
}

pub(super) fn collect_deserializable_types(tokens: &[super::scanner::Token]) -> std::collections::BTreeSet<String> {
    let mut types = std::collections::BTreeSet::new();
    let mut idx = 0_usize;
    let mut is_deserialize_pending = false;

    while idx < tokens.len() {
        if tokens[idx].is_punct('#')
            && tokens.get(idx.saturating_add(1)).is_some_and(|tok| tok.is_punct('['))
            && let Some(close) =
                super::scanner::find_matching_delim(tokens, idx.saturating_add(1), super::scanner::DelimPair::BRACKETS)
        {
            if items::attribute_derives_deserialize(&tokens[idx.saturating_add(2)..close]) {
                is_deserialize_pending = true;
            }
            idx = close.saturating_add(1);
            continue;
        }
        if tokens[idx].is_ident("struct") || tokens[idx].is_ident("enum") {
            if is_deserialize_pending
                && let Some(name) = tokens.get(idx.saturating_add(1)).and_then(super::scanner::Token::as_ident)
            {
                types.insert(name);
            }
            is_deserialize_pending = false;
        } else if tokens[idx].is_ident("fn") || tokens[idx].is_ident("impl") || tokens[idx].is_ident("mod") {
            is_deserialize_pending = false;
        }
        if tokens[idx].is_ident("impl")
            && let Some(for_ty) = items::parse_impl_deserialize_target(tokens, idx)
        {
            types.insert(for_ty);
        }
        idx = idx.saturating_add(1);
    }
    debug_assert!(idx >= tokens.len());
    debug_assert!(types.len() <= tokens.len());
    types.into_iter().map(str::to_owned).collect()
}

pub(super) const MAX_PARSED_FUNCTIONS: usize = 8_192;
pub(super) const MAX_BOUND_IDENTIFIERS: usize = 256;
pub(super) const MAX_TOP_LEVEL_PARTS: usize = 4_096;
pub(super) const MAX_IMPL_NESTING_DEPTH: usize = 64;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct ParserBoundExceeded {
    pub(super) kind: &'static str,
    pub(super) line: u64,
    pub(super) max_items: usize,
}

struct FunctionScanFrame<'a> {
    tokens: &'a [super::scanner::Token],
    self_type: Option<String>,
    idx: usize,
}

pub(super) fn collect_functions<'a>(
    tokens: &'a [super::scanner::Token],
    self_type: Option<&str>,
) -> Result<Vec<ParsedFunction<'a>>, ParserBoundExceeded> {
    let mut out = Vec::with_capacity((tokens.len() >> 4).min(MAX_PARSED_FUNCTIONS));
    let mut frames = Vec::with_capacity(MAX_IMPL_NESTING_DEPTH);
    frames.push(FunctionScanFrame {
        tokens,
        self_type: self_type.map(str::to_owned),
        idx: 0,
    });

    while let Some(frame) = frames.last_mut() {
        if frame.idx >= frame.tokens.len() {
            frames.pop();
            continue;
        }
        let idx = frame.idx;
        let slice = frame.tokens;
        if slice[idx].is_ident("impl")
            && let Some((target_type, open_brace, close_brace)) = items::parse_impl_block(slice, idx)
        {
            frame.idx = close_brace.saturating_add(1);
            if frames.len() >= MAX_IMPL_NESTING_DEPTH {
                return Err(ParserBoundExceeded {
                    kind: "impl_nesting_depth",
                    line: slice[idx].line,
                    max_items: MAX_IMPL_NESTING_DEPTH,
                });
            }
            frames.push(FunctionScanFrame {
                tokens: &slice[open_brace.saturating_add(1)..close_brace],
                self_type: Some(target_type),
                idx: 0,
            });
            continue;
        }
        if slice[idx].is_ident("fn")
            && let Some((parsed, next_idx)) = items::parse_fn_item(slice, idx, frame.self_type.as_deref())?
        {
            if out.len() >= MAX_PARSED_FUNCTIONS {
                return Err(ParserBoundExceeded {
                    kind: "parsed_functions",
                    line: slice[idx].line,
                    max_items: MAX_PARSED_FUNCTIONS,
                });
            }
            out.push(parsed);
            frame.idx = next_idx;
            continue;
        }
        frame.idx = idx.saturating_add(1);
    }
    debug_assert!(frames.is_empty());
    debug_assert!(out.len() <= MAX_PARSED_FUNCTIONS);
    Ok(out)
}

pub(super) fn extract_receiver_slice(tokens: &[super::scanner::Token], dot_idx: usize) -> &[super::scanner::Token] {
    let mut start = dot_idx;
    while start > 0 {
        let prev = &tokens[start.saturating_sub(1)];
        if prev.is_punct('.') || prev.as_ident().is_some() || matches!(prev.kind, super::scanner::TokenKind::ColonColon)
        {
            start = start.saturating_sub(1);
        } else {
            break;
        }
    }
    &tokens[start..dot_idx]
}

pub(super) fn extract_bound_identifiers(pat: &[super::scanner::Token]) -> Result<Vec<String>, ParserBoundExceeded> {
    let mut out = Vec::with_capacity(pat.len().min(MAX_BOUND_IDENTIFIERS));
    let mut is_after_type_colon = false;
    let mut brace_depth = 0_usize;
    for (idx, tok) in pat.iter().enumerate() {
        if tok.is_punct('{') {
            brace_depth = brace_depth.saturating_add(1);
            continue;
        }
        if tok.is_punct('}') {
            brace_depth = brace_depth.saturating_sub(1);
            continue;
        }
        if brace_depth == 0 && tok.is_punct(':') {
            is_after_type_colon = true;
        }
        if is_after_type_colon {
            continue;
        }
        let is_path_or_struct_prefix = pat
            .get(idx.saturating_add(1))
            .is_some_and(|next| next.is_punct('{') || matches!(next.kind, super::scanner::TokenKind::ColonColon));
        if let Some(ident) = tok.as_ident()
            && !matches!(ident, "mut" | "ref")
            && !is_path_or_struct_prefix
        {
            if out.len() >= MAX_BOUND_IDENTIFIERS {
                return Err(ParserBoundExceeded {
                    kind: "bound_identifiers",
                    line: tok.line,
                    max_items: MAX_BOUND_IDENTIFIERS,
                });
            }
            out.push(ident);
        }
    }
    debug_assert!(out.len() <= MAX_BOUND_IDENTIFIERS);
    debug_assert!(out.len() <= pat.len());
    Ok(out.into_iter().map(str::to_owned).collect())
}

pub(super) fn find_top_level_punct(tokens: &[super::scanner::Token], target: char) -> Option<usize> {
    let mut paren = 0_usize;
    let mut brace = 0_usize;
    let mut bracket = 0_usize;
    for (idx, tok) in tokens.iter().enumerate() {
        match tok.kind {
            super::scanner::TokenKind::Punct('(') => paren = paren.saturating_add(1),
            super::scanner::TokenKind::Punct(')') => paren = paren.saturating_sub(1),
            super::scanner::TokenKind::Punct('{') => brace = brace.saturating_add(1),
            super::scanner::TokenKind::Punct('}') => brace = brace.saturating_sub(1),
            super::scanner::TokenKind::Punct('[') => bracket = bracket.saturating_add(1),
            super::scanner::TokenKind::Punct(']') => bracket = bracket.saturating_sub(1),
            super::scanner::TokenKind::Punct(ch) if ch == target && paren == 0 && brace == 0 && bracket == 0 => {
                debug_assert!(idx < tokens.len());
                debug_assert_eq!(paren.saturating_add(brace).saturating_add(bracket), 0);
                return Some(idx);
            }
            _ => {}
        }
    }
    None
}

pub(super) fn split_top_level(
    tokens: &[super::scanner::Token],
    delimiter: char,
) -> Result<Vec<&[super::scanner::Token]>, ParserBoundExceeded> {
    let mut parts = Vec::with_capacity((tokens.len() >> 1).clamp(1, MAX_TOP_LEVEL_PARTS));
    let mut start = 0_usize;
    let mut paren = 0_usize;
    let mut brace = 0_usize;
    let mut bracket = 0_usize;
    for (idx, tok) in tokens.iter().enumerate() {
        match tok.kind {
            super::scanner::TokenKind::Punct('(') => paren = paren.saturating_add(1),
            super::scanner::TokenKind::Punct(')') => paren = paren.saturating_sub(1),
            super::scanner::TokenKind::Punct('{') => brace = brace.saturating_add(1),
            super::scanner::TokenKind::Punct('}') => brace = brace.saturating_sub(1),
            super::scanner::TokenKind::Punct('[') => bracket = bracket.saturating_add(1),
            super::scanner::TokenKind::Punct(']') => bracket = bracket.saturating_sub(1),
            super::scanner::TokenKind::Punct(ch) if ch == delimiter && paren == 0 && brace == 0 && bracket == 0 => {
                if parts.len() >= MAX_TOP_LEVEL_PARTS {
                    return Err(ParserBoundExceeded {
                        kind: "top_level_parts",
                        line: tok.line,
                        max_items: MAX_TOP_LEVEL_PARTS,
                    });
                }
                parts.push(&tokens[start..idx]);
                start = idx.saturating_add(1);
            }
            _ => {}
        }
    }
    if start < tokens.len() {
        if parts.len() >= MAX_TOP_LEVEL_PARTS {
            return Err(ParserBoundExceeded {
                kind: "top_level_parts",
                line: tokens[start].line,
                max_items: MAX_TOP_LEVEL_PARTS,
            });
        }
        parts.push(&tokens[start..]);
    }
    debug_assert!(parts.len() <= MAX_TOP_LEVEL_PARTS);
    debug_assert!(start <= tokens.len());
    Ok(parts)
}

pub(super) fn render_tokens(tokens: &[super::scanner::Token]) -> String {
    let mut rendered = String::new();
    for tok in tokens {
        match &tok.kind {
            super::scanner::TokenKind::Ident(ident) => rendered.push_str(ident),
            super::scanner::TokenKind::Literal => rendered.push_str("<lit>"),
            super::scanner::TokenKind::ColonColon => rendered.push_str("::"),
            super::scanner::TokenKind::Arrow => rendered.push_str("->"),
            super::scanner::TokenKind::FatArrow => rendered.push_str("=>"),
            super::scanner::TokenKind::Punct(ch) => rendered.push(*ch),
        }
    }
    rendered
}
