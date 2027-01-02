//! Explicit Nix verifier capability. No ambient executable lookup or inherited environment.

/// Default Nix daemon Unix socket path checked in [`super::StoreMode::Auto`].
pub(super) const DEFAULT_DAEMON_SOCKET: &str = "/nix/var/nix/daemon-socket/socket";
/// Batch size for one `nix hash path` invocation; output lines are checked in argument order.
pub(super) const HASH_BATCH: usize = 512;
const HASH_LINE_BYTES: usize = 128;
const PATH_INFO_SLACK_BYTES: usize = 1_048_576;
const VERIFY_TIMEOUT_MS: u64 = 600_000;
/// An independent rebuild compiles the candidate's final derivation again.
const REBUILD_TIMEOUT_MS: u64 = 14_400_000;
const REBUILD_STDOUT_BYTES: usize = 65_536;

/// Access class required by a Nix verifier invocation.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum StoreAccess {
    /// Read-only verification (`path-info`, `store verify`, `hash path`).
    ReadOnly,
    /// Writable build/rebuild (`build --rebuild`), which requires the Nix daemon store.
    Writable,
}

/// Concrete Nix store backend selected for one verifier invocation.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[octet::sealed_enum]
pub(super) enum ResolvedStoreBackend {
    Daemon,
    ReadOnlyLocal,
}

impl ResolvedStoreBackend {
    const fn experimental_features(self) -> &'static str {
        match self {
            Self::Daemon => "nix-command blake3-hashes",
            Self::ReadOnlyLocal => "nix-command blake3-hashes read-only-local-store",
        }
    }

    const fn store_uri(self) -> &'static str {
        match self {
            Self::Daemon => "daemon",
            Self::ReadOnlyLocal => "local?read-only=true",
        }
    }
}

/// The live store: the selected verifier binary, independently selected full public key, and store
/// backend policy.
pub(super) struct Verifier<'a> {
    pub(super) nix: &'a std::path::Path,
    pub(super) public_key: &'a str,
    pub(super) store_mode: super::StoreMode,
    pub(super) daemon_socket: &'a std::path::Path,
}

impl super::store::Store for Verifier<'_> {
    fn open(&self, output: &std::path::Path) -> crate::failures::Result<cap_std::fs::Dir> {
        super::validate_output_path(output)?;
        cap_std::fs::Dir::open_ambient_dir(output, cap_std::ambient_authority()).map_err(crate::failures::Failure::from)
    }

    /// `nix store verify` is the cryptographic check: it verifies each signature in the client
    /// against the client's `trusted-public-keys`, the one selected key. A non-trusted daemon
    /// user's override is ignored by the daemon, which plays no part in the check.
    fn authenticate(&self, output: &std::path::Path) -> crate::failures::Result<Vec<String>> {
        let bytes = self.run(&["path-info", "--json", "--recursive"], output)?;
        let closure = authenticated_closure(&bytes, output, self.public_key)?;
        self.run(&["store", "verify", "--sigs-needed", "1"], output)?;
        Ok(closure)
    }

    fn nar_refs(&self, paths: &[std::path::PathBuf]) -> crate::failures::Result<Vec<String>> {
        let arguments = ["hash", "path", "--type", "blake3", "--format", "base16"];
        let bytes = run_paths(self, StoreAccess::ReadOnly, &arguments, paths, RunBudget {
            stdout_max_bytes: paths.len().saturating_mul(HASH_LINE_BYTES),
            timeout_ms: VERIFY_TIMEOUT_MS,
        })?;
        let text = std::str::from_utf8(&bytes)
            .map_err(|error| super::invalid(format!("NAR measurement is not UTF-8: {error}")))?;
        Ok(text
            .lines()
            .map(str::trim)
            .filter(|line| !line.is_empty())
            .map(|line| format!("blake3:{}", line.strip_prefix("blake3:").unwrap_or(line)))
            .collect())
    }

    fn rebuild(&self, derivation: &str) -> crate::failures::Result<()> {
        let installable = std::path::PathBuf::from(format!("{derivation}^*"));
        let arguments = ["build", "--rebuild", "--no-link"];
        run_paths(self, StoreAccess::Writable, &arguments, &[installable], RunBudget {
            stdout_max_bytes: REBUILD_STDOUT_BYTES,
            timeout_ms: REBUILD_TIMEOUT_MS,
        })
        .map(drop)
    }
}

impl Verifier<'_> {
    pub(super) fn resolve_store_backend(&self, access: StoreAccess) -> crate::failures::Result<ResolvedStoreBackend> {
        match (self.store_mode, access) {
            (super::StoreMode::Daemon, StoreAccess::ReadOnly | StoreAccess::Writable) => {
                Ok(ResolvedStoreBackend::Daemon)
            }
            (super::StoreMode::ReadOnlyLocal, StoreAccess::ReadOnly) => Ok(ResolvedStoreBackend::ReadOnlyLocal),
            (super::StoreMode::ReadOnlyLocal, StoreAccess::Writable) => {
                Err(super::invalid("source rebuild requires nix daemon store"))
            }
            (super::StoreMode::Auto, StoreAccess::ReadOnly) => {
                if std::fs::metadata(self.daemon_socket).is_ok() {
                    Ok(ResolvedStoreBackend::Daemon)
                } else {
                    Ok(ResolvedStoreBackend::ReadOnlyLocal)
                }
            }
            (super::StoreMode::Auto, StoreAccess::Writable) => {
                if std::fs::metadata(self.daemon_socket).is_ok() {
                    Ok(ResolvedStoreBackend::Daemon)
                } else {
                    Err(super::invalid("source rebuild requires nix daemon store"))
                }
            }
        }
    }

    pub(super) fn run(&self, arguments: &[&str], output: &std::path::Path) -> crate::failures::Result<Vec<u8>> {
        let stdout = molten_core::startup_binding::closure::MAX_PATHS
            * molten_core::startup_binding::closure::MAX_PATH_JSON_BYTES
            + PATH_INFO_SLACK_BYTES;
        run_paths(self, StoreAccess::ReadOnly, arguments, &[output.to_path_buf()], RunBudget {
            stdout_max_bytes: stdout,
            timeout_ms: VERIFY_TIMEOUT_MS,
        })
    }
}

/// Requires an input-addressed output that carries a signature named like the selected key and
/// returns every path of its recorded closure. The name is only a pre-filter; `store verify`
/// checks the signature itself.
pub(super) fn authenticated_closure(
    bytes: &[u8],
    output: &std::path::Path,
    public_key: &str,
) -> crate::failures::Result<Vec<String>> {
    let info: serde_json::Map<String, serde_json::Value> =
        serde_json::from_slice(bytes).map_err(|error| super::invalid(format!("source path-info: {error}")))?;
    let row = info
        .get(output.to_string_lossy().as_ref())
        .ok_or_else(|| super::invalid("source path-info has no exact output"))?;
    if row.get("ca").is_some_and(|value| !value.is_null() && value.as_str() != Some("")) {
        return Err(super::invalid("content-addressed trust is not producer authentication"));
    }
    let signatures = row
        .get("signatures")
        .and_then(serde_json::Value::as_array)
        .ok_or_else(|| super::invalid("source output has no real signatures"))?;
    let key_name = public_key
        .split_once(':')
        .map(|pair| pair.0)
        .ok_or_else(|| super::invalid("source trust key has no full key material"))?;
    let prefix = format!("{key_name}:");
    if !signatures.iter().any(|signature| signature.as_str().is_some_and(|text| text.starts_with(&prefix))) {
        return Err(super::invalid("source output has no signature by the independently selected key"));
    }
    debug_assert!(!info.is_empty());
    debug_assert!(!prefix.is_empty());
    Ok(info.keys().cloned().collect())
}

struct RunBudget {
    stdout_max_bytes: usize,
    timeout_ms: u64,
}

/// One verifier process per call. Both the daemon store and the read-only local store keep
/// signature and NAR checks client-side against the overridden trusted keys while remaining usable
/// by unprivileged node users. Writable operations fail closed without a daemon store.
fn run_paths(
    verifier: &Verifier<'_>,
    access: StoreAccess,
    arguments: &[&str],
    paths: &[std::path::PathBuf],
    budget: RunBudget,
) -> crate::failures::Result<Vec<u8>> {
    let backend = verifier.resolve_store_backend(access)?;
    let policy = bounded_exec::OutcomePolicy::new(vec![0], true, true)
        .map_err(|error| super::invalid(format!("source verifier policy: {error:?}")))?;
    let mut args: Vec<std::ffi::OsString> = vec![
        "--extra-experimental-features".into(),
        backend.experimental_features().into(),
        "--store".into(),
        backend.store_uri().into(),
        "--offline".into(),
        "--option".into(),
        "trusted-public-keys".into(),
        verifier.public_key.into(),
        "--option".into(),
        "extra-trusted-public-keys".into(),
        "".into(),
        "--option".into(),
        "secret-key-files".into(),
        "".into(),
        "--option".into(),
        "substituters".into(),
        "".into(),
        "--option".into(),
        "plugin-files".into(),
        "".into(),
    ];
    args.extend(arguments.iter().map(std::ffi::OsString::from));
    args.extend(paths.iter().map(|path| path.as_os_str().to_owned()));
    let output = bounded_exec::run(bounded_exec::RunRequest {
        command: bounded_exec::CommandSpec {
            program: verifier.nix.to_path_buf(),
            args,
            current_dir: std::path::PathBuf::from("/"),
            environment_mode: bounded_exec::EnvironmentMode::Clear,
            environment: Vec::new(),
            input: bounded_exec::Input::Null,
        },
        limits: bounded_exec::ExecutionLimits {
            timeout_ms: budget.timeout_ms,
            // bounded-exec rejects a zero stdin bound; `Input::Null` still supplies no bytes.
            stdin_max_bytes: 1,
            stdout_max_bytes: budget.stdout_max_bytes,
            stderr_max_bytes: 65_536,
            poll_interval_ms: 10,
            teardown_timeout_ms: 1000,
        },
        termination_scope: bounded_exec::TerminationScope::ProcessGroup,
        outcome_policy: policy,
    })
    .map_err(|error| super::invalid(format!("source verifier execution: {error:?}")))?;
    if output.disposition != bounded_exec::Disposition::Succeeded {
        return Err(super::invalid(format!("source verifier denied: {:?}", output.disposition)));
    }
    debug_assert_eq!(output.disposition, bounded_exec::Disposition::Succeeded);
    debug_assert!(output.stdout.bytes.len() <= budget.stdout_max_bytes);
    Ok(output.stdout.bytes)
}
