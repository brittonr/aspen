//! Strictly read-only capability-rooted view over an Aspen node state root.
//!
//! [`NodeStateView`] exposes inspection and bounded read operations only. It carries zero write,
//! create, publish, remove, or lock APIs and never opens directories for creation, guaranteeing
//! `status` and operator inspection succeed against read-only (`0o555`) state roots with zero
//! filesystem writes.
// r[impl molten.operator_workflow.consolidated_cli_and_readonly_status]

/// Immutable metadata entry returned by [`NamespaceReadView::list_entries`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReadonlyEntrySummary {
    pub name: String,
    pub path: String,
    pub kind: molten_node_host::node_state::EntryKind,
}

/// Summary of an Aspen state root computed strictly read-only without creating any directories or
/// files.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NodeStateSummary {
    pub present_namespaces: Vec<molten_node_host::node_state::NamespaceKind>,
    pub namespace_entry_counts: std::collections::BTreeMap<String, u64>,
    pub has_config: bool,
    pub has_startup_receipt: bool,
    pub has_shutdown_receipt: bool,
}

/// Strictly read-only view over one existing node-state namespace.
///
/// Holds the underlying [`Scope`] privately and exposes zero mutating methods.
// r[impl molten.operator_workflow.consolidated_cli_and_readonly_status]
#[derive(Debug)]
pub struct NamespaceReadView {
    scope: molten_node_host::node_state::Scope,
}

impl NamespaceReadView {
    /// Return the namespace kind represented by this read-only view.
    #[must_use]
    pub fn kind(&self) -> molten_node_host::node_state::NamespaceKind {
        self.scope.kind()
    }

    /// Return whether `path` exists inside this namespace without creating any directory.
    ///
    /// # Errors
    /// Returns a host error if reading directory metadata fails.
    pub fn try_exists(
        &self,
        path: &molten_node_host::node_state::RelativePath,
    ) -> molten_node_host::error::Result<bool> {
        self.scope.try_exists(path)
    }

    /// Observe the entry kind of `path` inside this namespace without creating any directory.
    ///
    /// # Errors
    /// Returns a host error if reading directory metadata fails.
    pub fn entry_kind(
        &self,
        path: &molten_node_host::node_state::RelativePath,
    ) -> molten_node_host::error::Result<Option<molten_node_host::node_state::EntryKind>> {
        self.scope.entry_kind(path)
    }

    /// Read a regular file inside this namespace up to `max_bytes`.
    ///
    /// # Errors
    /// Returns a host error if the file is missing, non-regular, or exceeds `max_bytes`.
    pub fn read_bounded(
        &self,
        path: &molten_node_host::node_state::RelativePath,
        max_bytes: u64,
    ) -> molten_node_host::error::Result<Vec<u8>> {
        self.scope.read(path, max_bytes)
    }

    /// Read a UTF-8 regular file inside this namespace up to `max_bytes`.
    ///
    /// # Errors
    /// Returns a host error if the file is missing, non-UTF-8, or exceeds `max_bytes`.
    pub fn read_to_string_bounded(
        &self,
        path: &molten_node_host::node_state::RelativePath,
        max_bytes: u64,
    ) -> molten_node_host::error::Result<String> {
        self.scope.read_to_string(path, max_bytes)
    }

    /// List entries inside this namespace in deterministic sorted order.
    ///
    /// # Errors
    /// Returns a host error if enumerating the namespace directory fails.
    pub fn list_entries(&self) -> molten_node_host::error::Result<Vec<ReadonlyEntrySummary>> {
        let mut entries = self
            .scope
            .list_entries()?
            .into_iter()
            .map(|entry| ReadonlyEntrySummary {
                name: entry.name,
                path: entry.path.display().to_string(),
                kind: entry.kind,
            })
            .collect::<Vec<_>>();
        entries.sort_by(|left, right| left.name.cmp(&right.name));
        Ok(entries)
    }
}

/// Strictly read-only handle over an existing Aspen node state root.
///
/// Mutation is impossible by construction: `root` is private and no mutating methods exist on
/// `NodeStateView`.
///
/// Direct construction of the private field fails at compile time:
/// ```compile_fail,E0451
/// use molten_authority_shell::state_view::NodeStateView;
/// fn cannot_forge(root: molten_node_host::node_state::DirectoryRoot) -> NodeStateView {
///     NodeStateView { root }
/// }
/// ```
///
/// Attempting to call any write/mutation method on `NodeStateView` fails at compile time:
/// ```compile_fail,E0599
/// use molten_authority_shell::state_view::NodeStateView;
/// use molten_node_host::node_state::RelativePath;
/// fn cannot_mutate(view: &NodeStateView) {
///     let path = RelativePath::parse("receipts/probe.txt").unwrap();
///     let _ = view.write(&path, b"forbidden");
/// }
/// ```
///
/// Attempting to publish or delete files through `NodeStateView` fails at compile time:
/// ```compile_fail,E0599
/// use molten_authority_shell::state_view::NodeStateView;
/// use molten_node_host::node_state::RelativePath;
/// fn cannot_remove(view: &NodeStateView) {
///     let path = RelativePath::parse("receipts/probe.txt").unwrap();
///     let _ = view.remove_regular_file(&path);
/// }
/// ```
// r[impl molten.operator_workflow.consolidated_cli_and_readonly_status]
// r[verify molten.operator_workflow.consolidated_cli_and_readonly_status]
#[derive(Debug, Clone)]
pub struct NodeStateView {
    root: molten_node_host::node_state::DirectoryRoot,
}

impl NodeStateView {
    /// Open an existing node state directory strictly read-only without creating missing
    /// directories or writing any files.
    ///
    /// # Errors
    /// Returns a host error if `path` does not exist, is a symlink, or is not a directory.
    pub fn open_existing(path: &std::path::Path) -> molten_node_host::error::Result<Self> {
        Ok(Self {
            root: molten_node_host::node_state::DirectoryRoot::open_existing(path)?,
        })
    }

    /// Wrap an already-opened [`DirectoryRoot`] in a strictly read-only view.
    #[must_use]
    pub fn from_root(root: molten_node_host::node_state::DirectoryRoot) -> Self {
        Self { root }
    }

    /// Return whether `path` exists relative to this state root.
    ///
    /// # Errors
    /// Returns a host error if inspecting metadata fails.
    pub fn try_exists(
        &self,
        path: &molten_node_host::node_state::RelativePath,
    ) -> molten_node_host::error::Result<bool> {
        self.root.try_exists(path)
    }

    /// Observe the entry kind of `path` relative to this state root.
    ///
    /// # Errors
    /// Returns a host error if inspecting metadata fails.
    pub fn entry_kind(
        &self,
        path: &molten_node_host::node_state::RelativePath,
    ) -> molten_node_host::error::Result<Option<molten_node_host::node_state::EntryKind>> {
        self.root.entry_kind(path)
    }

    /// Read a regular file relative to this state root up to `max_bytes`.
    ///
    /// # Errors
    /// Returns a host error if the file is missing, non-regular, or exceeds `max_bytes`.
    pub fn read_bounded(
        &self,
        path: &molten_node_host::node_state::RelativePath,
        max_bytes: u64,
    ) -> molten_node_host::error::Result<Vec<u8>> {
        self.root.read(path, max_bytes)
    }

    /// Read a UTF-8 regular file relative to this state root up to `max_bytes`.
    ///
    /// # Errors
    /// Returns a host error if the file is missing, non-UTF-8, or exceeds `max_bytes`.
    pub fn read_to_string_bounded(
        &self,
        path: &molten_node_host::node_state::RelativePath,
        max_bytes: u64,
    ) -> molten_node_host::error::Result<String> {
        self.root.read_to_string(path, max_bytes)
    }

    /// Inspect an optional existing namespace without creating any directory on disk.
    ///
    /// # Errors
    /// Returns a host error if the namespace path exists as a non-directory or cannot be opened.
    pub fn inspect_namespace(
        &self,
        kind: molten_node_host::node_state::NamespaceKind,
    ) -> molten_node_host::error::Result<Option<NamespaceReadView>> {
        Ok(self.root.existing_namespace(kind)?.map(|scope| NamespaceReadView { scope }))
    }

    /// Produce a deterministic read-only summary of namespaces and lifecycle receipts present in
    /// this state root, performing zero writes even on read-only (`0o555`) directories.
    ///
    /// # Errors
    /// Returns a host error if reading existing directory metadata fails.
    pub fn inspect_summary(&self) -> molten_node_host::error::Result<NodeStateSummary> {
        let mut observed = Vec::with_capacity(molten_node_host::node_state::NamespaceKind::ALL.len());
        for kind in molten_node_host::node_state::NamespaceKind::ALL {
            if let Some(ns) = self.inspect_namespace(kind)? {
                let count = u64::try_from(ns.list_entries()?.len()).map_err(|_| {
                    molten_node_host::error::Failure::invalid_harness("namespace entry count exceeds u64")
                })?;
                observed.push((kind, count));
            }
        }
        let namespace_entry_counts: std::collections::BTreeMap<String, u64> =
            observed.iter().map(|(kind, count)| (String::from(kind.as_str()), *count)).collect();
        let present_namespaces: Vec<molten_node_host::node_state::NamespaceKind> =
            observed.into_iter().map(|(kind, _)| kind).collect();
        let has_config = self
            .try_exists(&molten_node_host::node_state::RelativePath::parse("config/node-config.preserves")?)?
            || self.try_exists(&molten_node_host::node_state::RelativePath::parse("node-config.preserves")?)?;
        let has_startup_receipt = self
            .try_exists(&molten_node_host::node_state::RelativePath::parse("receipts/startup.preserves")?)?
            || self.try_exists(&molten_node_host::node_state::RelativePath::parse(
                "receipts/dev-ephemeral-startup-receipt-v1.preserves",
            )?)?;
        let has_shutdown_receipt =
            self.try_exists(&molten_node_host::node_state::RelativePath::parse("receipts/shutdown.preserves")?)?;
        debug_assert_eq!(present_namespaces.len(), namespace_entry_counts.len());
        debug_assert!(present_namespaces.len() <= molten_node_host::node_state::NamespaceKind::ALL.len());
        Ok(NodeStateSummary {
            present_namespaces,
            namespace_entry_counts,
            has_config,
            has_startup_receipt,
            has_shutdown_receipt,
        })
    }
}
