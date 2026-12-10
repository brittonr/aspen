type Kind = super::paths::Kind;
type Locator = super::paths::Locator;
type Path = std::path::Path;
type Result<T> = crate::error::Result<T>;
type StorageRoot = super::ops::StorageRoot;

macro_rules! typed_root {
    ($name:ident, $kind:expr) => {
        pub struct $name {
            root: StorageRoot,
        }

        impl std::fmt::Debug for $name {
            fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                formatter.debug_tuple(stringify!($name)).field(&self.root.kind()).finish()
            }
        }

        impl $name {
            pub fn open(path: &Path) -> Result<Self> {
                Ok(Self {
                    root: StorageRoot::open($kind, path)?,
                })
            }

            pub fn open_existing(path: &Path) -> Result<Self> {
                Ok(Self {
                    root: StorageRoot::open_existing($kind, path)?,
                })
            }

            pub fn root(&self) -> &StorageRoot {
                &self.root
            }
        }
    };
}

typed_root!(ArtifactStoreRoot, Kind::Artifact);
typed_root!(ChunkStoreRoot, Kind::Chunk);
typed_root!(RetentionStoreRoot, Kind::Retention);
typed_root!(DataspaceStoreRoot, Kind::Dataspace);
typed_root!(ExchangeStoreRoot, Kind::Exchange);
typed_root!(LedgerStoreRoot, Kind::Ledger);
typed_root!(DeliveryStoreRoot, Kind::Delivery);
typed_root!(DurableStoreRoot, Kind::Durable);
typed_root!(UpgradeStoreRoot, Kind::Upgrade);

impl ArtifactStoreRoot {
    pub(crate) fn from_dir(dir: cap_std::fs::Dir) -> Self {
        Self {
            root: StorageRoot::from_dir(Kind::Artifact, dir),
        }
    }
}

impl ChunkStoreRoot {
    pub(crate) fn from_dir(dir: cap_std::fs::Dir) -> Self {
        Self {
            root: StorageRoot::from_dir(Kind::Chunk, dir),
        }
    }

    #[doc(hidden)]
    pub fn open_artifact_chunks(parent: &ArtifactStoreRoot) -> Result<Self> {
        Ok(Self {
            root: parent.root().open_subdir(Kind::Chunk, &Locator::parse("chunks")?)?,
        })
    }
}

impl LedgerStoreRoot {
    pub(crate) fn from_dir(dir: cap_std::fs::Dir) -> Self {
        Self {
            root: StorageRoot::from_dir(Kind::Ledger, dir),
        }
    }
}

impl DeliveryStoreRoot {
    pub(crate) fn from_dir(dir: cap_std::fs::Dir) -> Self {
        Self {
            root: StorageRoot::from_dir(Kind::Delivery, dir),
        }
    }
}

impl DurableStoreRoot {
    /// Derive a durable database capability without reopening an ambient path.
    pub fn from_ledger(parent: &LedgerStoreRoot, path: &Locator) -> Result<Self> {
        Ok(Self {
            root: parent.root().open_subdir(Kind::Durable, path)?,
        })
    }
}

impl RetentionStoreRoot {
    #[doc(hidden)]
    pub fn share_chunk_state(parent: &ChunkStoreRoot) -> Result<Self> {
        Ok(Self {
            root: parent.root().share_authority_as(Kind::Retention)?,
        })
    }

    #[doc(hidden)]
    pub fn open_bundle_state(parent: &ArtifactStoreRoot) -> Result<Self> {
        Ok(Self {
            root: parent.root().open_subdir(Kind::Retention, &Locator::parse("state")?)?,
        })
    }
}

impl ExchangeStoreRoot {
    #[doc(hidden)]
    pub fn open_chunk_subdir(parent: &ChunkStoreRoot, path: &Locator) -> Result<Self> {
        Ok(Self {
            root: parent.root().open_subdir(Kind::Exchange, path)?,
        })
    }
}
