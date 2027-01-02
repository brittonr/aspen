//! Secret scope, identifier, typed error, and strict ASCII slug validation.

pub(crate) mod encoding;

/// Maximum byte length for any slug segment (`machine`, `artifact`, `file`, `unit`).
pub const MAX_SLUG_BYTES: u64 = 128;
/// Maximum byte length for operator/actor labels.
pub const MAX_ACTOR_BYTES: u64 = 128;
/// Maximum byte length for revocation or denial reason strings.
pub const MAX_REASON_BYTES: u64 = 256;

/// Scope of a secret in the Aspen Vault Authority.
#[derive(Clone, Debug, Eq, Ord, PartialEq, PartialOrd, serde::Serialize, serde::Deserialize)]
#[serde(tag = "kind", content = "machine", rename_all = "snake_case")]
#[octet::sealed_enum]
pub enum SecretScope {
    /// Bound strictly to a single host machine.
    Machine(alloc::string::String),
    /// Shared across an explicit allowlist of machines in `SecretAcl`.
    Shared,
}

impl SecretScope {
    /// Validate scope invariants.
    ///
    /// # Errors
    /// Returns [`SecretError::Validation`] if a machine label is invalid.
    pub fn validate(&self) -> core::result::Result<(), SecretError> {
        match self {
            Self::Shared => Ok(()),
            Self::Machine(machine) => validate_slug(FieldName("scope.machine"), machine),
        }
    }

    /// Canonical string form (`shared` or `machine:<name>`).
    #[must_use]
    pub fn canonical_string(&self) -> alloc::string::String {
        match self {
            Self::Shared => alloc::string::String::from("shared"),
            Self::Machine(machine) => alloc::format!("machine:{machine}"),
        }
    }

    /// Parse canonical string form (`shared` or `machine:<name>`).
    ///
    /// # Errors
    /// Returns [`SecretError::Validation`] on malformed input.
    pub fn parse(raw: &str) -> core::result::Result<Self, SecretError> {
        if raw == "shared" {
            return Ok(Self::Shared);
        }
        if let Some(machine) = raw.strip_prefix("machine:") {
            validate_slug(FieldName("scope.machine"), machine)?;
            return Ok(Self::Machine(alloc::string::String::from(machine)));
        }
        Err(SecretError::validation("scope must be `shared` or `machine:<name>`"))
    }
}

impl core::fmt::Display for SecretScope {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str(&self.canonical_string())
    }
}

/// Strictly validated identifier for one secret artifact file.
#[derive(Clone, Debug, Eq, Ord, PartialEq, PartialOrd, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SecretId {
    pub scope: SecretScope,
    pub artifact: alloc::string::String,
    pub file: alloc::string::String,
}

impl SecretId {
    /// Construct and validate a [`SecretId`].
    ///
    /// # Errors
    /// Returns [`SecretError::Validation`] if any component fails strict ASCII slug rules.
    pub fn new(
        scope: SecretScope,
        artifact: impl Into<alloc::string::String>,
        file: impl Into<alloc::string::String>,
    ) -> core::result::Result<Self, SecretError> {
        let id = Self {
            scope,
            artifact: artifact.into(),
            file: file.into(),
        };
        id.validate()?;
        Ok(id)
    }

    /// Validate all fields of this [`SecretId`].
    ///
    /// # Errors
    /// Returns [`SecretError::Validation`] on invalid slugs, empty components, or path traversal.
    pub fn validate(&self) -> core::result::Result<(), SecretError> {
        self.scope.validate()?;
        validate_slug(FieldName("artifact"), &self.artifact)?;
        validate_slug(FieldName("file"), &self.file)?;
        Ok(())
    }

    /// Canonical slash-delimited identifier: `<scope>/<artifact>/<file>`.
    #[must_use]
    pub fn canonical_string(&self) -> alloc::string::String {
        alloc::format!("{}/{}/{}", self.scope.canonical_string(), self.artifact, self.file)
    }

    /// Parse `<scope>/<artifact>/<file>` (e.g. `shared/postgres/password` or
    /// `machine:aspen3/wireguard/key`).
    ///
    /// # Errors
    /// Returns [`SecretError::Validation`] if the format or any slug is invalid.
    pub fn parse(raw: &str) -> core::result::Result<Self, SecretError> {
        let mut parts = raw.split('/');
        let Some(scope_raw) = parts.next() else {
            return Err(SecretError::validation("secret id must have format `<scope>/<artifact>/<file>`"));
        };
        let Some(artifact) = parts.next() else {
            return Err(SecretError::validation("secret id must have format `<scope>/<artifact>/<file>`"));
        };
        let Some(file) = parts.next() else {
            return Err(SecretError::validation("secret id must have format `<scope>/<artifact>/<file>`"));
        };
        if parts.next().is_some() {
            return Err(SecretError::validation("secret id must contain exactly three `/`-separated segments"));
        }
        let scope = SecretScope::parse(scope_raw)?;
        Self::new(scope, artifact, file)
    }
}

impl core::fmt::Display for SecretId {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str(&self.canonical_string())
    }
}

/// Typed error returned by `molten-vault-core`.
#[derive(Clone)]
#[derive(Debug)]
#[derive(Eq)]
#[derive(PartialEq)]
#[octet::sealed_enum]
pub enum SecretError {
    Validation(alloc::string::String),
    Crypto(alloc::string::String),
    VersionMismatch { expected: u64, provided: u64 },
    NotFound(alloc::string::String),
    Unauthorized(alloc::string::String),
    MachineRevoked(alloc::string::String),
    CapacityExceeded(alloc::string::String),
}

impl SecretError {
    #[must_use]
    pub fn validation(message: impl Into<alloc::string::String>) -> Self {
        Self::Validation(message.into())
    }

    #[must_use]
    pub fn crypto(message: impl Into<alloc::string::String>) -> Self {
        Self::Crypto(message.into())
    }

    /// Stable machine-readable error code suitable for wire JSON responses.
    #[must_use]
    pub const fn code(&self) -> &'static str {
        match self {
            Self::Validation(_) => "secret_validation",
            Self::Crypto(_) => "secret_crypto",
            Self::VersionMismatch { .. } => "secret_version_mismatch",
            Self::NotFound(_) => "secret_not_found",
            Self::Unauthorized(_) => "secret_unauthorized",
            Self::MachineRevoked(_) => "secret_machine_revoked",
            Self::CapacityExceeded(_) => "secret_capacity_exceeded",
        }
    }

    /// Suggested HTTP status code for API adapters.
    #[must_use]
    pub const fn http_status(&self) -> u16 {
        match self {
            Self::Validation(_) | Self::Crypto(_) => 400,
            Self::VersionMismatch { .. } => 409,
            Self::NotFound(_) => 404,
            Self::Unauthorized(_) | Self::MachineRevoked(_) => 403,
            Self::CapacityExceeded(_) => 507,
        }
    }
}

impl core::fmt::Display for SecretError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::Validation(msg)
            | Self::Crypto(msg)
            | Self::NotFound(msg)
            | Self::Unauthorized(msg)
            | Self::MachineRevoked(msg)
            | Self::CapacityExceeded(msg) => f.write_str(msg),
            Self::VersionMismatch { expected, provided } => {
                write!(f, "secret version mismatch: expected version {expected}, got {provided}")
            }
        }
    }
}

/// Domain field label passed to [`validate_slug`].
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct FieldName<'a>(pub &'a str);

/// Validate a strict ASCII slug (`[a-zA-Z0-9._-]`, non-empty, `<= 128` bytes, no leading `.`, no
/// `..`, no `/` or `\`).
///
/// # Errors
/// Returns [`SecretError::Validation`] on any violation.
pub fn validate_slug(field: FieldName<'_>, value: &str) -> core::result::Result<(), SecretError> {
    let field = field.0;
    if value.is_empty() || (value.len() as u64) > MAX_SLUG_BYTES {
        return Err(SecretError::validation(alloc::format!("{field} must be 1..={MAX_SLUG_BYTES} ASCII bytes")));
    }
    if value.starts_with('.') || value.contains("..") {
        return Err(SecretError::validation(alloc::format!("{field} must not start with `.` or contain `..`")));
    }
    if !value.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-')) {
        return Err(SecretError::validation(alloc::format!(
            "{field} contains forbidden characters (allowed: ASCII alphanumeric, `.`, `_`, `-`)"
        )));
    }
    Ok(())
}

/// Validate a systemd/workload unit name (allows `@` for template units in addition to slug
/// characters, still rejecting slashes, `..`, whitespace, and controls).
///
/// # Errors
/// Returns [`SecretError::Validation`] on any violation.
pub fn validate_unit_name(value: &str) -> core::result::Result<(), SecretError> {
    if value.is_empty() || (value.len() as u64) > MAX_SLUG_BYTES {
        return Err(SecretError::validation(alloc::format!("unit must be 1..={MAX_SLUG_BYTES} ASCII bytes")));
    }
    if value.starts_with('.') || value.contains("..") {
        return Err(SecretError::validation("unit must not start with `.` or contain `..`"));
    }
    if !value.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-' | b'@')) {
        return Err(SecretError::validation("unit contains forbidden characters"));
    }
    Ok(())
}

/// Validate an operator/actor label.
///
/// # Errors
/// Returns [`SecretError::Validation`] if empty, oversized, or containing control characters.
pub fn validate_actor(actor: &str) -> core::result::Result<(), SecretError> {
    if actor.is_empty() || (actor.len() as u64) > MAX_ACTOR_BYTES {
        return Err(SecretError::validation(alloc::format!("actor must be 1..={MAX_ACTOR_BYTES} bytes")));
    }
    if actor.chars().any(char::is_control) {
        return Err(SecretError::validation("actor must not contain control characters"));
    }
    Ok(())
}

/// Validate a free-text revocation or denial reason.
///
/// # Errors
/// Returns [`SecretError::Validation`] if empty, oversized, or containing control characters.
pub fn validate_reason(reason: &str) -> core::result::Result<(), SecretError> {
    if reason.is_empty() || (reason.len() as u64) > MAX_REASON_BYTES {
        return Err(SecretError::validation(alloc::format!("reason must be 1..={MAX_REASON_BYTES} bytes")));
    }
    if reason.chars().any(char::is_control) {
        return Err(SecretError::validation("reason must not contain control characters"));
    }
    Ok(())
}
