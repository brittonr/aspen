//! Whitespace, comment, and string/char literal consumers for the lexical Rust tokenizer.

pub(super) fn skip_ws_or_comment(bytes: &[u8], index: usize) -> (usize, u64, bool) {
    let byte = bytes[index];
    if byte == b'\n' {
        return (index.saturating_add(1), 1, true);
    }
    if byte.is_ascii_whitespace() {
        return (index.saturating_add(1), 0, true);
    }
    if byte == b'/' && bytes.get(index.saturating_add(1)) == Some(&b'/') {
        return (skip_line_comment(bytes, index.saturating_add(2)), 0, true);
    }
    if byte == b'/' && bytes.get(index.saturating_add(1)) == Some(&b'*') {
        let (next_index, added_lines) = skip_block_comment(bytes, index.saturating_add(2));
        return (next_index, added_lines, true);
    }
    (index, 0, false)
}

pub(super) fn try_consume_literal(bytes: &[u8], index: usize) -> Option<(usize, u64)> {
    debug_assert!(index < bytes.len());
    if let Some(res) = try_consume_raw_string(bytes, index) {
        debug_assert!(res.0 > index);
        return Some(res);
    }
    let byte = bytes[index];
    if byte == b'"' || (byte == b'b' && bytes.get(index.saturating_add(1)) == Some(&b'"')) {
        let start = if byte == b'b' {
            index.saturating_add(2)
        } else {
            index.saturating_add(1)
        };
        return Some(consume_quoted_string(bytes, start));
    }
    if byte == b'\'' || (byte == b'b' && bytes.get(index.saturating_add(1)) == Some(&b'\'')) {
        let start = if byte == b'b' { index.saturating_add(1) } else { index };
        if let Some(next_index) = try_consume_char_literal(bytes, start) {
            return Some((next_index, 0));
        }
    }
    None
}

pub(super) fn is_ident_start(byte: u8) -> bool {
    byte.is_ascii_alphabetic() || byte == b'_'
}

pub(super) fn is_ident_continue(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || byte == b'_'
}

fn skip_line_comment(bytes: &[u8], mut index: usize) -> usize {
    while index < bytes.len() && bytes[index] != b'\n' {
        index = index.saturating_add(1);
    }
    index
}

fn skip_block_comment(bytes: &[u8], mut index: usize) -> (usize, u64) {
    let start_index = index;
    let mut depth = 1_usize;
    let mut added_lines = 0_u64;
    while index < bytes.len() && depth > 0 {
        if bytes[index] == b'\n' {
            added_lines = added_lines.saturating_add(1);
            index = index.saturating_add(1);
            continue;
        }
        if bytes[index] == b'/' && bytes.get(index.saturating_add(1)) == Some(&b'*') {
            depth = depth.saturating_add(1);
            index = index.saturating_add(2);
            continue;
        }
        if bytes[index] == b'*' && bytes.get(index.saturating_add(1)) == Some(&b'/') {
            depth = depth.saturating_sub(1);
            index = index.saturating_add(2);
            continue;
        }
        index = index.saturating_add(1);
    }
    debug_assert!(index >= start_index);
    debug_assert!(index <= bytes.len());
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
            while matched < hashes && bytes.get(cursor.saturating_add(1).saturating_add(matched)) == Some(&b'#') {
                matched = matched.saturating_add(1);
            }
            if matched == hashes {
                let end = cursor.saturating_add(1).saturating_add(hashes);
                debug_assert!(end > index);
                debug_assert!(end <= bytes.len());
                return Some((end, added_lines));
            }
        }
        cursor = cursor.saturating_add(1);
    }
    Some((bytes.len(), added_lines))
}

fn consume_quoted_string(bytes: &[u8], mut index: usize) -> (usize, u64) {
    let start_index = index;
    let mut added_lines = 0_u64;
    while index < bytes.len() {
        let byte = bytes[index];
        if byte == b'\\' {
            if bytes.get(index.saturating_add(1)) == Some(&b'\n') {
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
    debug_assert!(index >= start_index);
    debug_assert!(index <= bytes.len().saturating_add(1));
    (index, added_lines)
}

fn try_consume_char_literal(bytes: &[u8], index: usize) -> Option<usize> {
    if bytes.get(index) != Some(&b'\'') {
        return None;
    }
    if bytes.get(index.saturating_add(1)) == Some(&b'\\') {
        let mut cursor = index.saturating_add(2);
        while cursor < bytes.len() && cursor <= index.saturating_add(8) {
            if bytes[cursor] == b'\'' {
                debug_assert!(cursor > index);
                debug_assert!(cursor < bytes.len());
                return Some(cursor.saturating_add(1));
            }
            if bytes[cursor] == b'\n' {
                return None;
            }
            cursor = cursor.saturating_add(1);
        }
        return None;
    }
    if bytes.get(index.saturating_add(2)) == Some(&b'\'') {
        return Some(index.saturating_add(3));
    }
    None
}
