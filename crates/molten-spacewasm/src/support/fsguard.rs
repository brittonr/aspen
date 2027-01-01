//! Narrow-waist canonical immutable store path validation for `molten-spacewasm` external
//! verifier executables.

/// Canonical immutable Mantle store prefix (with trailing slash).
pub const MANTLE_STORE_PREFIX: &str = "/mantle/store/";
/// Canonical immutable Nix store prefix (with trailing slash).
pub const NIX_STORE_PREFIX: &str = "/nix/store/";
/// Admitted canonical immutable store prefixes (Mantle first).
pub const CANONICAL_STORE_PREFIXES: [&str; 2] = [MANTLE_STORE_PREFIX, NIX_STORE_PREFIX];
/// Maximum permitted byte length of the top-level store entry segment.
pub const MAX_STORE_ENTRY_BYTES: usize = 256;

/// Returns `true` iff `path` is a canonical absolute path strictly inside `/mantle/store/` or
/// `/nix/store/`, rejecting traversal (`..`), `.`, empty segments, trailing slashes, NUL/control
/// bytes, relative paths, and non-store prefixes.
#[must_use]
pub fn is_canonical_store_subpath(path: &str) -> bool {
    let has_valid_delimiters = !path.is_empty() && path.starts_with('/') && !path.ends_with('/');
    let has_control_byte = path.bytes().any(|byte| byte < 0x20 || byte == 0x7f);
    if !has_valid_delimiters || has_control_byte {
        return false;
    }
    for segment in path.split('/').skip(1) {
        if segment.is_empty() || segment == "." || segment == ".." {
            return false;
        }
    }
    let Some(tail) = CANONICAL_STORE_PREFIXES.iter().find_map(|prefix| path.strip_prefix(prefix)) else {
        return false;
    };
    let entry = tail.split('/').next().unwrap_or("");
    !entry.is_empty() && entry.len() <= MAX_STORE_ENTRY_BYTES && !entry.bytes().any(|byte| byte.is_ascii_whitespace())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn admits_mantle_and_nix_store_verifier_paths_and_rejects_escapes() {
        assert!(is_canonical_store_subpath(
            "/mantle/store/0123456789abcdef0123456789abcdef-mantle-verifier/bin/mantle"
        ));
        assert!(is_canonical_store_subpath("/nix/store/aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa-mantle-verifier/bin/mantle"));
        for bad in [
            "",
            "mantle/store/a/bin/tool",
            "/mantle/store",
            "/nix/store",
            "/mantle/store/../etc/shadow",
            "/nix/store/a/../../etc/shadow",
            "/mantle/store/./a/bin/tool",
            "/mantle/store/a\0b/bin/tool",
            "/mantle/store-evil/bin/tool",
            "/tmp/tool",
            "/var/lib/tool",
            "/home/user/tool",
        ] {
            assert!(!is_canonical_store_subpath(bad), "expected rejection for `{bad:?}`");
        }
    }
}
