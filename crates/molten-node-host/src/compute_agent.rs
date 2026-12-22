//! Periodic compute-offer publisher, reservation ledger, and bounded host-inspection / cgroup v2
//! filesystem primitives for Aspen nodes.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::io::Read as _;
use std::io::Write as _;
use std::path::Path;
use std::path::PathBuf;
use std::time::Duration;

use cap_fs_ext::DirExt as _;
use cap_fs_ext::OpenOptionsFollowExt as _;

use crate::error::Failure;
use crate::error::Result;
use crate::observability::TelemetryEvent;
use crate::observability::TelemetryLevel;
use crate::observability::TelemetrySink;

/// Default periodic compute offer publication cadence (2 seconds).
pub const DEFAULT_OFFER_PUBLISH_INTERVAL: Duration = Duration::from_secs(2);
/// Default periodic compute offer publication cadence in milliseconds.
pub const DEFAULT_OFFER_PUBLISH_INTERVAL_MS: u64 = 2_000;
/// Default compute offer validity horizon in seconds.
pub const DEFAULT_OFFER_TTL_SECS: u64 = 10;
/// Default live Kiln-compatible compute offer file path emitted by `molten compute serve`.
pub const DEFAULT_COMPUTE_OFFER_PATH: &str = "/run/molten/compute-offer.v1.json";
/// Maximum serialized byte size admitted for live compute offer publication (64 KiB, matching
/// Kiln's `MAX_PRESSURE_PROBE_BYTES`).
pub const MAX_COMPUTE_OFFER_PUBLISH_BYTES: usize = 65_536;
/// Minimum allowed periodic publish interval for `molten compute serve` (1 second).
pub const MIN_SERVE_INTERVAL_SECS: u64 = 1;
/// Maximum allowed periodic publish interval for `molten compute serve` (1 hour).
pub const MAX_SERVE_INTERVAL_SECS: u64 = 3_600;
/// Hard bound on entries returned from one host `/sys` or `/dev` directory scan.
pub const MAX_HOST_PROBE_ENTRIES: usize = 256;
/// Hard bound on bytes read from one `/proc` or `/sys` virtual file (256 KiB).
pub const MAX_HOST_PROBE_FILE_BYTES: usize = 262_144;
/// Hard bound on retained reservation ledger entries.
pub const MAX_LEDGER_RESERVATIONS: usize = molten_core::compute_capacity::MAX_ITEMS;

/// Bounded, symlink-safe host sysfs/procfs/devfs reading and cgroup v2 materialization helpers.
///
/// Centralizes OS boundary operations in `molten-node-host` so `molten-compute-capacity` remains
/// free of ambient unsorted directory reads and ambient wall-clock calls.
pub mod host_fs {
    use super::*;

    /// Current Unix epoch time in whole seconds (monotonic-clamped to `0` before Unix epoch).
    #[must_use]
    pub fn now_epoch_seconds() -> u64 {
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |duration| duration.as_secs())
    }

    /// Current Unix epoch time in milliseconds (monotonic-clamped to `0` before Unix epoch).
    #[must_use]
    pub fn now_epoch_millis() -> u64 {
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |duration| u64::try_from(duration.as_millis()).unwrap_or(u64::MAX))
    }

    /// Read the local kernel hostname from `/proc/sys/kernel/hostname` (bounded).
    #[must_use]
    pub fn read_hostname() -> String {
        read_bounded_text(Path::new("/proc/sys/kernel/hostname"), 256)
            .map(|raw| raw.trim().to_string())
            .filter(|name| !name.is_empty())
            .unwrap_or_else(|| String::from("unknown-host"))
    }

    /// Read at most `max_bytes` UTF-8 text from a `/proc`, `/sys`, or regular file.
    ///
    /// Rejects non-existent paths, device nodes/FIFOs, and payloads exceeding the cap.
    #[must_use]
    pub fn read_bounded_text(path: &Path, max_bytes: usize) -> Option<String> {
        let cap = max_bytes.min(MAX_HOST_PROBE_FILE_BYTES);
        let meta = std::fs::metadata(path).ok()?;
        if !meta.is_file() {
            return None;
        }
        let file = std::fs::File::open(path).ok()?;
        let limit = u64::try_from(cap.saturating_add(1)).ok()?;
        let mut buf = Vec::new();
        file.take(limit).read_to_end(&mut buf).ok()?;
        if buf.len() > cap {
            return None;
        }
        String::from_utf8(buf).ok()
    }

    /// Read bounded bytes from a `/proc/device-tree/*` property, replacing interior NULs with
    /// spaces.
    #[must_use]
    pub fn read_bounded_nul_separated_text(path: &Path, max_bytes: usize) -> Option<String> {
        let cap = max_bytes.min(MAX_HOST_PROBE_FILE_BYTES);
        let meta = std::fs::metadata(path).ok()?;
        if !meta.is_file() {
            return None;
        }
        let file = std::fs::File::open(path).ok()?;
        let limit = u64::try_from(cap.saturating_add(1)).ok()?;
        let mut buf = Vec::new();
        file.take(limit).read_to_end(&mut buf).ok()?;
        if buf.len() > cap {
            return None;
        }
        let mut out = String::with_capacity(buf.len());
        for &byte in &buf {
            if byte == 0 {
                out.push(' ');
            } else if byte.is_ascii_graphic() || byte == b' ' {
                out.push(char::from(byte));
            }
        }
        let trimmed = out.trim().to_string();
        if trimmed.is_empty() { None } else { Some(trimmed) }
    }

    /// List directory entry names in lexicographical order, bounded to `max_entries`.
    ///
    /// Uses `cap_std::fs::Dir` so enumeration is explicit and sorted deterministically.
    #[must_use]
    pub fn list_dir_names_sorted(path: &Path, max_entries: usize) -> Vec<String> {
        list_dir_names_with_prefix_sorted(path, "", max_entries)
    }

    /// List directory entry names matching `prefix` in lexicographical order, bounded to
    /// `max_entries`.
    ///
    /// Filters by `prefix` BEFORE capping so large directories (such as `/dev` or
    /// `/sys/devices/system/cpu`) never drop matching entries due to unrelated siblings.
    #[must_use]
    pub fn list_dir_names_with_prefix_sorted(path: &Path, prefix: &str, max_entries: usize) -> Vec<String> {
        const MAX_DIR_SCAN_ENTRIES: usize = 4_096;
        let cap = max_entries.min(MAX_HOST_PROBE_ENTRIES);
        let Ok(dir) = cap_std::fs::Dir::open_ambient_dir(path, cap_std::ambient_authority()) else {
            return Vec::new();
        };
        let Ok(iter) = dir.read_dir(".") else {
            return Vec::new();
        };
        let mut names = Vec::new();
        for (scanned, entry) in iter.flatten().enumerate() {
            if scanned >= MAX_DIR_SCAN_ENTRIES {
                break;
            }
            if let Some(name) = entry.file_name().to_str()
                && name.starts_with(prefix)
            {
                names.push(name.to_string());
            }
        }
        names.sort();
        names.truncate(cap);
        names
    }

    /// Check whether `path` exists as a non-symlink device node (or regular file on non-Unix).
    #[must_use]
    pub fn is_device_node_present(path: &Path) -> bool {
        let Ok(meta) = std::fs::symlink_metadata(path) else {
            return false;
        };
        if meta.file_type().is_symlink() || meta.is_dir() {
            return false;
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::FileTypeExt as _;
            meta.file_type().is_char_device() || meta.file_type().is_block_device()
        }
        #[cfg(not(unix))]
        {
            meta.is_file()
        }
    }

    /// Read the basename of a sysfs symlink (for example `/sys/class/accel/accel0/device/driver`)
    /// without traversing or opening its target.
    #[must_use]
    pub fn read_symlink_basename(path: &Path) -> Option<String> {
        let target = std::fs::read_link(path).ok()?;
        target.file_name()?.to_str().map(String::from)
    }

    /// Validate a single-component cgroup leaf directory name (ASCII alphanumeric, `-`, `_`, `.`).
    pub fn is_valid_cgroup_leaf(leaf_name: &str) -> bool {
        !leaf_name.is_empty()
            && leaf_name.len() <= 128
            && leaf_name != "."
            && leaf_name != ".."
            && leaf_name.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.'))
    }

    /// Verify that `base_dir` and every non-empty ancestor component on disk is a real directory
    /// and never a symlink.
    fn validate_no_symlink_ancestors(base_dir: &Path, label: &str) -> Result<()> {
        if base_dir.as_os_str().is_empty() {
            return Err(Failure::invalid_harness(format!("{label} base path must not be empty")));
        }
        for ancestor in base_dir.ancestors() {
            if ancestor.as_os_str().is_empty() {
                continue;
            }
            let meta = std::fs::symlink_metadata(ancestor).map_err(Failure::from)?;
            if meta.file_type().is_symlink() || !meta.is_dir() {
                return Err(Failure::invalid_harness(format!(
                    "{label} path component {} must be a non-symlink directory",
                    ancestor.display()
                )));
            }
        }
        Ok(())
    }

    /// Ensure `parent` and every ancestor component on disk is a real non-symlink directory,
    /// creating missing directory levels fail-closed without traversing symlinks.
    fn ensure_no_symlink_parent_dirs(parent: &Path) -> Result<()> {
        let mut prefix = PathBuf::new();
        for component in parent.components() {
            if matches!(component, std::path::Component::ParentDir) {
                return Err(Failure::invalid_harness("compute offer path must not contain '..' components"));
            }
            prefix.push(component);
            if matches!(
                component,
                std::path::Component::RootDir | std::path::Component::Prefix(_) | std::path::Component::CurDir
            ) {
                continue;
            }
            match std::fs::symlink_metadata(&prefix) {
                Ok(meta) => {
                    if meta.file_type().is_symlink() || !meta.is_dir() {
                        return Err(Failure::invalid_harness(format!(
                            "compute offer ancestor {} must be a non-symlink directory",
                            prefix.display()
                        )));
                    }
                }
                Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
                    #[cfg(unix)]
                    {
                        use std::os::unix::fs::DirBuilderExt as _;
                        std::fs::DirBuilder::new().mode(0o755).create(&prefix).map_err(Failure::from)?;
                    }
                    #[cfg(not(unix))]
                    {
                        std::fs::create_dir(&prefix).map_err(Failure::from)?;
                    }
                    let created_meta = std::fs::symlink_metadata(&prefix).map_err(Failure::from)?;
                    if created_meta.file_type().is_symlink() || !created_meta.is_dir() {
                        return Err(Failure::invalid_harness(format!(
                            "created compute offer ancestor {} is not a non-symlink directory",
                            prefix.display()
                        )));
                    }
                    #[cfg(unix)]
                    {
                        use cap_std::fs::PermissionsExt as _;
                        let created_dir = cap_std::fs::Dir::open_ambient_dir(&prefix, cap_std::ambient_authority())
                            .map_err(Failure::from)?;
                        created_dir
                            .set_permissions(".", cap_std::fs::Permissions::from_mode(0o755))
                            .map_err(Failure::from)?;
                    }
                }
                Err(err) => return Err(Failure::from(err)),
            }
        }
        validate_no_symlink_ancestors(parent, "compute offer")
    }

    const MAX_OFFER_TMP_ATTEMPTS: usize = 16;

    fn create_unique_offer_stage(
        parent_dir: &cap_std::fs::Dir,
        file_name: &str,
        mut next_seq: impl FnMut() -> u64,
    ) -> Result<(String, cap_std::fs::File)> {
        let mut opts = cap_std::fs::OpenOptions::new();
        opts.write(true).create_new(true).follow(cap_fs_ext::FollowSymlinks::No);
        #[cfg(unix)]
        {
            use cap_std::fs::OpenOptionsExt as _;
            opts.mode(0o644);
        }

        for _ in 0..MAX_OFFER_TMP_ATTEMPTS {
            let seq = next_seq();
            let tmp_name = format!(".{file_name}.tmp-{}-{seq}", std::process::id());
            match parent_dir.open_with(&tmp_name, &opts) {
                Ok(file) => return Ok((tmp_name, file)),
                Err(err) if err.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(err) => return Err(Failure::from(err)),
            }
        }
        Err(Failure::invalid_harness(format!(
            "exhausted {MAX_OFFER_TMP_ATTEMPTS} unique temporary filenames while publishing compute offer {file_name}"
        )))
    }

    /// Symlink-safe, bounded (`<= 65,536` bytes), atomic compute-offer file publisher.
    ///
    /// Walks every ancestor of `offer_path` to reject symlinks, refuses to follow or overwrite a
    /// symlink or non-regular target, writes to a unique sibling temp file (`0644` permissions on
    /// Unix) with `sync_all`, and atomically renames over `offer_path`.
    ///
    /// # Errors
    /// Returns [`Failure`] if `bytes` is empty or exceeds [`MAX_COMPUTE_OFFER_PUBLISH_BYTES`], any
    /// ancestor or target is a symlink or non-regular file, or filesystem operations fail.
    pub fn publish_compute_offer_atomic(offer_path: &Path, bytes: &[u8]) -> Result<usize> {
        static TMP_SEQUENCE: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        publish_compute_offer_atomic_with_seq(offer_path, bytes, || {
            TMP_SEQUENCE.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
        })
    }

    pub(super) fn publish_compute_offer_atomic_with_seq(
        offer_path: &Path,
        bytes: &[u8],
        next_seq: impl FnMut() -> u64,
    ) -> Result<usize> {
        if bytes.is_empty() || bytes.len() > MAX_COMPUTE_OFFER_PUBLISH_BYTES {
            return Err(Failure::invalid_harness(format!(
                "compute offer payload ({} bytes) must be within 1..={MAX_COMPUTE_OFFER_PUBLISH_BYTES} bytes",
                bytes.len()
            )));
        }
        if offer_path.as_os_str().is_empty() {
            return Err(Failure::invalid_harness("compute offer path must not be empty"));
        }
        if offer_path.components().any(|c| matches!(c, std::path::Component::ParentDir)) {
            return Err(Failure::invalid_harness("compute offer path must not contain '..' components"));
        }
        let Some(file_name) = offer_path.file_name().and_then(std::ffi::OsStr::to_str) else {
            return Err(Failure::invalid_harness("compute offer path must end with a valid UTF-8 filename"));
        };
        if file_name.is_empty()
            || file_name == "."
            || file_name == ".."
            || file_name.contains('/')
            || file_name.contains('\\')
            || file_name.bytes().any(|b| b.is_ascii_control())
        {
            return Err(Failure::invalid_harness(format!("invalid compute offer filename: {file_name}")));
        }
        let parent = match offer_path.parent() {
            Some(dir) if !dir.as_os_str().is_empty() => dir,
            _ => Path::new("."),
        };

        ensure_no_symlink_parent_dirs(parent)?;
        let parent_dir =
            cap_std::fs::Dir::open_ambient_dir(parent, cap_std::ambient_authority()).map_err(Failure::from)?;
        reject_symlink_or_non_regular_target(&parent_dir, file_name, offer_path)?;

        // Exclusively create the stage file BEFORE installing any cleanup unlink so a colliding
        // pre-existing file or symlink is never unlinked on AlreadyExists.
        let (tmp_name, mut file) = create_unique_offer_stage(&parent_dir, file_name, next_seq)?;
        let write_result = (|| -> Result<()> {
            file.write_all(bytes).map_err(Failure::from)?;
            #[cfg(unix)]
            {
                use cap_std::fs::PermissionsExt as _;
                file.set_permissions(cap_std::fs::Permissions::from_mode(0o644)).map_err(Failure::from)?;
            }
            file.sync_all().map_err(Failure::from)?;
            Ok(())
        })();
        drop(file);
        if let Err(err) = write_result {
            let _ = parent_dir.remove_file(&tmp_name);
            return Err(err);
        }

        if let Err(err) = reject_symlink_or_non_regular_target(&parent_dir, file_name, offer_path) {
            let _ = parent_dir.remove_file(&tmp_name);
            return Err(err);
        }
        if let Err(err) = parent_dir.rename(&tmp_name, &parent_dir, file_name) {
            let _ = parent_dir.remove_file(&tmp_name);
            return Err(Failure::from(err));
        }
        Ok(bytes.len())
    }

    fn reject_symlink_or_non_regular_target(
        parent_dir: &cap_std::fs::Dir,
        file_name: &str,
        offer_path: &Path,
    ) -> Result<()> {
        match parent_dir.symlink_metadata(file_name) {
            Ok(meta) => {
                if meta.file_type().is_symlink() || !meta.is_file() {
                    return Err(Failure::invalid_harness(format!(
                        "refusing to overwrite symlink or non-regular file at compute offer path {}",
                        offer_path.display()
                    )));
                }
                Ok(())
            }
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(err) => Err(Failure::from(err)),
        }
    }

    /// Materialize a symlink-safe cgroup v2 leaf directory under `base_dir` and write optional
    /// `cpu.max` and `memory.max` controls.
    ///
    /// Atomically creates the leaf directory (refusing pre-existing leaves to prevent reuse or
    /// collision) and rolls back the newly created leaf if writing any control file fails.
    ///
    /// # Errors
    /// Returns [`Failure`] if `leaf_name` is invalid, any ancestor of `base_dir` is a symlink,
    /// the leaf already exists, or writing any control file fails.
    pub fn materialize_cgroup_v2(
        base_dir: &Path,
        leaf_name: &str,
        cpu_max: Option<&str>,
        memory_max_bytes: Option<u64>,
    ) -> Result<PathBuf> {
        if !is_valid_cgroup_leaf(leaf_name) {
            return Err(Failure::invalid_harness(format!("invalid cgroup v2 leaf name: {leaf_name}")));
        }
        validate_no_symlink_ancestors(base_dir, "cgroup v2")?;
        let root = cap_std::fs::Dir::open_ambient_dir(base_dir, cap_std::ambient_authority()).map_err(Failure::from)?;
        // Atomic create_dir: fail closed if the leaf already exists (no silent reuse).
        root.create_dir(leaf_name).map_err(|err| {
            if err.kind() == std::io::ErrorKind::AlreadyExists {
                Failure::invalid_harness(format!("cgroup v2 leaf {leaf_name} already exists"))
            } else {
                Failure::from(err)
            }
        })?;
        let write_result = (|| -> Result<()> {
            let leaf_dir = root.open_dir_nofollow(leaf_name).map_err(Failure::from)?;
            if let Some(cpu_quota) = cpu_max {
                write_cgroup_control(&leaf_dir, "cpu.max", cpu_quota.as_bytes())?;
            }
            if let Some(mem_bytes) = memory_max_bytes {
                let mut rendered = String::new();
                let _ = write!(&mut rendered, "{mem_bytes}");
                write_cgroup_control(&leaf_dir, "memory.max", rendered.as_bytes())?;
            }
            Ok(())
        })();
        if let Err(err) = write_result {
            cleanup_new_leaf(&root, leaf_name);
            return Err(err);
        }
        Ok(base_dir.join(leaf_name))
    }

    fn cleanup_new_leaf(root: &cap_std::fs::Dir, leaf_name: &str) {
        if let Ok(leaf_dir) = root.open_dir_nofollow(leaf_name) {
            for control in ["cpu.max", "memory.max"] {
                if let Ok(meta) = leaf_dir.symlink_metadata(control)
                    && !meta.file_type().is_symlink()
                    && meta.is_file()
                {
                    let _ = leaf_dir.remove_file(control);
                }
            }
        }
        let _ = root.remove_dir(leaf_name);
    }

    /// Tear down a cgroup v2 leaf directory previously materialized under `base_dir` without
    /// following symlinks.
    ///
    /// Propagates any error (such as `EBUSY`, `ENOTEMPTY`, or `EACCES`) fail-closed.
    ///
    /// # Errors
    /// Returns [`Failure`] if `leaf_name` is invalid, any ancestor of `base_dir` is a symlink,
    /// or removing control files or the leaf directory fails.
    pub fn teardown_cgroup_v2(base_dir: &Path, leaf_name: &str) -> Result<bool> {
        if !is_valid_cgroup_leaf(leaf_name) {
            return Err(Failure::invalid_harness(format!("invalid cgroup v2 leaf name: {leaf_name}")));
        }
        if let Err(err) = std::fs::symlink_metadata(base_dir)
            && err.kind() == std::io::ErrorKind::NotFound
        {
            return Ok(false);
        }
        validate_no_symlink_ancestors(base_dir, "cgroup v2")?;
        let root = cap_std::fs::Dir::open_ambient_dir(base_dir, cap_std::ambient_authority()).map_err(Failure::from)?;
        let leaf_meta = match root.symlink_metadata(leaf_name) {
            Ok(meta) => meta,
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(false),
            Err(err) => return Err(Failure::from(err)),
        };
        if leaf_meta.file_type().is_symlink() || !leaf_meta.is_dir() {
            return Err(Failure::invalid_harness(format!(
                "refusing to tear down non-directory cgroup leaf {leaf_name}"
            )));
        }
        let leaf_dir = root.open_dir_nofollow(leaf_name).map_err(Failure::from)?;
        for control in ["cpu.max", "memory.max"] {
            match leaf_dir.symlink_metadata(control) {
                Ok(meta) => {
                    if meta.file_type().is_symlink() || !meta.is_file() {
                        return Err(Failure::invalid_harness(format!(
                            "cgroup control {control} in leaf {leaf_name} is not a regular file"
                        )));
                    }
                    leaf_dir.remove_file(control).map_err(Failure::from)?;
                }
                Err(err) if err.kind() == std::io::ErrorKind::NotFound => {}
                Err(err) => return Err(Failure::from(err)),
            }
        }
        drop(leaf_dir);
        match root.remove_dir(leaf_name) {
            Ok(()) => Ok(true),
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(false),
            Err(err) => Err(Failure::from(err)),
        }
    }

    fn write_cgroup_control(dir: &cap_std::fs::Dir, filename: &str, bytes: &[u8]) -> Result<()> {
        if let Ok(meta) = dir.symlink_metadata(filename)
            && (meta.file_type().is_symlink() || !meta.is_file())
        {
            return Err(Failure::invalid_harness(format!("cgroup control {filename} must be a regular file")));
        }
        let mut opts = cap_std::fs::OpenOptions::new();
        opts.write(true).create(true).truncate(true).follow(cap_fs_ext::FollowSymlinks::No);
        let mut file = dir.open_with(filename, &opts).map_err(Failure::from)?;
        file.write_all(bytes).map_err(Failure::from)?;
        file.flush().map_err(Failure::from)
    }
}

/// Configuration for the node-local periodic compute offer publisher.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ComputeAgentConfig {
    pub host_id: String,
    pub publish_interval_ms: u64,
    pub offer_ttl_secs: u64,
}

impl ComputeAgentConfig {
    /// Construct a default 2-second compute agent config for `host_id`.
    #[must_use]
    pub fn new(host_id: impl Into<String>) -> Self {
        Self {
            host_id: host_id.into(),
            publish_interval_ms: DEFAULT_OFFER_PUBLISH_INTERVAL_MS,
            offer_ttl_secs: DEFAULT_OFFER_TTL_SECS,
        }
    }
}

/// Point-in-time compute-agent counters exported to [`crate::observability`].
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct ComputeMetricsSnapshot {
    pub offers_published_total: u64,
    pub last_offer_revision: u64,
    pub pools_advertised: u64,
    pub views_advertised: u64,
    pub reservations_active: u64,
    pub reservations_reaped_total: u64,
}

/// Outcome of one [`ComputeAgent::tick_publish`] invocation.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum ComputeOfferPublishOutcome {
    Published { revision: u64, pools: usize, views: usize },
    Skipped { next_due_ms: u64 },
}

/// Node-local compute offer & reservation ledger backed by
/// `molten_core::compute_capacity::CapacityState`.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct ComputeReservationLedger {
    state: molten_core::compute_capacity::CapacityState,
    offers_published_total: u64,
    reservations_reaped_total: u64,
    last_publish_ms: Option<u64>,
    last_offer_revision: u64,
    expiry_index: BTreeMap<String, u64>,
}

impl ComputeReservationLedger {
    /// Create an empty reservation ledger.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Borrow the underlying deterministic [`molten_core::compute_capacity::CapacityState`].
    #[must_use]
    pub const fn capacity_state(&self) -> &molten_core::compute_capacity::CapacityState {
        &self.state
    }

    /// Timestamp (ms) of the most recent published offer, if any.
    #[must_use]
    pub const fn last_publish_ms(&self) -> Option<u64> {
        self.last_publish_ms
    }

    /// Record a freshly probed canonical `molten.compute.offer.v1` in the ledger.
    ///
    /// # Errors
    /// Returns [`Failure`] if the offer fails core validation or monotonicity checks.
    pub fn record_offer(&mut self, offer: molten_core::compute_capacity::Offer, now_ms: u64) -> Result<()> {
        let revision = offer.revision;
        let next = molten_core::compute_capacity::observe(&self.state, offer)
            .map_err(|issue| Failure::invalid_harness(format!("compute agent offer rejected: {issue:?}")))?;
        self.state = next;
        self.offers_published_total = self.offers_published_total.saturating_add(1);
        self.last_offer_revision = revision;
        self.last_publish_ms = Some(now_ms);
        Ok(())
    }

    /// Track an active reservation in the node-local ledger.
    ///
    /// # Errors
    /// Returns [`Failure`] if the ledger is at capacity or the allocation is malformed.
    pub fn record_reservation(&mut self, allocation: molten_core::compute_capacity::Allocation) -> Result<()> {
        if allocation.schema != molten_core::compute_capacity::RESERVATION_SCHEMA {
            return Err(Failure::invalid_harness("reservation schema must be molten.compute.reservation.v1"));
        }
        if !self.state.allocations.contains_key(&allocation.id)
            && self.state.allocations.len() >= MAX_LEDGER_RESERVATIONS
        {
            return Err(Failure::invalid_harness("compute reservation ledger reached maximum capacity"));
        }
        self.expiry_index.insert(allocation.id.clone(), allocation.valid_until);
        self.state.allocations.insert(allocation.id.clone(), allocation);
        Ok(())
    }

    /// Remove an explicitly released reservation from the ledger.
    pub fn remove_reservation(&mut self, allocation_id: &str) -> Option<molten_core::compute_capacity::Allocation> {
        let _ = self.expiry_index.remove(allocation_id);
        self.state.allocations.remove(allocation_id)
    }

    /// Reap all reservations whose `valid_until <= now_epoch_secs`, returning their allocation IDs
    /// in deterministic lexicographical order.
    pub fn reap_expired(&mut self, now_epoch_secs: u64) -> Vec<String> {
        let expired: Vec<String> = self
            .expiry_index
            .iter()
            .filter_map(|(id, &valid_until)| {
                if valid_until <= now_epoch_secs {
                    Some(id.clone())
                } else {
                    None
                }
            })
            .collect();
        for id in &expired {
            let _ = self.expiry_index.remove(id);
            if let Some(mut alloc) = self.state.allocations.remove(id) {
                alloc.status = molten_core::compute_capacity::ReservationStatus::Released;
                if self.state.retired_allocations.len() >= MAX_LEDGER_RESERVATIONS {
                    let _ = self.state.retired_allocations.pop_front();
                }
                self.state.retired_allocations.push_back(alloc);
                self.reservations_reaped_total = self.reservations_reaped_total.saturating_add(1);
            }
        }
        expired
    }

    /// Snapshot current compute-agent counters for observability exposition.
    #[must_use]
    pub fn metrics(&self, host_id: &str) -> ComputeMetricsSnapshot {
        let (pools_advertised, views_advertised) = self
            .state
            .offers
            .get(host_id)
            .map_or((0, 0), |offer| (offer.pools.len() as u64, offer.views.len() as u64));
        ComputeMetricsSnapshot {
            offers_published_total: self.offers_published_total,
            last_offer_revision: self.last_offer_revision,
            pools_advertised,
            views_advertised,
            reservations_active: self.state.allocations.len() as u64,
            reservations_reaped_total: self.reservations_reaped_total,
        }
    }
}

/// Periodic 2-second compute offer publisher + reservation ledger controller for one Aspen node.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ComputeAgent {
    config: ComputeAgentConfig,
    ledger: ComputeReservationLedger,
}

impl ComputeAgent {
    /// Construct a new [`ComputeAgent`] with an empty reservation ledger.
    ///
    /// # Errors
    /// Returns [`Failure`] if `host_id` is empty or `publish_interval_ms == 0`.
    pub fn new(config: ComputeAgentConfig) -> Result<Self> {
        if config.host_id.is_empty() || config.publish_interval_ms == 0 || config.offer_ttl_secs == 0 {
            return Err(Failure::invalid_harness(
                "compute agent requires non-empty host_id and positive publish interval / TTL",
            ));
        }
        Ok(Self {
            config,
            ledger: ComputeReservationLedger::new(),
        })
    }

    /// Borrow the agent configuration.
    #[must_use]
    pub const fn config(&self) -> &ComputeAgentConfig {
        &self.config
    }

    /// Borrow the reservation ledger.
    #[must_use]
    pub const fn ledger(&self) -> &ComputeReservationLedger {
        &self.ledger
    }

    /// Mutably borrow the reservation ledger.
    pub fn ledger_mut(&mut self) -> &mut ComputeReservationLedger {
        &mut self.ledger
    }

    /// Returns `true` when the next periodic compute offer publication is due at `now_ms`.
    #[must_use]
    pub fn is_publish_due(&self, now_ms: u64) -> bool {
        match self.ledger.last_publish_ms() {
            None => true,
            Some(last_ms) => now_ms.saturating_sub(last_ms) >= self.config.publish_interval_ms,
        }
    }

    /// Snapshot current metrics for Prometheus exposition.
    #[must_use]
    pub fn metrics(&self) -> ComputeMetricsSnapshot {
        self.ledger.metrics(&self.config.host_id)
    }

    /// Run one periodic tick: reap expired reservations and, if the 2-second cadence has elapsed,
    /// invoke `probe_offer` and publish the new canonical offer while emitting structured
    /// telemetry.
    ///
    /// # Errors
    /// Returns [`Failure`] if probing or offer admission fails.
    pub fn tick_publish<F>(
        &mut self,
        now_ms: u64,
        sink: &dyn TelemetrySink,
        probe_offer: F,
    ) -> Result<ComputeOfferPublishOutcome>
    where
        F: FnOnce(u64) -> Result<molten_core::compute_capacity::Offer>,
    {
        let now_secs = now_ms / 1_000;
        let reaped = self.ledger.reap_expired(now_secs);
        if !reaped.is_empty() {
            let _ = sink.emit(
                &TelemetryEvent::new(now_ms, TelemetryLevel::Info, "compute-agent", "reservations_reaped")
                    .with_field("host_id", self.config.host_id.clone())
                    .with_field("count", reaped.len().to_string()),
            );
        }

        if let Some(last_ms) = self.ledger.last_publish_ms() {
            let next_due_ms = last_ms.saturating_add(self.config.publish_interval_ms);
            if now_ms < next_due_ms {
                return Ok(ComputeOfferPublishOutcome::Skipped { next_due_ms });
            }
        }

        let offer = probe_offer(now_secs)?;
        if offer.host_id != self.config.host_id {
            return Err(Failure::invalid_harness(format!(
                "probed offer host_id {} does not match compute agent host_id {}",
                offer.host_id, self.config.host_id
            )));
        }
        let revision = offer.revision;
        let pools = offer.pools.len();
        let views = offer.views.len();
        self.ledger.record_offer(offer, now_ms)?;

        let _ = sink.emit(
            &TelemetryEvent::new(now_ms, TelemetryLevel::Info, "compute-agent", "offer_published")
                .with_field("host_id", self.config.host_id.clone())
                .with_field("revision", revision.to_string())
                .with_field("pools", pools.to_string())
                .with_field("views", views.to_string()),
        );

        Ok(ComputeOfferPublishOutcome::Published { revision, pools, views })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::observability::BufferedTelemetrySink;

    fn sample_offer(host_id: &str, revision: u64, observed_at: u64) -> molten_core::compute_capacity::Offer {
        molten_core::compute_capacity::Offer {
            schema: String::from(molten_core::compute_capacity::OFFER_SCHEMA),
            host_id: String::from(host_id),
            host_incarnation: String::from("inc-1"),
            device_incarnation: String::from("dev-1"),
            provider_profile_ref: String::from(
                "blake3:0000000000000000000000000000000000000000000000000000000000000001",
            ),
            source_profile_ref: String::from("blake3:0000000000000000000000000000000000000000000000000000000000000002"),
            revision,
            topology_generation: 1,
            observed_at,
            observation_charge_cursor: None,
            expires_at: observed_at.saturating_add(10),
            health: molten_core::compute_capacity::Health::Healthy,
            label_authority: molten_core::fabric_membership::LabelAuthority::Measured,
            compatibility: molten_core::compute_capacity::Compatibility {
                backend: Some(String::from("tenstorrent")),
                runtime: Some(String::from("linux-native")),
                architecture: Some(String::from("x86_64-linux")),
                topology: Some(String::from("p150a-x2")),
                qualification_refs: vec![String::from(
                    "blake3:0000000000000000000000000000000000000000000000000000000000000003",
                )],
            },
            pools: vec![molten_core::compute_capacity::Pool {
                id: String::from("pool:tenstorrent-0"),
                kind: molten_core::compute_capacity::PoolKind::Chips,
                authority_id: String::from("authority:britton-desktop"),
                total: 1,
                allocatable: 1,
                observed_used: Some(0),
                observed_free: Some(1),
                is_observation_debited: false,
            }],
            views: vec![molten_core::compute_capacity::View {
                id: String::from("view:tt-chip-0"),
                device_id: String::from("tenstorrent-0"),
                partition_id: None,
                granularity: molten_core::compute_capacity::Granularity::Chip,
                backing_pools: vec![String::from("pool:tenstorrent-0")],
                is_grouping_enforced: true,
            }],
        }
    }

    #[test]
    fn compute_agent_publishes_on_2s_cadence_and_reaps_expired_reservations() {
        let mut agent = ComputeAgent::new(ComputeAgentConfig::new("britton-desktop")).expect("agent");
        let sink = BufferedTelemetrySink::new(32);

        // First tick at t=1000ms publishes immediately.
        let out1 = agent
            .tick_publish(1_000, &sink, |now_s| Ok(sample_offer("britton-desktop", 1, now_s)))
            .expect("tick 1");
        assert_eq!(out1, ComputeOfferPublishOutcome::Published {
            revision: 1,
            pools: 1,
            views: 1,
        });

        // Tick at t=2500ms (< 3000ms) is skipped.
        let out2 = agent
            .tick_publish(2_500, &sink, |now_s| Ok(sample_offer("britton-desktop", 2, now_s)))
            .expect("tick 2");
        assert_eq!(out2, ComputeOfferPublishOutcome::Skipped { next_due_ms: 3_000 });

        // Insert a short-lived reservation expiring at epoch 3s.
        agent
            .ledger_mut()
            .record_reservation(molten_core::compute_capacity::Allocation {
                schema: String::from(molten_core::compute_capacity::RESERVATION_SCHEMA),
                id: String::from("alloc-1"),
                host_id: String::from("britton-desktop"),
                host_incarnation: String::from("inc-1"),
                device_incarnation: String::from("dev-1"),
                offer_revision: 1,
                topology_generation: 1,
                charge_cursor: 1,
                charge_at: 1,
                valid_until: 3,
                authority_ids: vec![String::from("authority:britton-desktop")],
                view_id: String::from("view:tt-chip-0"),
                granularity: molten_core::compute_capacity::Granularity::Chip,
                consumer_id: String::from("consumer-a"),
                operation_id: String::from("op-1"),
                attempt_id: String::from("att-1"),
                owner_generation: 1,
                grant_ref: String::from("grant-1"),
                claims: vec![molten_core::compute_capacity::Claim {
                    pool_id: String::from("pool:tenstorrent-0"),
                    quantity: 1,
                }],
                serving_allocation_id: None,
                kind: molten_core::compute_capacity::AllocationKind::Execution,
                status: molten_core::compute_capacity::ReservationStatus::Active,
                enforcement: molten_core::compute_capacity::EnforcementStrength::BackendFenced,
                activation_backend_ref: Some(String::from("act-1")),
            })
            .expect("record reservation");
        assert_eq!(agent.metrics().reservations_active, 1);

        // Tick at t=3000ms reaps expired reservation and publishes revision 2.
        let out3 = agent
            .tick_publish(3_000, &sink, |now_s| Ok(sample_offer("britton-desktop", 2, now_s)))
            .expect("tick 3");
        assert_eq!(out3, ComputeOfferPublishOutcome::Published {
            revision: 2,
            pools: 1,
            views: 1,
        });
        let m = agent.metrics();
        assert_eq!(m.offers_published_total, 2);
        assert_eq!(m.last_offer_revision, 2);
        assert_eq!(m.reservations_active, 0);
        assert_eq!(m.reservations_reaped_total, 1);
    }

    #[test]
    fn host_fs_cgroup_v2_materializes_and_tears_down_safely() {
        let dir = cap_tempfile::tempdir(cap_tempfile::ambient_authority()).expect("tempdir");
        // Verify validation rejects path traversal.
        assert!(!host_fs::is_valid_cgroup_leaf("../escape"));
        assert!(!host_fs::is_valid_cgroup_leaf("a/b"));
        assert!(host_fs::is_valid_cgroup_leaf("aspen-alloc-01"));
        let _ = dir;

        // Materialize, reject duplicate leaf (atomic create_dir), fail closed on non-empty
        // teardown, then cleanly tear down once emptied.
        let base = std::env::temp_dir().join(format!("aspen-cg-test-{}", host_fs::now_epoch_millis()));
        let _ = std::fs::remove_dir_all(&base);
        std::fs::create_dir_all(&base).expect("create test base");
        let leaf_path = host_fs::materialize_cgroup_v2(&base, "aspen-leaf-1", Some("100000 100000"), Some(4096))
            .expect("materialize cgroup");
        assert!(leaf_path.join("cpu.max").is_file());
        assert!(leaf_path.join("memory.max").is_file());

        // Second materialize with identical leaf name MUST fail closed (no silent reuse).
        assert!(host_fs::materialize_cgroup_v2(&base, "aspen-leaf-1", None, None).is_err());

        // Extra child inside leaf causes teardown to fail closed (ENOTEMPTY).
        std::fs::write(leaf_path.join("cgroup.procs"), b"1234\n").expect("write extra file");
        assert!(host_fs::teardown_cgroup_v2(&base, "aspen-leaf-1").is_err());

        // Removing extra file allows clean teardown.
        std::fs::remove_file(leaf_path.join("cgroup.procs")).expect("remove extra");
        assert_eq!(host_fs::teardown_cgroup_v2(&base, "aspen-leaf-1").expect("teardown"), true);
        assert!(!leaf_path.exists());

        // Ancestor symlink MUST be rejected fail-closed.
        #[cfg(unix)]
        {
            let real_dir = base.join("real");
            std::fs::create_dir_all(real_dir.join("child")).expect("create real/child");
            let link_dir = base.join("link");
            std::os::unix::fs::symlink(&real_dir, &link_dir).expect("create symlink");
            assert!(host_fs::materialize_cgroup_v2(&link_dir.join("child"), "aspen-leaf-2", None, None).is_err());
        }

        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn compute_agent_rejects_mismatched_offer_host_id() {
        let mut agent = ComputeAgent::new(ComputeAgentConfig::new("aspen1")).expect("agent");
        let sink = BufferedTelemetrySink::new(8);
        let err = agent.tick_publish(1_000, &sink, |now_s| Ok(sample_offer("aspen2", 1, now_s)));
        assert!(err.is_err());
        assert_eq!(agent.metrics().offers_published_total, 0);
    }

    #[test]
    fn publish_compute_offer_atomic_writes_0644_and_rejects_symlinks_and_oversized_payloads() {
        let base = std::env::temp_dir().join(format!(
            "aspen-offer-pub-test-{}-{}",
            std::process::id(),
            host_fs::now_epoch_millis()
        ));
        let _ = std::fs::remove_dir_all(&base);
        std::fs::create_dir_all(&base).expect("create test base");

        // 1. Atomic write into a not-yet-existing nested directory creates regular file with 0644.
        let offer_path = base.join("run/molten/compute-offer.v1.json");
        let payload_v1 = br#"{"schema":"molten.compute.offer.v1","revision":1}"#;
        let written = host_fs::publish_compute_offer_atomic(&offer_path, payload_v1).expect("publish v1");
        assert_eq!(written, payload_v1.len());
        let meta = std::fs::symlink_metadata(&offer_path).expect("offer metadata");
        assert!(meta.is_file() && !meta.file_type().is_symlink());
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            assert_eq!(meta.permissions().mode() & 0o777, 0o644);
            let dir_meta = std::fs::symlink_metadata(base.join("run/molten")).expect("parent dir metadata");
            assert_eq!(dir_meta.permissions().mode() & 0o777, 0o755);
        }
        assert_eq!(std::fs::read(&offer_path).expect("read v1"), payload_v1);

        // 2. Overwrite replaces atomically with zero leftover temp files.
        let payload_v2 = br#"{"schema":"molten.compute.offer.v1","revision":2}"#;
        host_fs::publish_compute_offer_atomic(&offer_path, payload_v2).expect("publish v2");
        assert_eq!(std::fs::read(&offer_path).expect("read v2"), payload_v2);
        let entries: Vec<_> = std::fs::read_dir(base.join("run/molten"))
            .expect("read dir")
            .flatten()
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .collect();
        assert_eq!(entries, vec![String::from("compute-offer.v1.json")]);

        // 3. Empty and >65,536 byte payloads are rejected fail-closed.
        assert!(host_fs::publish_compute_offer_atomic(&offer_path, b"").is_err());
        let oversized = vec![b' '; MAX_COMPUTE_OFFER_PUBLISH_BYTES + 1];
        assert!(host_fs::publish_compute_offer_atomic(&offer_path, &oversized).is_err());

        // 4. Parent-dir traversal '..' and directory targets are rejected fail-closed.
        assert!(host_fs::publish_compute_offer_atomic(&base.join("run/../escape.json"), payload_v1).is_err());
        assert!(host_fs::publish_compute_offer_atomic(&base.join("run/molten"), payload_v1).is_err());

        // 5. Symlink target and symlink ancestor MUST fail closed without modifying victim.
        #[cfg(unix)]
        {
            let victim = base.join("victim.json");
            std::fs::write(&victim, b"ORIGINAL_VICTIM").expect("write victim");
            let sym_target = base.join("offer-symlink.json");
            std::os::unix::fs::symlink(&victim, &sym_target).expect("symlink target");
            assert!(host_fs::publish_compute_offer_atomic(&sym_target, payload_v1).is_err());
            assert_eq!(std::fs::read(&victim).expect("read victim"), b"ORIGINAL_VICTIM");

            let real_dir = base.join("real_dir");
            std::fs::create_dir_all(&real_dir).expect("create real_dir");
            let link_dir = base.join("link_dir");
            std::os::unix::fs::symlink(&real_dir, &link_dir).expect("symlink dir");
            let through_link = link_dir.join("nested/compute-offer.v1.json");
            assert!(host_fs::publish_compute_offer_atomic(&through_link, payload_v1).is_err());
            assert!(!real_dir.join("nested/compute-offer.v1.json").exists());
        }

        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn publish_compute_offer_atomic_preserves_colliding_stage_entries_and_retries() {
        let base = std::env::temp_dir().join(format!(
            "aspen-offer-collide-test-{}-{}",
            std::process::id(),
            host_fs::now_epoch_millis()
        ));
        let _ = std::fs::remove_dir_all(&base);
        std::fs::create_dir_all(&base).expect("create test base");

        let pid = std::process::id();
        let offer_path = base.join("compute-offer.v1.json");
        let payload = br#"{"schema":"molten.compute.offer.v1","revision":7}"#;

        // Pre-populate colliding regular file at seq 0 and colliding symlink at seq 1.
        let collide_file = base.join(format!(".compute-offer.v1.json.tmp-{pid}-0"));
        std::fs::write(&collide_file, b"PREEXISTING_FILE").expect("write collide file");
        let victim = base.join("victim.txt");
        std::fs::write(&victim, b"UNTOUCHED_VICTIM").expect("write victim");
        let collide_link = base.join(format!(".compute-offer.v1.json.tmp-{pid}-1"));
        #[cfg(unix)]
        std::os::unix::fs::symlink(&victim, &collide_link).expect("create collide symlink");
        #[cfg(not(unix))]
        std::fs::write(&collide_link, b"PREEXISTING_SECOND").expect("write collide second");

        // Publisher starting at seq 0 must skip seq 0 and seq 1 without unlinking either, then
        // succeed on seq 2.
        let mut seq = 0_u64;
        let written = host_fs::publish_compute_offer_atomic_with_seq(&offer_path, payload, || {
            let current = seq;
            seq = seq.saturating_add(1);
            current
        })
        .expect("publish after retrying past collisions");
        assert_eq!(written, payload.len());
        assert_eq!(seq, 3);
        assert_eq!(std::fs::read(&offer_path).expect("read published"), payload);
        assert_eq!(std::fs::read(&collide_file).expect("preexisting file preserved"), b"PREEXISTING_FILE");
        #[cfg(unix)]
        {
            let link_meta = std::fs::symlink_metadata(&collide_link).expect("preexisting symlink preserved");
            assert!(link_meta.file_type().is_symlink());
            assert_eq!(std::fs::read(&victim).expect("victim untouched"), b"UNTOUCHED_VICTIM");
        }

        // Exhausting all 16 retry slots fails closed AND never unlinks any pre-existing entry.
        let exhaust_dir = base.join("exhaust");
        std::fs::create_dir_all(&exhaust_dir).expect("create exhaust dir");
        let exhaust_offer = exhaust_dir.join("compute-offer.v1.json");
        for idx in 0..16_u64 {
            let path = exhaust_dir.join(format!(".compute-offer.v1.json.tmp-{pid}-{idx}"));
            std::fs::write(&path, format!("KEEP-{idx}")).expect("write collider");
        }
        let mut exhaust_seq = 0_u64;
        let res = host_fs::publish_compute_offer_atomic_with_seq(&exhaust_offer, payload, || {
            let current = exhaust_seq;
            exhaust_seq = exhaust_seq.saturating_add(1);
            current
        });
        assert!(res.is_err(), "exhausted colliding stage slots must fail closed");
        assert!(!exhaust_offer.exists());
        for idx in 0..16_u64 {
            let path = exhaust_dir.join(format!(".compute-offer.v1.json.tmp-{pid}-{idx}"));
            assert_eq!(std::fs::read_to_string(&path).expect("collider preserved"), format!("KEEP-{idx}"));
        }

        let _ = std::fs::remove_dir_all(&base);
    }
}
