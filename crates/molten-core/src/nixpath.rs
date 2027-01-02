//! Narrow-waist canonical immutable store path validation for Molten.
//!
//! Admits canonical paths strictly inside `/mantle/store/` or `/nix/store/`, failing closed on
//! traversal (`..`), `.` segments, NUL/control bytes, relative paths, trailing slashes, empty
//! segments, and non-store prefixes.

/// Canonical immutable Mantle store root directory (no trailing slash).
mod roots {
    pub const MANTLE_STORE_ROOT: &str = "/mantle/store";
    /// Canonical immutable Nix store root directory (no trailing slash).
    pub const NIX_STORE_ROOT: &str = "/nix/store";
    /// Canonical immutable Mantle store prefix (with trailing slash).
    pub const MANTLE_STORE_PREFIX: &str = "/mantle/store/";
    /// Canonical immutable Nix store prefix (with trailing slash).
    pub const NIX_STORE_PREFIX: &str = "/nix/store/";
    /// Admitted canonical immutable store root directories (Mantle first).
    pub const CANONICAL_STORE_ROOTS: [&str; 2] = [MANTLE_STORE_ROOT, NIX_STORE_ROOT];
    /// Admitted canonical immutable store prefixes (Mantle first).
    pub const CANONICAL_STORE_PREFIXES: [&str; 2] = [MANTLE_STORE_PREFIX, NIX_STORE_PREFIX];
    /// Maximum permitted byte length of the top-level store entry segment.
    pub const MAX_STORE_ENTRY_BYTES: usize = 256;
}
/// Returns `true` if `raw` contains a NUL byte or any ASCII control character (`0x00..=0x1f`,
/// `0x7f`).
#[must_use]
pub fn has_control_or_nul(raw: &str) -> bool {
    raw.bytes().any(|byte| byte < 0x20 || byte == 0x7f)
}

/// Returns `true` if `raw` begins with `/mantle/store/` or `/nix/store/`.
#[must_use]
pub fn has_canonical_store_prefix(raw: &str) -> bool {
    CANONICAL_STORE_PREFIXES.iter().any(|prefix| raw.starts_with(prefix))
}

/// Validates that `path` is a canonical absolute path strictly inside `/mantle/store/` or
/// `/nix/store/`, returning the relative tail under the matched store root.
///
/// # Errors
/// Returns a static diagnostic string describing why `path` was rejected.
pub fn validate_canonical_store_subpath(path: &str) -> core::result::Result<&str, &'static str> {
    if path.is_empty() {
        return Err("path must not be empty");
    }
    if has_control_or_nul(path) {
        return Err("path must not contain NUL or control bytes");
    }
    if !path.starts_with('/') {
        return Err("path must be absolute");
    }
    if path.ends_with('/') {
        return Err("path must not end with a trailing slash");
    }
    for segment in path.split('/').skip(1) {
        if segment.is_empty() {
            return Err("path must not contain empty segments");
        }
        if segment == "." || segment == ".." {
            return Err("path must not contain traversal segments");
        }
    }

    let tail = CANONICAL_STORE_PREFIXES
        .iter()
        .find_map(|prefix| path.strip_prefix(prefix))
        .ok_or("path must reside inside /mantle/store or /nix/store")?;
    let entry = tail.split('/').next().unwrap_or("");
    if entry.is_empty() {
        return Err("path must name a store entry");
    }
    if entry.len() > MAX_STORE_ENTRY_BYTES {
        return Err("store entry exceeds maximum byte length");
    }
    if entry.bytes().any(|byte| byte.is_ascii_whitespace()) {
        return Err("store entry must not contain whitespace");
    }
    debug_assert!(!entry.is_empty() && entry.len() <= MAX_STORE_ENTRY_BYTES);
    debug_assert!(has_canonical_store_prefix(path));
    Ok(tail)
}

/// Strips `/mantle/store/` or `/nix/store/` after full canonical validation, returning `None` for
/// any invalid or non-store path.
#[must_use]
pub fn strip_canonical_store_prefix(path: &str) -> Option<&str> {
    validate_canonical_store_subpath(path).ok()
}

/// Returns `true` iff `path` is a canonical entry or subpath inside `/mantle/store/` or
/// `/nix/store/`.
#[must_use]
pub fn is_canonical_store_subpath(path: &str) -> bool {
    validate_canonical_store_subpath(path).is_ok()
}

/// Returns `true` iff `path` names a single top-level canonical store entry directly under
/// `/mantle/store/<entry>` or `/nix/store/<entry>` (no nested path components).
#[must_use]
pub fn is_canonical_store_root_entry(path: &str) -> bool {
    strip_canonical_store_prefix(path).is_some_and(|tail| !tail.contains('/'))
}

/// Returns `true` if `path` (after logical lexical normalization of `.`, `..`, and repeated
/// slashes) equals `/mantle/store` or `/nix/store` or resides anywhere inside either immutable
/// store root.
#[must_use]
pub fn is_immutable_store_path(path: &str) -> bool {
    if !path.starts_with('/') {
        return false;
    }
    let mut first: Option<&str> = None;
    let mut second: Option<&str> = None;
    let mut depth: usize = 0;
    for segment in path.split('/') {
        match segment {
            "" | "." => {}
            ".." => {
                if depth == 2 {
                    second = None;
                } else if depth == 1 {
                    first = None;
                }
                depth = depth.saturating_sub(1);
            }
            normal => {
                if depth == 0 {
                    first = Some(normal);
                } else if depth == 1 {
                    second = Some(normal);
                }
                depth = depth.saturating_add(1);
            }
        }
    }
    debug_assert!(depth > 0 || first.is_none());
    debug_assert!(depth > 1 || second.is_none());
    matches!((first, second), (Some("mantle" | "nix"), Some("store")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn admits_both_mantle_and_nix_store_entries_and_subpaths() {
        assert!(is_canonical_store_root_entry("/mantle/store/0123456789abcdef0123456789abcdef-onixos-system-aspen2"));
        assert!(is_canonical_store_root_entry("/nix/store/aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa-molten-0.1.0"));
        assert!(is_canonical_store_subpath(
            "/mantle/store/0123456789abcdef0123456789abcdef-onixos-system-aspen2/bin/molten"
        ));
        assert!(is_canonical_store_subpath("/nix/store/aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa-molten-0.1.0/bin/molten"));
        assert!(!is_canonical_store_root_entry(
            "/mantle/store/0123456789abcdef0123456789abcdef-onixos-system-aspen2/bin/molten"
        ));
    }

    #[test]
    fn rejects_traversal_controls_relative_and_non_store_paths() {
        for bad in [
            "",
            "mantle/store/abc",
            "/mantle/store",
            "/mantle/store/",
            "/nix/store",
            "/nix/store/",
            "/mantle/store/../etc/shadow",
            "/nix/store/abc/../../etc/shadow",
            "/mantle/store/./abc",
            "/mantle/store//abc",
            "/mantle/store/abc/",
            "/mantle/store/abc\0def",
            "/nix/store/abc\ndef",
            "/mantle/store-evil/pkg",
            "/nix/store-evil/pkg",
            "/tmp/pkg",
            "/var/lib/pkg",
            "/home/user/pkg",
        ] {
            assert!(!is_canonical_store_subpath(bad), "expected rejection for `{bad:?}`");
            assert!(!is_canonical_store_root_entry(bad), "expected root rejection for `{bad:?}`");
        }
    }

    #[test]
    fn immutable_store_path_normalizes_traversals_without_allocating() {
        for inside in [
            "/mantle/store",
            "/mantle/store/",
            "/nix/store",
            "/nix/store/pkg",
            "/mantle/store/a/b/../../c",
            "/foo/../nix/./store//bar",
            "/../../mantle/store",
        ] {
            assert!(is_immutable_store_path(inside), "expected immutable store match for `{inside:?}`");
        }
        for outside in [
            "",
            "mantle/store",
            "/mantle",
            "/mantle/store/..",
            "/mantle/store/../etc/shadow",
            "/mantle/store/a/../../other",
            "/nix/store-evil/pkg",
            "/tmp/pkg",
        ] {
            assert!(!is_immutable_store_path(outside), "expected non-store match for `{outside:?}`");
        }
    }
}

pub use roots::*;
