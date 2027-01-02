//! Lexical Rust tokenizer for structural source-gate rules inside `molten-octet`.
//!
//! Skips `//` line comments and nested `/* ... */` block comments, distinguishes string/raw-string/
//! char literals from lifetimes and code tokens, and preserves 1-based source line numbers.
// r[impl molten.trust.octet_ban_self_referential_pubkey_verify]

mod trivia;

#[derive(Debug, Clone, PartialEq, Eq)]
#[octet::sealed_enum]
pub(super) enum TokenKind {
    Ident(String),
    Literal,
    ColonColon,
    Arrow,
    FatArrow,
    Punct(char),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Token {
    pub(super) kind: TokenKind,
    pub(super) line: u64,
}

impl Token {
    pub(super) fn is_ident(&self, expected: &str) -> bool {
        matches!(&self.kind, TokenKind::Ident(name) if name == expected)
    }

    pub(super) fn is_punct(&self, expected: char) -> bool {
        matches!(self.kind, TokenKind::Punct(ch) if ch == expected)
    }

    pub(super) fn as_ident(&self) -> Option<&str> {
        match &self.kind {
            TokenKind::Ident(name) => Some(name.as_str()),
            TokenKind::Literal
            | TokenKind::ColonColon
            | TokenKind::Arrow
            | TokenKind::FatArrow
            | TokenKind::Punct(_) => None,
        }
    }
}

pub(super) const MAX_LEXED_TOKENS: usize = 1_048_576;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct LexerBoundExceeded {
    pub(super) line: u64,
    pub(super) max_tokens: usize,
}

/// Tokenizes Rust source text into a bounded stream of code tokens with 1-based line numbers.
///
/// Fails closed with [`LexerBoundExceeded`] if the input contains more than [`MAX_LEXED_TOKENS`]
/// code tokens so oversized files can never silently bypass scanning.
pub(super) fn tokenize_rust(source: &str) -> Result<Vec<Token>, LexerBoundExceeded> {
    let bytes = source.as_bytes();
    let mut index = 0_usize;
    let mut line = 1_u64;
    let mut tokens = Vec::with_capacity((bytes.len() >> 2).min(MAX_LEXED_TOKENS));

    while index < bytes.len() {
        let (next_index, added_lines, is_skipped) = trivia::skip_ws_or_comment(bytes, index);
        if is_skipped {
            index = next_index;
            line = line.saturating_add(added_lines);
            continue;
        }
        if !bytes[index].is_ascii() {
            index = index.saturating_add(1);
            continue;
        }
        if tokens.len() >= MAX_LEXED_TOKENS {
            return Err(LexerBoundExceeded {
                line,
                max_tokens: MAX_LEXED_TOKENS,
            });
        }
        let (kind, next_index, added_lines) = consume_next_token(source, bytes, index);
        tokens.push(Token { kind, line });
        index = next_index;
        line = line.saturating_add(added_lines);
    }
    debug_assert!(index >= bytes.len());
    debug_assert!(tokens.len() <= MAX_LEXED_TOKENS);
    Ok(tokens)
}

fn consume_next_token(source: &str, bytes: &[u8], index: usize) -> (TokenKind, usize, u64) {
    debug_assert!(index < bytes.len());
    debug_assert_eq!(source.len(), bytes.len());
    if let Some((next_index, added_lines)) = trivia::try_consume_literal(bytes, index) {
        return (TokenKind::Literal, next_index, added_lines);
    }
    let byte = bytes[index];
    if trivia::is_ident_start(byte) {
        let mut cursor = index.saturating_add(1);
        while cursor < bytes.len() && trivia::is_ident_continue(bytes[cursor]) {
            cursor = cursor.saturating_add(1);
        }
        return (TokenKind::Ident(source[index..cursor].to_owned()), cursor, 0);
    }
    let next = bytes.get(index.saturating_add(1));
    match (byte, next) {
        (b':', Some(b':')) => (TokenKind::ColonColon, index.saturating_add(2), 0),
        (b'-', Some(b'>')) => (TokenKind::Arrow, index.saturating_add(2), 0),
        (b'=', Some(b'>')) => (TokenKind::FatArrow, index.saturating_add(2), 0),
        _ => (TokenKind::Punct(char::from(byte)), index.saturating_add(1), 0),
    }
}

#[derive(Clone, Copy)]
pub(super) struct DelimPair {
    pub(super) open: char,
    pub(super) close: char,
}

impl DelimPair {
    pub(super) const BRACES: Self = Self { open: '{', close: '}' };
    pub(super) const BRACKETS: Self = Self { open: '[', close: ']' };
    pub(super) const PARENS: Self = Self { open: '(', close: ')' };
}

/// Finds the matching closing delimiter (`}`, `)`, `]`) starting at `open_index`.
pub(super) fn find_matching_delim(tokens: &[Token], open_index: usize, pair: DelimPair) -> Option<usize> {
    if !tokens.get(open_index).is_some_and(|tok| tok.is_punct(pair.open)) {
        return None;
    }
    let mut depth = 0_usize;
    for (idx, tok) in tokens.iter().enumerate().skip(open_index) {
        if tok.is_punct(pair.open) {
            depth = depth.saturating_add(1);
        } else if tok.is_punct(pair.close) {
            depth = depth.saturating_sub(1);
            if depth == 0 {
                return Some(idx);
            }
        }
    }
    None
}
