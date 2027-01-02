//! Kernel `SO_PEERCRED` peer credential identity and fail-closed UID allowlist policy.

const MAX_PEER_POLICY_BYTES: u64 = 1_048_576;

/// Kernel-verified Unix domain socket peer identity (`SO_PEERCRED`).
#[derive(Clone)]
#[derive(Copy)]
#[derive(Debug)]
#[derive(Eq)]
#[derive(PartialEq)]
pub struct PeerCredential {
    pub uid: u32,
    pub gid: u32,
    pub pid: Option<i32>,
}

/// Fail-closed allowlist mapping kernel-verified Unix UIDs to validated Aspen vault principals /
/// logical machine slugs.
#[derive(Clone)]
#[derive(Debug)]
#[derive(Default)]
#[derive(Eq)]
#[derive(PartialEq)]
pub struct PeerCredentialPolicy {
    allowed_uids: std::collections::BTreeMap<u32, String>,
}

impl PeerCredentialPolicy {
    /// Construct an empty (deny-all) peer credential policy.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            allowed_uids: std::collections::BTreeMap::new(),
        }
    }

    /// Enroll `uid` mapped to validated vault principal / machine slug `principal`.
    ///
    /// # Errors
    /// Returns a diagnostic if `principal` fails strict slug validation.
    pub fn allow_uid(&mut self, uid: u32, principal: impl Into<String>) -> core::result::Result<(), String> {
        let principal = principal.into();
        molten_vault_core::validate_slug(molten_vault_core::FieldName("peercred.principal"), &principal)
            .map_err(|err| format!("invalid peercred principal `{principal}` for uid {uid}: {err}"))?;
        self.allowed_uids.insert(uid, principal);
        Ok(())
    }

    /// Fail-closed authorization check mapping `cred.uid` to its enrolled vault principal.
    ///
    /// # Errors
    /// Returns an authorization denial message if `cred.uid` is not in the allowlist.
    pub fn authorize(&self, cred: &PeerCredential) -> core::result::Result<&str, String> {
        self.allowed_uids.get(&cred.uid).map(String::as_str).ok_or_else(|| {
            format!(
                "unauthorized Unix peer uid={} gid={} pid={:?} is not in vault allowlist",
                cred.uid, cred.gid, cred.pid
            )
        })
    }

    /// Number of enrolled UIDs.
    #[must_use]
    pub fn len(&self) -> u64 {
        const { assert!(usize::BITS <= u64::BITS) };
        self.allowed_uids.len() as u64
    }

    /// True if no UIDs are enrolled (deny-all).
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.allowed_uids.is_empty()
    }

    /// Load a JSON UID allowlist (`{ "1000": "aspen1" }` or `{ "allowed_uids": { "1000": "aspen1" }
    /// }`), refusing symlinks outside `/mantle/store/` and `/nix/store/` and malformed UIDs or
    /// slugs.
    ///
    /// # Errors
    /// Returns a diagnostic on I/O, JSON, UID parsing, or slug validation error.
    pub fn load_json_file(path: &std::path::Path) -> core::result::Result<Self, String> {
        let raw = crate::persist::read_bounded_declarative_config_file(path, MAX_PEER_POLICY_BYTES)?;
        let value: serde_json::Value = serde_json::from_slice(&raw)
            .map_err(|err| format!("peer allowlist {} is invalid JSON: {err}", path.display()))?;
        let obj = value
            .as_object()
            .ok_or_else(|| format!("peer allowlist {} must be a JSON object", path.display()))?;
        let table = match obj.get("allowed_uids") {
            Some(inner) => inner
                .as_object()
                .ok_or_else(|| format!("peer allowlist {} `allowed_uids` must be an object", path.display()))?,
            None => obj,
        };
        let mut policy = Self::new();
        for (raw_uid, raw_principal) in table {
            let uid = raw_uid
                .parse::<u32>()
                .map_err(|err| format!("invalid UID key `{raw_uid}` in peer allowlist: {err}"))?;
            let principal = raw_principal
                .as_str()
                .ok_or_else(|| format!("peer allowlist entry for uid `{raw_uid}` must be a string"))?;
            policy.allow_uid(uid, principal)?;
        }
        debug_assert_eq!(policy.allowed_uids.len(), table.len());
        debug_assert_eq!(policy.is_empty(), table.is_empty());
        Ok(policy)
    }
}
