//! Strict relative-path, repository/ref/generic identifier, and Git OID validators.

use alloc::string::ToString;

/// Strictly validates a relative VCS tree path.
///
/// Rejects empty paths, leading/trailing `/`, `//`, `\`, NUL/control bytes, `.` or `..` segments,
/// and paths exceeding [`super::MAX_PATH_BYTES`].
pub fn validate_relative_path(path: &str) -> Result<(), super::ModelError> {
    if path.is_empty() {
        return Err(super::ModelError::InvalidPath {
            path: path.to_string(),
            reason: "path must not be empty".to_string(),
        });
    }
    if path.len() > super::MAX_PATH_BYTES {
        return Err(super::ModelError::InvalidPath {
            path: path.to_string(),
            reason: alloc::format!("path exceeds {} bytes", super::MAX_PATH_BYTES),
        });
    }
    if path.starts_with('/') {
        return Err(super::ModelError::InvalidPath {
            path: path.to_string(),
            reason: "leading slash is forbidden".to_string(),
        });
    }
    if path.ends_with('/') {
        return Err(super::ModelError::InvalidPath {
            path: path.to_string(),
            reason: "trailing slash is forbidden".to_string(),
        });
    }
    if path.contains("//") {
        return Err(super::ModelError::InvalidPath {
            path: path.to_string(),
            reason: "empty path segment `//` is forbidden".to_string(),
        });
    }
    if path.bytes().any(|b| b == 0 || b == b'\\' || b < 0x20 || b == 0x7f) {
        return Err(super::ModelError::InvalidPath {
            path: path.to_string(),
            reason: "NUL, backslash, and control characters are forbidden".to_string(),
        });
    }
    for segment in path.split('/') {
        if segment.is_empty() || segment == "." || segment == ".." {
            return Err(super::ModelError::InvalidPath {
                path: path.to_string(),
                reason: "`.` and `..` path segments are forbidden".to_string(),
            });
        }
    }
    debug_assert!(!path.is_empty() && path.len() <= super::MAX_PATH_BYTES);
    debug_assert!(!path.starts_with('/') && !path.ends_with('/'));
    Ok(())
}

/// Domain label describing the identifier kind being validated.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct IdentifierKind<'a>(pub &'a str);

/// Validates a repository name (e.g. `OnixResearch/aspen` or `aspen`).
pub fn validate_repo_name(repo: &str) -> Result<(), super::ModelError> {
    validate_hierarchical_identifier(IdentifierKind("repo"), repo)
}

/// Validates a VCS reference name (must begin with `refs/`).
pub fn validate_ref_name(ref_name: &str) -> Result<(), super::ModelError> {
    if !ref_name.starts_with("refs/") || ref_name.contains("@{") {
        return Err(super::ModelError::InvalidIdentifier {
            kind: "ref_name".to_string(),
            value: ref_name.to_string(),
        });
    }
    validate_hierarchical_identifier(IdentifierKind("ref_name"), ref_name)
}

/// Validates a generic single or scoped identifier (workspace id, agent id, actor id, cob type/id).
pub fn validate_identifier(kind: IdentifierKind<'_>, value: &str) -> Result<(), super::ModelError> {
    let has_invalid_length = value.is_empty() || value.len() > super::MAX_IDENTIFIER_BYTES;
    let has_invalid_chars = value.contains("..")
        || !value.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-' | b':' | b'/'));
    if has_invalid_length || has_invalid_chars {
        return Err(super::ModelError::InvalidIdentifier {
            kind: kind.0.to_string(),
            value: value.to_string(),
        });
    }
    if value.starts_with('/') || value.ends_with('/') || value.contains("//") {
        return Err(super::ModelError::InvalidIdentifier {
            kind: kind.0.to_string(),
            value: value.to_string(),
        });
    }
    Ok(())
}

fn validate_hierarchical_identifier(kind: IdentifierKind<'_>, value: &str) -> Result<(), super::ModelError> {
    let has_invalid_length = value.is_empty() || value.len() > super::MAX_IDENTIFIER_BYTES;
    let has_invalid_slashes = value.starts_with('/') || value.ends_with('/') || value.contains("//");
    if has_invalid_length || has_invalid_slashes {
        return Err(super::ModelError::InvalidIdentifier {
            kind: kind.0.to_string(),
            value: value.to_string(),
        });
    }
    for segment in value.split('/') {
        let has_invalid_prefix = segment.is_empty() || segment.starts_with('.');
        let has_valid_chars =
            segment.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-' | b'+'));
        if has_invalid_prefix || !has_valid_chars {
            return Err(super::ModelError::InvalidIdentifier {
                kind: kind.0.to_string(),
                value: value.to_string(),
            });
        }
    }
    debug_assert!(!value.is_empty() && value.len() <= super::MAX_IDENTIFIER_BYTES);
    debug_assert!(!value.starts_with('/') && !value.ends_with('/'));
    Ok(())
}

/// Validates a lowercase hexadecimal Git object ID (40-hex SHA-1 or 64-hex SHA-256).
pub fn validate_git_oid(oid: &str) -> Result<(), super::ModelError> {
    if (oid.len() != 40 && oid.len() != 64) || !oid.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')) {
        return Err(super::ModelError::InvalidGitOid { value: oid.to_string() });
    }
    Ok(())
}
