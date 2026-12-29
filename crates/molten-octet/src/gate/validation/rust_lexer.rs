//! Lexical Rust tokenizer for structural source-gate rules inside `molten-octet`.
//!
//! Skips `//` line comments and nested `/* ... */` block comments, distinguishes string/raw-string/
//! char literals from lifetimes and code tokens, and preserves 1-based source line numbers.
// r[impl molten.trust.octet_ban_self_referential_pubkey_verify]

#[derive(Debug, Clone, PartialEq, Eq)]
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
            _ => None,
        }
    }
}

pub(super) const MAX_LEXED_TOKENS: usize = 1_048_576;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct LexerBoundExceeded {
    pub(super) line: u64,
    pub(super) limit: usize,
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
        let byte = bytes[index];
        if byte == b'\n' {
            line = line.saturating_add(1);
            index = index.saturating_add(1);
            continue;
        }
        if byte.is_ascii_whitespace() {
            index = index.saturating_add(1);
            continue;
        }
        if byte == b'/' && bytes.get(index + 1) == Some(&b'/') {
            index = skip_line_comment(bytes, index + 2);
            continue;
        }
        if byte == b'/' && bytes.get(index + 1) == Some(&b'*') {
            let (next_index, added_lines) = skip_block_comment(bytes, index + 2);
            index = next_index;
            line = line.saturating_add(added_lines);
            continue;
        }
        if !byte.is_ascii() {
            index = index.saturating_add(1);
            continue;
        }
        if tokens.len() >= MAX_LEXED_TOKENS {
            return Err(LexerBoundExceeded {
                line,
                limit: MAX_LEXED_TOKENS,
            });
        }
        if let Some((next_index, added_lines)) = try_consume_raw_string(bytes, index) {
            tokens.push(Token {
                kind: TokenKind::Literal,
                line,
            });
            index = next_index;
            line = line.saturating_add(added_lines);
            continue;
        }
        if byte == b'"' || (byte == b'b' && bytes.get(index + 1) == Some(&b'"')) {
            let start = if byte == b'b' { index + 2 } else { index + 1 };
            let (next_index, added_lines) = consume_quoted_string(bytes, start);
            tokens.push(Token {
                kind: TokenKind::Literal,
                line,
            });
            index = next_index;
            line = line.saturating_add(added_lines);
            continue;
        }
        if byte == b'\'' || (byte == b'b' && bytes.get(index + 1) == Some(&b'\'')) {
            let start = if byte == b'b' { index + 1 } else { index };
            if let Some(next_index) = try_consume_char_literal(bytes, start) {
                tokens.push(Token {
                    kind: TokenKind::Literal,
                    line,
                });
                index = next_index;
                continue;
            }
        }
        if is_ident_start(byte) {
            let start = index;
            index = index.saturating_add(1);
            while index < bytes.len() && is_ident_continue(bytes[index]) {
                index = index.saturating_add(1);
            }
            tokens.push(Token {
                kind: TokenKind::Ident(source[start..index].to_owned()),
                line,
            });
            continue;
        }
        if byte == b':' && bytes.get(index + 1) == Some(&b':') {
            tokens.push(Token {
                kind: TokenKind::ColonColon,
                line,
            });
            index = index.saturating_add(2);
            continue;
        }
        if byte == b'-' && bytes.get(index + 1) == Some(&b'>') {
            tokens.push(Token {
                kind: TokenKind::Arrow,
                line,
            });
            index = index.saturating_add(2);
            continue;
        }
        if byte == b'=' && bytes.get(index + 1) == Some(&b'>') {
            tokens.push(Token {
                kind: TokenKind::FatArrow,
                line,
            });
            index = index.saturating_add(2);
            continue;
        }
        if byte.is_ascii() {
            tokens.push(Token {
                kind: TokenKind::Punct(char::from(byte)),
                line,
            });
            index = index.saturating_add(1);
            continue;
        }
        index = index.saturating_add(1);
    }
    Ok(tokens)
}

/// Finds the matching closing delimiter (`}`, `)`, `]`) starting at `open_index`.
pub(super) fn find_matching_delim(tokens: &[Token], open_index: usize, open: char, close: char) -> Option<usize> {
    if !tokens.get(open_index).is_some_and(|tok| tok.is_punct(open)) {
        return None;
    }
    let mut depth = 0_usize;
    for (idx, tok) in tokens.iter().enumerate().skip(open_index) {
        if tok.is_punct(open) {
            depth = depth.saturating_add(1);
        } else if tok.is_punct(close) {
            depth = depth.saturating_sub(1);
            if depth == 0 {
                return Some(idx);
            }
        }
    }
    None
}

fn is_ident_start(byte: u8) -> bool {
    byte.is_ascii_alphabetic() || byte == b'_'
}

fn is_ident_continue(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || byte == b'_'
}

fn skip_line_comment(bytes: &[u8], mut index: usize) -> usize {
    while index < bytes.len() && bytes[index] != b'\n' {
        index = index.saturating_add(1);
    }
    index
}

fn skip_block_comment(bytes: &[u8], mut index: usize) -> (usize, u64) {
    let mut depth = 1_usize;
    let mut added_lines = 0_u64;
    while index < bytes.len() && depth > 0 {
        if bytes[index] == b'\n' {
            added_lines = added_lines.saturating_add(1);
            index = index.saturating_add(1);
            continue;
        }
        if bytes[index] == b'/' && bytes.get(index + 1) == Some(&b'*') {
            depth = depth.saturating_add(1);
            index = index.saturating_add(2);
            continue;
        }
        if bytes[index] == b'*' && bytes.get(index + 1) == Some(&b'/') {
            depth = depth.saturating_sub(1);
            index = index.saturating_add(2);
            continue;
        }
        index = index.saturating_add(1);
    }
    (index, added_lines)
}

fn try_consume_raw_string(bytes: &[u8], index: usize) -> Option<(usize, u64)> {
    let mut cursor = index;
    if bytes.get(cursor) == Some(&b'b') {
        cursor = cursor.saturating_add(1);
    }
    if bytes.get(cursor) != Some(&b'r') {
        return None;
    }
    cursor = cursor.saturating_add(1);
    let mut hashes = 0_usize;
    while bytes.get(cursor) == Some(&b'#') {
        hashes = hashes.saturating_add(1);
        cursor = cursor.saturating_add(1);
    }
    if bytes.get(cursor) != Some(&b'"') {
        return None;
    }
    cursor = cursor.saturating_add(1);
    let mut added_lines = 0_u64;
    while cursor < bytes.len() {
        if bytes[cursor] == b'\n' {
            added_lines = added_lines.saturating_add(1);
            cursor = cursor.saturating_add(1);
            continue;
        }
        if bytes[cursor] == b'"' {
            let mut matched = 0_usize;
            while matched < hashes && bytes.get(cursor + 1 + matched) == Some(&b'#') {
                matched = matched.saturating_add(1);
            }
            if matched == hashes {
                return Some((cursor + 1 + hashes, added_lines));
            }
        }
        cursor = cursor.saturating_add(1);
    }
    Some((bytes.len(), added_lines))
}

fn consume_quoted_string(bytes: &[u8], mut index: usize) -> (usize, u64) {
    let mut added_lines = 0_u64;
    while index < bytes.len() {
        let byte = bytes[index];
        if byte == b'\\' {
            if bytes.get(index + 1) == Some(&b'\n') {
                added_lines = added_lines.saturating_add(1);
            }
            index = index.saturating_add(2);
            continue;
        }
        if byte == b'\n' {
            added_lines = added_lines.saturating_add(1);
        }
        index = index.saturating_add(1);
        if byte == b'"' {
            break;
        }
    }
    (index, added_lines)
}

fn try_consume_char_literal(bytes: &[u8], index: usize) -> Option<usize> {
    if bytes.get(index) != Some(&b'\'') {
        return None;
    }
    if bytes.get(index + 1) == Some(&b'\\') {
        let mut cursor = index + 2;
        while cursor < bytes.len() && cursor <= index + 8 {
            if bytes[cursor] == b'\'' {
                return Some(cursor + 1);
            }
            if bytes[cursor] == b'\n' {
                return None;
            }
            cursor = cursor.saturating_add(1);
        }
        return None;
    }
    if bytes.get(index + 2) == Some(&b'\'') {
        return Some(index + 3);
    }
    None
}
