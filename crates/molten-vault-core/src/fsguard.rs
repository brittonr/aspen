//! Narrow-waist canonical immutable store path validation for Aspen Vault.
//!
//! Admits canonical paths strictly inside `/mantle/store/` or `/nix/store/` for read-only
//! declarative configuration targets (such as `/etc/aspen-vault/peer-map.json`), while failing
//! closed on traversal (`..`), `.` segments, NUL/control bytes, relative paths, and non-store
//! prefixes. Also provides [`is_immutable_store_path`] so secret/mutable storage paths
//! (`state_dir`, `kek_file`, `iroh_key_file`, etc.) continue rejecting BOTH `/mantle/store` and
//! `/nix/store`.

mod constants {
    /// Canonical immutable Mantle store root directory (no trailing slash).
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

pub use self::constants::*;

/// Returns `true` if `raw` contains a NUL byte or any ASCII control character (`0x00..=0x1f`,
/// `0x7f`).
#[must_use]
pub fn has_control_or_nul(raw: &str) -> bool {
    raw.bytes().any(|byte| byte < 0x20 || byte == 0x7f)
}

/// Validates that `path` is a canonical absolute path strictly inside one of `allowed_roots`
/// (naming a store entry and optional nested subpath), returning the relative tail under that root.
///
/// Rejects fail-closed:
/// - empty paths, relative paths, trailing slashes, and empty segments (`//`),
/// - NUL and ASCII control bytes,
/// - `.` and `..` path-traversal segments anywhere in the path,
/// - bare store roots without an entry segment,
/// - store entries exceeding [`MAX_STORE_ENTRY_BYTES`] or containing ASCII whitespace,
/// - any path outside `allowed_roots`.
///
/// # Errors
/// Returns a static diagnostic string describing why `path` was rejected.
pub fn validate_canonical_store_subpath_under_roots<'a>(
    path: &'a str,
    allowed_roots: &[&str],
) -> core::result::Result<&'a str, &'static str> {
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

    let mut matched_tail: Option<&'a str> = None;
    for root in allowed_roots {
        if root.is_empty() || !root.starts_with('/') || root.ends_with('/') {
            continue;
        }
        if let Some(after_root) = path.strip_prefix(root)
            && let Some(tail) = after_root.strip_prefix('/')
        {
            matched_tail = Some(tail);
            break;
        }
    }

    let Some(tail) = matched_tail else {
        return Err("path must reside inside /mantle/store or /nix/store");
    };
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
    debug_assert!(path.starts_with('/') && !path.ends_with('/'));
    debug_assert!(!entry.is_empty() && entry.len() <= MAX_STORE_ENTRY_BYTES);
    Ok(tail)
}

/// Validates that `path` is a canonical absolute path strictly inside `/mantle/store/` or
/// `/nix/store/`, returning the relative tail under the matched store root.
///
/// # Errors
/// Returns a static diagnostic string describing why `path` was rejected.
pub fn validate_canonical_store_subpath(path: &str) -> core::result::Result<&str, &'static str> {
    validate_canonical_store_subpath_under_roots(path, &CANONICAL_STORE_ROOTS)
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
///
/// Used by secret and mutable-state guards (`state_dir`, `kek_file`, `iroh_key_file`, etc.) to
/// reject BOTH `/mantle/store` and `/nix/store` fail-closed.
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
    debug_assert!(path.starts_with('/'));
    debug_assert!(depth > 0 || (first.is_none() && second.is_none()));
    matches!((first, second), (Some("mantle" | "nix"), Some("store")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn admits_canonical_mantle_and_nix_store_subpaths() {
        let mantle_peer_map =
            "/mantle/store/0123456789abcdef0123456789abcdef-onixos-system-aspen2/etc/aspen-vault/peer-map.json";
        assert_eq!(
            validate_canonical_store_subpath(mantle_peer_map),
            Ok("0123456789abcdef0123456789abcdef-onixos-system-aspen2/etc/aspen-vault/peer-map.json")
        );
        assert!(is_canonical_store_subpath(mantle_peer_map));
        assert!(!is_canonical_store_root_entry(mantle_peer_map));

        let nix_peer_map =
            "/nix/store/aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa-onixos-system-aspen2/etc/aspen-vault/peer-map.json";
        assert_eq!(
            validate_canonical_store_subpath(nix_peer_map),
            Ok("aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa-onixos-system-aspen2/etc/aspen-vault/peer-map.json")
        );
        assert!(is_canonical_store_subpath(nix_peer_map));

        assert!(is_canonical_store_root_entry("/mantle/store/0123456789abcdef0123456789abcdef-pkg"));
        assert!(is_canonical_store_root_entry("/nix/store/0123456789abcdef0123456789abcdef-pkg"));
    }

    #[test]
    fn rejects_traversal_control_bytes_relative_and_non_store_paths() {
        for bad in [
            "",
            "mantle/store/abc/peer-map.json",
            "nix/store/abc/peer-map.json",
            "./mantle/store/abc/peer-map.json",
            "/mantle/store",
            "/mantle/store/",
            "/nix/store",
            "/nix/store/",
            "/mantle/store-evil/peer-map.json",
            "/nix/store-evil/peer-map.json",
            "/mantle/store/../etc/shadow",
            "/nix/store/../etc/shadow",
            "/mantle/store/abc/../../etc/shadow",
            "/mantle/store/./abc/peer-map.json",
            "/mantle/store//abc/peer-map.json",
            "/mantle/store/abc/peer-map.json/",
            "/mantle/store/abc\0def/peer-map.json",
            "/nix/store/abc\ndef/peer-map.json",
            "/mantle/store/abc\x7fdef/peer-map.json",
            "/mantle/store/abc def/peer-map.json",
            "/tmp/peer-map.json",
            "/var/lib/aspen-vault/peer-map.json",
            "/home/brittonr/peer-map.json",
            "/etc/aspen-vault/peer-map.json",
        ] {
            assert!(
                validate_canonical_store_subpath(bad).is_err(),
                "expected store subpath validator to reject `{bad:?}`"
            );
            assert!(!is_canonical_store_subpath(bad));
        }
    }

    #[test]
    fn immutable_store_guard_rejects_both_mantle_and_nix_store_including_traversal() {
        for forbidden in [
            "/mantle/store",
            "/mantle/store/",
            "/mantle/store/0123456789abcdef0123456789abcdef-pkg/cluster.kek",
            "/nix/store",
            "/nix/store/",
            "/nix/store/aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa-pkg/cluster.kek",
            "/tmp/../mantle/store/state",
            "/var/lib/../../nix/store/iroh.key",
            "///mantle//store/./state",
        ] {
            assert!(is_immutable_store_path(forbidden), "expected immutable store guard to match `{forbidden}`");
        }

        for allowed in [
            "/var/lib/aspen-vault",
            "/run/aspen-vault/cluster.kek",
            "/run/keys/iroh.key",
            "/tmp/vault-state",
            "/mantle/store-other/state",
            "/nix/store-other/state",
            "relative/state",
        ] {
            assert!(!is_immutable_store_path(allowed), "expected immutable store guard to allow `{allowed}`");
        }
    }
}
