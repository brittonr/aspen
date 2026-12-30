//! Structural Rust item & statement parser helpers for `molten-octet` static source rules.
// r[impl molten.trust.octet_ban_self_referential_pubkey_verify]

pub(super) struct ParsedFunction<'a> {
    pub(super) symbol: String,
    pub(super) enclosing_self_type: Option<String>,
    pub(super) params: Vec<(String, &'a [super::rust_lexer::Token])>,
    pub(super) body: &'a [super::rust_lexer::Token],
}

pub(super) fn collect_deserializable_types(tokens: &[super::rust_lexer::Token]) -> std::collections::BTreeSet<String> {
    let mut types = std::collections::BTreeSet::new();
    let mut idx = 0_usize;
    let mut is_deserialize_pending = false;

    while idx < tokens.len() {
        if tokens[idx].is_punct('#')
            && tokens.get(idx + 1).is_some_and(|tok| tok.is_punct('['))
            && let Some(close) = super::rust_lexer::find_matching_delim(tokens, idx + 1, '[', ']')
        {
            if attribute_derives_deserialize(&tokens[idx + 2..close]) {
                is_deserialize_pending = true;
            }
            idx = close.saturating_add(1);
            continue;
        }
        if tokens[idx].is_ident("struct") || tokens[idx].is_ident("enum") {
            if is_deserialize_pending
                && let Some(name) = tokens.get(idx + 1).and_then(super::rust_lexer::Token::as_ident)
            {
                types.insert(name.to_owned());
            }
            is_deserialize_pending = false;
        } else if tokens[idx].is_ident("fn") || tokens[idx].is_ident("impl") || tokens[idx].is_ident("mod") {
            is_deserialize_pending = false;
        }
        if tokens[idx].is_ident("impl")
            && let Some(for_ty) = parse_impl_deserialize_target(tokens, idx)
        {
            types.insert(for_ty);
        }
        idx = idx.saturating_add(1);
    }
    types
}

pub(super) const MAX_PARSED_FUNCTIONS: usize = 8_192;
pub(super) const MAX_BOUND_IDENTIFIERS: usize = 256;
pub(super) const MAX_TOP_LEVEL_PARTS: usize = 4_096;
pub(super) const MAX_IMPL_NESTING_DEPTH: usize = 64;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct ParserBoundExceeded {
    pub(super) kind: &'static str,
    pub(super) line: u64,
    pub(super) limit: usize,
}

struct FunctionScanFrame<'a> {
    tokens: &'a [super::rust_lexer::Token],
    self_type: Option<String>,
    idx: usize,
}

pub(super) fn collect_functions<'a>(
    tokens: &'a [super::rust_lexer::Token],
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
            && let Some((target_type, open_brace, close_brace)) = parse_impl_block(slice, idx)
        {
            frame.idx = close_brace.saturating_add(1);
            if frames.len() >= MAX_IMPL_NESTING_DEPTH {
                return Err(ParserBoundExceeded {
                    kind: "impl_nesting_depth",
                    line: slice[idx].line,
                    limit: MAX_IMPL_NESTING_DEPTH,
                });
            }
            frames.push(FunctionScanFrame {
                tokens: &slice[open_brace + 1..close_brace],
                self_type: Some(target_type),
                idx: 0,
            });
            continue;
        }
        if slice[idx].is_ident("fn")
            && let Some((parsed, next_idx)) = parse_fn_item(slice, idx, frame.self_type.as_deref())?
        {
            if out.len() >= MAX_PARSED_FUNCTIONS {
                return Err(ParserBoundExceeded {
                    kind: "parsed_functions",
                    line: slice[idx].line,
                    limit: MAX_PARSED_FUNCTIONS,
                });
            }
            out.push(parsed);
            frame.idx = next_idx;
            continue;
        }
        frame.idx = idx.saturating_add(1);
    }
    Ok(out)
}

pub(super) fn extract_receiver_slice(
    tokens: &[super::rust_lexer::Token],
    dot_idx: usize,
) -> &[super::rust_lexer::Token] {
    let mut start = dot_idx;
    while start > 0 {
        let prev = &tokens[start - 1];
        if prev.is_punct('.')
            || prev.as_ident().is_some()
            || matches!(prev.kind, super::rust_lexer::TokenKind::ColonColon)
        {
            start = start.saturating_sub(1);
        } else {
            break;
        }
    }
    &tokens[start..dot_idx]
}

pub(super) fn extract_bound_identifiers(pat: &[super::rust_lexer::Token]) -> Result<Vec<String>, ParserBoundExceeded> {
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
        if let Some(ident) = tok.as_ident()
            && ident != "mut"
            && ident != "ref"
            && !pat
                .get(idx + 1)
                .is_some_and(|next| next.is_punct('{') || matches!(next.kind, super::rust_lexer::TokenKind::ColonColon))
        {
            if out.len() >= MAX_BOUND_IDENTIFIERS {
                return Err(ParserBoundExceeded {
                    kind: "bound_identifiers",
                    line: tok.line,
                    limit: MAX_BOUND_IDENTIFIERS,
                });
            }
            out.push(ident.to_owned());
        }
    }
    Ok(out)
}

pub(super) fn find_top_level_punct(tokens: &[super::rust_lexer::Token], target: char) -> Option<usize> {
    let mut paren = 0_usize;
    let mut brace = 0_usize;
    let mut bracket = 0_usize;
    for (idx, tok) in tokens.iter().enumerate() {
        match tok.kind {
            super::rust_lexer::TokenKind::Punct('(') => paren = paren.saturating_add(1),
            super::rust_lexer::TokenKind::Punct(')') => paren = paren.saturating_sub(1),
            super::rust_lexer::TokenKind::Punct('{') => brace = brace.saturating_add(1),
            super::rust_lexer::TokenKind::Punct('}') => brace = brace.saturating_sub(1),
            super::rust_lexer::TokenKind::Punct('[') => bracket = bracket.saturating_add(1),
            super::rust_lexer::TokenKind::Punct(']') => bracket = bracket.saturating_sub(1),
            super::rust_lexer::TokenKind::Punct(ch) if ch == target && paren == 0 && brace == 0 && bracket == 0 => {
                return Some(idx);
            }
            _ => {}
        }
    }
    None
}

pub(super) fn split_top_level(
    tokens: &[super::rust_lexer::Token],
    delimiter: char,
) -> Result<Vec<&[super::rust_lexer::Token]>, ParserBoundExceeded> {
    let mut parts = Vec::with_capacity((tokens.len() >> 1).clamp(1, MAX_TOP_LEVEL_PARTS));
    let mut start = 0_usize;
    let mut paren = 0_usize;
    let mut brace = 0_usize;
    let mut bracket = 0_usize;
    for (idx, tok) in tokens.iter().enumerate() {
        match tok.kind {
            super::rust_lexer::TokenKind::Punct('(') => paren = paren.saturating_add(1),
            super::rust_lexer::TokenKind::Punct(')') => paren = paren.saturating_sub(1),
            super::rust_lexer::TokenKind::Punct('{') => brace = brace.saturating_add(1),
            super::rust_lexer::TokenKind::Punct('}') => brace = brace.saturating_sub(1),
            super::rust_lexer::TokenKind::Punct('[') => bracket = bracket.saturating_add(1),
            super::rust_lexer::TokenKind::Punct(']') => bracket = bracket.saturating_sub(1),
            super::rust_lexer::TokenKind::Punct(ch) if ch == delimiter && paren == 0 && brace == 0 && bracket == 0 => {
                if parts.len() >= MAX_TOP_LEVEL_PARTS {
                    return Err(ParserBoundExceeded {
                        kind: "top_level_parts",
                        line: tok.line,
                        limit: MAX_TOP_LEVEL_PARTS,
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
                limit: MAX_TOP_LEVEL_PARTS,
            });
        }
        parts.push(&tokens[start..]);
    }
    Ok(parts)
}

pub(super) fn render_tokens(tokens: &[super::rust_lexer::Token]) -> String {
    let mut rendered = String::new();
    for tok in tokens {
        match &tok.kind {
            super::rust_lexer::TokenKind::Ident(ident) => rendered.push_str(ident),
            super::rust_lexer::TokenKind::Literal => rendered.push_str("<lit>"),
            super::rust_lexer::TokenKind::ColonColon => rendered.push_str("::"),
            super::rust_lexer::TokenKind::Arrow => rendered.push_str("->"),
            super::rust_lexer::TokenKind::FatArrow => rendered.push_str("=>"),
            super::rust_lexer::TokenKind::Punct(ch) => rendered.push(*ch),
        }
    }
    rendered
}

fn attribute_derives_deserialize(attr_tokens: &[super::rust_lexer::Token]) -> bool {
    let has_derive = attr_tokens.first().is_some_and(|tok| tok.is_ident("derive"));
    has_derive && attr_tokens.iter().any(|tok| tok.is_ident("Deserialize"))
}

fn parse_impl_deserialize_target(tokens: &[super::rust_lexer::Token], impl_idx: usize) -> Option<String> {
    let mut cursor = impl_idx.saturating_add(1);
    let mut has_deserialize = false;
    while cursor < tokens.len() && !tokens[cursor].is_punct('{') {
        if tokens[cursor].is_ident("Deserialize") {
            has_deserialize = true;
        }
        if has_deserialize && tokens[cursor].is_ident("for") {
            return tokens.get(cursor + 1).and_then(super::rust_lexer::Token::as_ident).map(ToOwned::to_owned);
        }
        cursor = cursor.saturating_add(1);
    }
    None
}

fn parse_impl_block(tokens: &[super::rust_lexer::Token], impl_idx: usize) -> Option<(String, usize, usize)> {
    let mut cursor = impl_idx.saturating_add(1);
    let mut last_type_ident: Option<String> = None;
    let mut angle_depth = 0_usize;
    while cursor < tokens.len() && !tokens[cursor].is_punct('{') {
        let token = &tokens[cursor];
        if token.is_punct('<') {
            angle_depth = angle_depth.saturating_add(1);
            cursor = cursor.saturating_add(1);
            continue;
        }
        if token.is_punct('>') {
            angle_depth = angle_depth.saturating_sub(1);
            cursor = cursor.saturating_add(1);
            continue;
        }
        if angle_depth == 0 && token.is_ident("where") {
            break;
        }
        if angle_depth == 0
            && let Some(ident) = token.as_ident()
            && ident != "for"
            && ident != "unsafe"
            && ident != "const"
        {
            last_type_ident = Some(ident.to_owned());
        }
        cursor = cursor.saturating_add(1);
    }
    while cursor < tokens.len() && !tokens[cursor].is_punct('{') {
        cursor = cursor.saturating_add(1);
    }
    let close_brace = super::rust_lexer::find_matching_delim(tokens, cursor, '{', '}')?;
    Some((last_type_ident.unwrap_or_else(|| "Impl".to_owned()), cursor, close_brace))
}

fn parse_fn_item<'a>(
    tokens: &'a [super::rust_lexer::Token],
    fn_idx: usize,
    self_type: Option<&str>,
) -> Result<Option<(ParsedFunction<'a>, usize)>, ParserBoundExceeded> {
    let Some(fn_name) = tokens.get(fn_idx + 1).and_then(super::rust_lexer::Token::as_ident) else {
        return Ok(None);
    };
    let mut cursor = fn_idx.saturating_add(2);
    while cursor < tokens.len() && !tokens[cursor].is_punct('(') {
        if tokens[cursor].is_punct(';') || tokens[cursor].is_punct('{') {
            return Ok(None);
        }
        cursor = cursor.saturating_add(1);
    }
    let Some(close_paren) = super::rust_lexer::find_matching_delim(tokens, cursor, '(', ')') else {
        return Ok(None);
    };
    let params = parse_params(&tokens[cursor + 1..close_paren])?;
    let mut body_cursor = close_paren.saturating_add(1);
    while body_cursor < tokens.len() && !tokens[body_cursor].is_punct('{') {
        if tokens[body_cursor].is_punct(';') {
            return Ok(None);
        }
        body_cursor = body_cursor.saturating_add(1);
    }
    let Some(close_brace) = super::rust_lexer::find_matching_delim(tokens, body_cursor, '{', '}') else {
        return Ok(None);
    };
    let symbol = match self_type {
        Some(ty) => format!("{ty}::{fn_name}"),
        None => fn_name.to_owned(),
    };
    Ok(Some((
        ParsedFunction {
            symbol,
            enclosing_self_type: self_type.map(ToOwned::to_owned),
            params,
            body: &tokens[body_cursor + 1..close_brace],
        },
        close_brace.saturating_add(1),
    )))
}

fn parse_params(
    tokens: &[super::rust_lexer::Token],
) -> Result<Vec<(String, &[super::rust_lexer::Token])>, ParserBoundExceeded> {
    let segments = split_top_level(tokens, ',')?;
    let mut params = Vec::with_capacity(segments.len());
    for segment in segments {
        if segment.is_empty() {
            continue;
        }
        if segment.iter().any(|tok| tok.is_ident("self")) && !segment.iter().any(|tok| tok.is_punct(':')) {
            params.push(("self".to_owned(), segment));
            continue;
        }
        if let Some(colon_pos) = segment.iter().position(|tok| tok.is_punct(':'))
            && let Some(name) = segment[..colon_pos].iter().rev().find_map(super::rust_lexer::Token::as_ident)
        {
            params.push((name.to_owned(), &segment[colon_pos + 1..]));
        }
    }
    Ok(params)
}
