//! Verified tree/commit object storage and bidirectional Git-OID <-> Aspen digest mappings.

use redb::ReadableDatabase;

/// Composite `(repo, git_oid)` key for Git-to-Aspen digest mappings.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct GitOidKey<'a> {
    pub repo: &'a str,
    pub git_oid: &'a str,
}

impl super::cas::AspenRepositoryStore {
    /// Persists a verified [`molten_vcs_core::TreeSnapshot`] into Redb and the CAS.
    pub fn put_tree(
        &self,
        tree: &molten_vcs_core::TreeSnapshot,
    ) -> Result<molten_vcs_core::ContentDigest, super::fault::RepositoryStoreError> {
        tree.verify()?;
        let bytes = serde_json::to_vec(tree).map_err(|err| super::fault::RepositoryStoreError::InvalidData {
            context: "encode TreeSnapshot".to_string(),
            message: err.to_string(),
        })?;
        let _ = self.put_blob(&bytes)?;
        let tx = self.db.begin_write().map_err(|err| super::fault::RepositoryStoreError::Database {
            context: "begin_write put_tree".to_string(),
            message: err.to_string(),
        })?;
        {
            let mut table = tx.open_table(super::schema::TREE_OBJECTS_TABLE).map_err(|err| {
                super::fault::RepositoryStoreError::Database {
                    context: "open TREE_OBJECTS_TABLE".to_string(),
                    message: err.to_string(),
                }
            })?;
            table.insert(tree.digest.as_str(), bytes.as_slice()).map_err(|err| {
                super::fault::RepositoryStoreError::Database {
                    context: "insert TreeSnapshot".to_string(),
                    message: err.to_string(),
                }
            })?;
        }
        tx.commit().map_err(|err| super::fault::RepositoryStoreError::Database {
            context: "commit put_tree".to_string(),
            message: err.to_string(),
        })?;
        debug_assert!(!bytes.is_empty());
        debug_assert!(!tree.digest.as_str().is_empty());
        Ok(tree.digest.clone())
    }

    /// Loads and integrity-verifies a [`molten_vcs_core::TreeSnapshot`] by canonical `tree_digest`.
    pub fn get_tree(
        &self,
        tree_digest: &molten_vcs_core::ContentDigest,
    ) -> Result<molten_vcs_core::TreeSnapshot, super::fault::RepositoryStoreError> {
        let tx = self.db.begin_read().map_err(|err| super::fault::RepositoryStoreError::Database {
            context: "begin_read get_tree".to_string(),
            message: err.to_string(),
        })?;
        let table = tx.open_table(super::schema::TREE_OBJECTS_TABLE).map_err(|err| {
            super::fault::RepositoryStoreError::Database {
                context: "open TREE_OBJECTS_TABLE".to_string(),
                message: err.to_string(),
            }
        })?;
        let Some(guard) =
            table.get(tree_digest.as_str()).map_err(|err| super::fault::RepositoryStoreError::Database {
                context: "get TreeSnapshot".to_string(),
                message: err.to_string(),
            })?
        else {
            return Err(super::fault::RepositoryStoreError::ObjectNotFound {
                object_kind: "tree",
                digest: tree_digest.to_string(),
            });
        };
        let tree: molten_vcs_core::TreeSnapshot =
            serde_json::from_slice(guard.value()).map_err(|err| super::fault::RepositoryStoreError::InvalidData {
                context: "decode TreeSnapshot".to_string(),
                message: err.to_string(),
            })?;
        tree.verify()?;
        if &tree.digest != tree_digest {
            return Err(super::fault::RepositoryStoreError::IntegrityMismatch {
                object_kind: "tree",
                expected: tree_digest.clone(),
                actual: tree.digest,
            });
        }
        debug_assert_eq!(&tree.digest, tree_digest);
        debug_assert!(!tree.digest.as_str().is_empty());
        Ok(tree)
    }

    /// Persists a verified [`molten_vcs_core::CommitRecord`] into Redb and the CAS.
    pub fn put_commit(
        &self,
        commit: &molten_vcs_core::CommitRecord,
    ) -> Result<molten_vcs_core::ContentDigest, super::fault::RepositoryStoreError> {
        commit.verify()?;
        let bytes = serde_json::to_vec(commit).map_err(|err| super::fault::RepositoryStoreError::InvalidData {
            context: "encode CommitRecord".to_string(),
            message: err.to_string(),
        })?;
        let _ = self.put_blob(&bytes)?;
        let tx = self.db.begin_write().map_err(|err| super::fault::RepositoryStoreError::Database {
            context: "begin_write put_commit".to_string(),
            message: err.to_string(),
        })?;
        {
            let mut table = tx.open_table(super::schema::COMMIT_OBJECTS_TABLE).map_err(|err| {
                super::fault::RepositoryStoreError::Database {
                    context: "open COMMIT_OBJECTS_TABLE".to_string(),
                    message: err.to_string(),
                }
            })?;
            table.insert(commit.commit_digest.as_str(), bytes.as_slice()).map_err(|err| {
                super::fault::RepositoryStoreError::Database {
                    context: "insert CommitRecord".to_string(),
                    message: err.to_string(),
                }
            })?;
        }
        tx.commit().map_err(|err| super::fault::RepositoryStoreError::Database {
            context: "commit put_commit".to_string(),
            message: err.to_string(),
        })?;
        debug_assert!(!bytes.is_empty());
        debug_assert!(!commit.commit_digest.as_str().is_empty());
        Ok(commit.commit_digest.clone())
    }

    /// Loads and integrity-verifies a [`molten_vcs_core::CommitRecord`] by canonical
    /// `commit_digest`.
    pub fn get_commit(
        &self,
        commit_digest: &molten_vcs_core::ContentDigest,
    ) -> Result<molten_vcs_core::CommitRecord, super::fault::RepositoryStoreError> {
        let tx = self.db.begin_read().map_err(|err| super::fault::RepositoryStoreError::Database {
            context: "begin_read get_commit".to_string(),
            message: err.to_string(),
        })?;
        let table = tx.open_table(super::schema::COMMIT_OBJECTS_TABLE).map_err(|err| {
            super::fault::RepositoryStoreError::Database {
                context: "open COMMIT_OBJECTS_TABLE".to_string(),
                message: err.to_string(),
            }
        })?;
        let Some(guard) =
            table.get(commit_digest.as_str()).map_err(|err| super::fault::RepositoryStoreError::Database {
                context: "get CommitRecord".to_string(),
                message: err.to_string(),
            })?
        else {
            return Err(super::fault::RepositoryStoreError::ObjectNotFound {
                object_kind: "commit",
                digest: commit_digest.to_string(),
            });
        };
        let commit: molten_vcs_core::CommitRecord =
            serde_json::from_slice(guard.value()).map_err(|err| super::fault::RepositoryStoreError::InvalidData {
                context: "decode CommitRecord".to_string(),
                message: err.to_string(),
            })?;
        commit.verify()?;
        if &commit.commit_digest != commit_digest {
            return Err(super::fault::RepositoryStoreError::IntegrityMismatch {
                object_kind: "commit",
                expected: commit_digest.clone(),
                actual: commit.commit_digest,
            });
        }
        debug_assert_eq!(&commit.commit_digest, commit_digest);
        debug_assert!(!commit.commit_digest.as_str().is_empty());
        Ok(commit)
    }

    /// Records a bidirectional Git-OID <-> Aspen-`ContentDigest` mapping for `key`.
    pub fn record_git_mapping(
        &self,
        key: GitOidKey<'_>,
        aspen_digest: &molten_vcs_core::ContentDigest,
    ) -> Result<(), super::fault::RepositoryStoreError> {
        molten_vcs_core::validate_repo_name(key.repo)?;
        molten_vcs_core::validate_git_oid(key.git_oid)?;
        let git_key = format!("{}\0{}", key.repo, key.git_oid);
        let aspen_key = format!("{}\0{}", key.repo, aspen_digest.as_str());
        let tx = self.db.begin_write().map_err(|err| super::fault::RepositoryStoreError::Database {
            context: "begin_write record_git_mapping".to_string(),
            message: err.to_string(),
        })?;
        {
            let mut g2a = tx.open_table(super::schema::GIT_TO_ASPEN_TABLE).map_err(|err| {
                super::fault::RepositoryStoreError::Database {
                    context: "open GIT_TO_ASPEN_TABLE".to_string(),
                    message: err.to_string(),
                }
            })?;
            let mut a2g = tx.open_table(super::schema::ASPEN_TO_GIT_TABLE).map_err(|err| {
                super::fault::RepositoryStoreError::Database {
                    context: "open ASPEN_TO_GIT_TABLE".to_string(),
                    message: err.to_string(),
                }
            })?;
            g2a.insert(git_key.as_str(), aspen_digest.as_str()).map_err(|err| {
                super::fault::RepositoryStoreError::Database {
                    context: "insert GIT_TO_ASPEN_TABLE".to_string(),
                    message: err.to_string(),
                }
            })?;
            a2g.insert(aspen_key.as_str(), key.git_oid).map_err(|err| {
                super::fault::RepositoryStoreError::Database {
                    context: "insert ASPEN_TO_GIT_TABLE".to_string(),
                    message: err.to_string(),
                }
            })?;
        }
        tx.commit().map_err(|err| super::fault::RepositoryStoreError::Database {
            context: "commit record_git_mapping".to_string(),
            message: err.to_string(),
        })?;
        debug_assert!(git_key.contains('\0'));
        debug_assert!(aspen_key.contains('\0'));
        Ok(())
    }

    /// Looks up the Aspen [`molten_vcs_core::ContentDigest`] mapped to `key`.
    pub fn lookup_aspen_by_git(
        &self,
        key: GitOidKey<'_>,
    ) -> Result<Option<molten_vcs_core::ContentDigest>, super::fault::RepositoryStoreError> {
        let lookup_key = format!("{}\0{}", key.repo, key.git_oid);
        let tx = self.db.begin_read().map_err(|err| super::fault::RepositoryStoreError::Database {
            context: "begin_read lookup_aspen_by_git".to_string(),
            message: err.to_string(),
        })?;
        let table = tx.open_table(super::schema::GIT_TO_ASPEN_TABLE).map_err(|err| {
            super::fault::RepositoryStoreError::Database {
                context: "open GIT_TO_ASPEN_TABLE".to_string(),
                message: err.to_string(),
            }
        })?;
        debug_assert!(!lookup_key.is_empty());
        debug_assert!(lookup_key.contains('\0'));
        match table.get(lookup_key.as_str()).map_err(|err| super::fault::RepositoryStoreError::Database {
            context: "get GIT_TO_ASPEN_TABLE".to_string(),
            message: err.to_string(),
        })? {
            Some(guard) => Ok(Some(molten_vcs_core::ContentDigest::parse(guard.value())?)),
            None => Ok(None),
        }
    }

    /// Looks up the Git OID mapped to `(repo, aspen_digest)`.
    pub fn lookup_git_by_aspen(
        &self,
        repo: &str,
        aspen_digest: &molten_vcs_core::ContentDigest,
    ) -> Result<Option<String>, super::fault::RepositoryStoreError> {
        let key = format!("{repo}\0{}", aspen_digest.as_str());
        let tx = self.db.begin_read().map_err(|err| super::fault::RepositoryStoreError::Database {
            context: "begin_read lookup_git_by_aspen".to_string(),
            message: err.to_string(),
        })?;
        let table = tx.open_table(super::schema::ASPEN_TO_GIT_TABLE).map_err(|err| {
            super::fault::RepositoryStoreError::Database {
                context: "open ASPEN_TO_GIT_TABLE".to_string(),
                message: err.to_string(),
            }
        })?;
        debug_assert!(!key.is_empty());
        debug_assert!(key.contains('\0'));
        Ok(table
            .get(key.as_str())
            .map_err(|err| super::fault::RepositoryStoreError::Database {
                context: "get ASPEN_TO_GIT_TABLE".to_string(),
                message: err.to_string(),
            })?
            .map(|guard| guard.value().to_string()))
    }
}
