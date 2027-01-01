//! Pure validation and path-overlap checks for Mantle GC coordination and Flake-Replay records.

use super::*;

const BLAKE3_HEX_LEN: usize = 64;
const MAX_SAFE_STEM_LEN: usize = 128;

/// Validates a safe filename stem (no path separators, no leading dot, no `..`, ASCII
/// `[A-Za-z0-9._-]`).
pub fn validate_safe_stem(value: &str, field: &'static str) -> Result<(), MantleCoordError> {
    if value.is_empty() {
        return Err(MantleCoordError::InvalidSafeStem {
            field,
            value: alloc::string::String::from(value),
            detail: "must not be empty",
        });
    }
    if value.len() > MAX_SAFE_STEM_LEN {
        return Err(MantleCoordError::InvalidSafeStem {
            field,
            value: alloc::string::String::from(value),
            detail: "exceeds maximum safe stem length of 128 bytes",
        });
    }
    let has_invalid_dots = value.starts_with('.') || value.contains("..");
    let has_valid_chars = value.bytes().all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.'));
    if has_invalid_dots || !has_valid_chars {
        return Err(MantleCoordError::InvalidSafeStem {
            field,
            value: alloc::string::String::from(value),
            detail: "must contain only [A-Za-z0-9._-] without leading dot or path traversal",
        });
    }
    Ok(())
}

/// Validates a strict 64-character lowercase hex BLAKE3 digest.
pub fn validate_blake3_hex(value: &str, field: &'static str) -> Result<(), MantleCoordError> {
    if value.len() != BLAKE3_HEX_LEN {
        return Err(MantleCoordError::InvalidHexDigest {
            field,
            detail: "must be exactly 64 lowercase hex characters",
        });
    }
    if !value.bytes().all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte)) {
        return Err(MantleCoordError::InvalidHexDigest {
            field,
            detail: "must contain only lowercase hex digits 0-9a-f",
        });
    }
    Ok(())
}

/// Validates a Mantle/Nix store or system path: must be absolute, non-root, free of NUL/control
/// bytes, and free of `.` / `..` / empty segments.
pub fn validate_store_path(path: &str, field: &'static str) -> Result<(), MantleCoordError> {
    normalize_and_validate_store_path(path, field).map(|_| ())
}

/// Validates an iroh blob ticket: non-empty, starts with `blob` or `iroh://` followed by payload
/// bytes, and contains zero whitespace, NUL, or ASCII control characters.
pub fn validate_iroh_blob_ticket(ticket: &str) -> Result<(), MantleCoordError> {
    if ticket.is_empty() {
        return Err(MantleCoordError::InvalidIrohTicket {
            detail: "must not be empty",
        });
    }
    if ticket.bytes().any(|byte| byte == 0 || byte < 0x20 || byte == 0x7f) || ticket.chars().any(char::is_whitespace) {
        return Err(MantleCoordError::InvalidIrohTicket {
            detail: "must not contain whitespace, NUL, or control characters",
        });
    }
    let has_valid_prefix = (ticket.starts_with("blob") && ticket.len() > "blob".len())
        || (ticket.starts_with("iroh://") && ticket.len() > "iroh://".len());
    if !has_valid_prefix {
        return Err(MantleCoordError::InvalidIrohTicket {
            detail: "must start with `blob` or `iroh://` followed by ticket payload",
        });
    }
    Ok(())
}

pub(super) fn normalize_and_validate_store_path(
    path: &str,
    field: &'static str,
) -> Result<alloc::string::String, MantleCoordError> {
    if path.is_empty() {
        return Err(MantleCoordError::InvalidStorePath {
            field,
            path: alloc::string::String::from(path),
            detail: "must not be empty",
        });
    }
    if path.bytes().any(|byte| byte == 0 || byte < 0x20 || byte == 0x7f) {
        return Err(MantleCoordError::InvalidStorePath {
            field,
            path: alloc::string::String::from(path),
            detail: "must not contain NUL or control characters",
        });
    }
    if !path.starts_with('/') {
        return Err(MantleCoordError::InvalidStorePath {
            field,
            path: alloc::string::String::from(path),
            detail: "must be an absolute path starting with `/`",
        });
    }
    let trimmed = path.strip_suffix('/').unwrap_or(path);
    if trimmed.is_empty() {
        return Err(MantleCoordError::InvalidStorePath {
            field,
            path: alloc::string::String::from(path),
            detail: "filesystem root `/` is not a valid store path",
        });
    }
    for segment in trimmed[1..].split('/') {
        if segment.is_empty() {
            return Err(MantleCoordError::InvalidStorePath {
                field,
                path: alloc::string::String::from(path),
                detail: "must not contain empty `//` path segments",
            });
        }
        if segment == "." || segment == ".." {
            return Err(MantleCoordError::InvalidStorePath {
                field,
                path: alloc::string::String::from(path),
                detail: "must not contain `.` or `..` traversal components",
            });
        }
    }
    Ok(alloc::string::String::from(trimmed))
}

/// Returns `true` when two normalized absolute paths are equal or one is an ancestor of the other
/// on a `/` component boundary.
pub(super) fn store_paths_overlap(left: &str, right: &str) -> bool {
    if left == right {
        return true;
    }
    is_path_prefix(left, right) || is_path_prefix(right, left)
}

fn is_path_prefix(ancestor: &str, descendant: &str) -> bool {
    descendant.strip_prefix(ancestor).is_some_and(|rest| rest.starts_with('/'))
}

pub(super) fn require_non_empty_clean(value: &str, field: &'static str) -> Result<(), MantleCoordError> {
    if value.trim().is_empty() || value.bytes().any(|byte| byte == 0 || byte < 0x20 || byte == 0x7f) {
        Err(MantleCoordError::EmptyField(field))
    } else {
        Ok(())
    }
}
