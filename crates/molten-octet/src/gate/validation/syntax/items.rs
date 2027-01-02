pub(super) fn attribute_derives_deserialize(attr_tokens: &[super::super::scanner::Token]) -> bool {
    let has_derive = attr_tokens.first().is_some_and(|tok| tok.is_ident("derive"));
    has_derive && attr_tokens.iter().any(|tok| tok.is_ident("Deserialize"))
}

pub(super) fn parse_impl_deserialize_target(tokens: &[super::super::scanner::Token], impl_idx: usize) -> Option<&str> {
    let mut cursor = impl_idx.saturating_add(1);
    let mut has_deserialize = false;
    while cursor < tokens.len() && !tokens[cursor].is_punct('{') {
        if tokens[cursor].is_ident("Deserialize") {
            has_deserialize = true;
        }
        if has_deserialize && tokens[cursor].is_ident("for") {
            return tokens.get(cursor.saturating_add(1)).and_then(super::super::scanner::Token::as_ident);
        }
        cursor = cursor.saturating_add(1);
    }
    None
}

pub(super) fn parse_impl_block(
    tokens: &[super::super::scanner::Token],
    impl_idx: usize,
) -> Option<(String, usize, usize)> {
    let mut cursor = impl_idx.saturating_add(1);
    let mut last_type_ident: Option<&str> = None;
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
            && !matches!(ident, "for" | "unsafe" | "const")
        {
            last_type_ident = Some(ident);
        }
        cursor = cursor.saturating_add(1);
    }
    while cursor < tokens.len() && !tokens[cursor].is_punct('{') {
        cursor = cursor.saturating_add(1);
    }
    let close_brace =
        super::super::scanner::find_matching_delim(tokens, cursor, super::super::scanner::DelimPair::BRACES)?;
    debug_assert!(cursor > impl_idx);
    debug_assert!(close_brace > cursor);
    Some((last_type_ident.map_or_else(|| "Impl".to_owned(), str::to_owned), cursor, close_brace))
}

pub(super) fn parse_fn_item<'a>(
    tokens: &'a [super::super::scanner::Token],
    fn_idx: usize,
    self_type: Option<&str>,
) -> Result<Option<(super::ParsedFunction<'a>, usize)>, super::ParserBoundExceeded> {
    let Some(fn_name) = tokens.get(fn_idx.saturating_add(1)).and_then(super::super::scanner::Token::as_ident) else {
        return Ok(None);
    };
    let mut cursor = fn_idx.saturating_add(2);
    while cursor < tokens.len() && !tokens[cursor].is_punct('(') {
        if tokens[cursor].is_punct(';') || tokens[cursor].is_punct('{') {
            return Ok(None);
        }
        cursor = cursor.saturating_add(1);
    }
    let Some(close_paren) =
        super::super::scanner::find_matching_delim(tokens, cursor, super::super::scanner::DelimPair::PARENS)
    else {
        return Ok(None);
    };
    let params = parse_params(&tokens[cursor.saturating_add(1)..close_paren])?;
    let mut body_cursor = close_paren.saturating_add(1);
    while body_cursor < tokens.len() && !tokens[body_cursor].is_punct('{') {
        if tokens[body_cursor].is_punct(';') {
            return Ok(None);
        }
        body_cursor = body_cursor.saturating_add(1);
    }
    let Some(close_brace) =
        super::super::scanner::find_matching_delim(tokens, body_cursor, super::super::scanner::DelimPair::BRACES)
    else {
        return Ok(None);
    };
    let symbol = match self_type {
        Some(ty) => format!("{ty}::{fn_name}"),
        None => fn_name.to_owned(),
    };
    debug_assert!(close_brace > body_cursor);
    debug_assert!(!symbol.is_empty());
    Ok(Some((
        super::ParsedFunction {
            symbol,
            enclosing_self_type: self_type.map(ToOwned::to_owned),
            params,
            body: &tokens[body_cursor.saturating_add(1)..close_brace],
        },
        close_brace.saturating_add(1),
    )))
}

fn parse_params(
    tokens: &[super::super::scanner::Token],
) -> Result<Vec<(String, &[super::super::scanner::Token])>, super::ParserBoundExceeded> {
    let segments = super::split_top_level(tokens, ',')?;
    let mut params = Vec::with_capacity(segments.len());
    for segment in segments {
        if let Some(param) = parse_param_segment(segment) {
            params.push(param);
        }
    }
    Ok(params)
}

fn parse_param_segment(segment: &[super::super::scanner::Token]) -> Option<(String, &[super::super::scanner::Token])> {
    if segment.is_empty() {
        return None;
    }
    if segment.iter().any(|tok| tok.is_ident("self")) && !segment.iter().any(|tok| tok.is_punct(':')) {
        return Some(("self".to_owned(), segment));
    }
    let colon_pos = segment.iter().position(|tok| tok.is_punct(':'))?;
    let name = segment[..colon_pos].iter().rev().find_map(super::super::scanner::Token::as_ident)?;
    Some((name.to_owned(), &segment[colon_pos.saturating_add(1)..]))
}
