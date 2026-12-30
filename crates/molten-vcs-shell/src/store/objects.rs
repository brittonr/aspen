//! Verified tree/commit object storage and bidirectional Git-OID <-> Aspen digest mappings.

use redb::ReadableDatabase;

impl super::cas::AspenVcsStore {
    /// Persists a verified [`molten_vcs_core::VcsTree`] into Redb and the CAS.
    pub fn put_tree(
        &self,
        tree: &molten_vcs_core::VcsTree,
    ) -> Result<molten_vcs_core::VcsDigest, super::error::VcsStoreError> {
        tree.verify()?;
        let bytes = serde_json::to_vec(tree).map_err(|err| super::error::VcsStoreError::InvalidData {
            context: "encode VcsTree".to_string(),
            message: err.to_string(),
        })?;
        let _ = self.put_blob(&bytes)?;
        let tx = self.db.begin_write().map_err(|err| super::error::VcsStoreError::Database {
            context: "begin_write put_tree".to_string(),
            message: err.to_string(),
        })?;
        {
            let mut table = tx.open_table(super::schema::TREE_OBJECTS_TABLE).map_err(|err| {
                super::error::VcsStoreError::Database {
                    context: "open TREE_OBJECTS_TABLE".to_string(),
                    message: err.to_string(),
                }
            })?;
            table.insert(tree.digest.as_str(), bytes.as_slice()).map_err(|err| {
                super::error::VcsStoreError::Database {
                    context: "insert VcsTree".to_string(),
                    message: err.to_string(),
                }
            })?;
        }
        tx.commit().map_err(|err| super::error::VcsStoreError::Database {
            context: "commit put_tree".to_string(),
            message: err.to_string(),
        })?;
        Ok(tree.digest.clone())
    }

    /// Loads and integrity-verifies a [`molten_vcs_core::VcsTree`] by canonical `tree_digest`.
    pub fn get_tree(
        &self,
        tree_digest: &molten_vcs_core::VcsDigest,
    ) -> Result<molten_vcs_core::VcsTree, super::error::VcsStoreError> {
        let tx = self.db.begin_read().map_err(|err| super::error::VcsStoreError::Database {
            context: "begin_read get_tree".to_string(),
            message: err.to_string(),
        })?;
        let table =
            tx.open_table(super::schema::TREE_OBJECTS_TABLE)
                .map_err(|err| super::error::VcsStoreError::Database {
                    context: "open TREE_OBJECTS_TABLE".to_string(),
                    message: err.to_string(),
                })?;
        let Some(guard) = table.get(tree_digest.as_str()).map_err(|err| super::error::VcsStoreError::Database {
            context: "get VcsTree".to_string(),
            message: err.to_string(),
        })?
        else {
            return Err(super::error::VcsStoreError::ObjectNotFound {
                object_kind: "tree",
                digest: tree_digest.to_string(),
            });
        };
        let tree: molten_vcs_core::VcsTree =
            serde_json::from_slice(guard.value()).map_err(|err| super::error::VcsStoreError::InvalidData {
                context: "decode VcsTree".to_string(),
                message: err.to_string(),
            })?;
        tree.verify()?;
        if &tree.digest != tree_digest {
            return Err(super::error::VcsStoreError::IntegrityMismatch {
                object_kind: "tree",
                expected: tree_digest.clone(),
                actual: tree.digest,
            });
        }
        Ok(tree)
    }

    /// Persists a verified [`molten_vcs_core::VcsCommit`] into Redb and the CAS.
    pub fn put_commit(
        &self,
        commit: &molten_vcs_core::VcsCommit,
    ) -> Result<molten_vcs_core::VcsDigest, super::error::VcsStoreError> {
        commit.verify()?;
        let bytes = serde_json::to_vec(commit).map_err(|err| super::error::VcsStoreError::InvalidData {
            context: "encode VcsCommit".to_string(),
            message: err.to_string(),
        })?;
        let _ = self.put_blob(&bytes)?;
        let tx = self.db.begin_write().map_err(|err| super::error::VcsStoreError::Database {
            context: "begin_write put_commit".to_string(),
            message: err.to_string(),
        })?;
        {
            let mut table = tx.open_table(super::schema::COMMIT_OBJECTS_TABLE).map_err(|err| {
                super::error::VcsStoreError::Database {
                    context: "open COMMIT_OBJECTS_TABLE".to_string(),
                    message: err.to_string(),
                }
            })?;
            table.insert(commit.commit_digest.as_str(), bytes.as_slice()).map_err(|err| {
                super::error::VcsStoreError::Database {
                    context: "insert VcsCommit".to_string(),
                    message: err.to_string(),
                }
            })?;
        }
        tx.commit().map_err(|err| super::error::VcsStoreError::Database {
            context: "commit put_commit".to_string(),
            message: err.to_string(),
        })?;
        Ok(commit.commit_digest.clone())
    }

    /// Loads and integrity-verifies a [`molten_vcs_core::VcsCommit`] by canonical `commit_digest`.
    pub fn get_commit(
        &self,
        commit_digest: &molten_vcs_core::VcsDigest,
    ) -> Result<molten_vcs_core::VcsCommit, super::error::VcsStoreError> {
        let tx = self.db.begin_read().map_err(|err| super::error::VcsStoreError::Database {
            context: "begin_read get_commit".to_string(),
            message: err.to_string(),
        })?;
        let table = tx.open_table(super::schema::COMMIT_OBJECTS_TABLE).map_err(|err| {
            super::error::VcsStoreError::Database {
                context: "open COMMIT_OBJECTS_TABLE".to_string(),
                message: err.to_string(),
            }
        })?;
        let Some(guard) = table.get(commit_digest.as_str()).map_err(|err| super::error::VcsStoreError::Database {
            context: "get VcsCommit".to_string(),
            message: err.to_string(),
        })?
        else {
            return Err(super::error::VcsStoreError::ObjectNotFound {
                object_kind: "commit",
                digest: commit_digest.to_string(),
            });
        };
        let commit: molten_vcs_core::VcsCommit =
            serde_json::from_slice(guard.value()).map_err(|err| super::error::VcsStoreError::InvalidData {
                context: "decode VcsCommit".to_string(),
                message: err.to_string(),
            })?;
        commit.verify()?;
        if &commit.commit_digest != commit_digest {
            return Err(super::error::VcsStoreError::IntegrityMismatch {
                object_kind: "commit",
                expected: commit_digest.clone(),
                actual: commit.commit_digest,
            });
        }
        Ok(commit)
    }

    /// Records a bidirectional Git-OID <-> Aspen-`VcsDigest` mapping for `repo`.
    pub fn record_git_mapping(
        &self,
        repo: &str,
        git_oid: &str,
        aspen_digest: &molten_vcs_core::VcsDigest,
    ) -> Result<(), super::error::VcsStoreError> {
        molten_vcs_core::validate_repo_name(repo)?;
        molten_vcs_core::validate_git_oid(git_oid)?;
        let git_key = format!("{repo}\0{git_oid}");
        let aspen_key = format!("{repo}\0{}", aspen_digest.as_str());
        let tx = self.db.begin_write().map_err(|err| super::error::VcsStoreError::Database {
            context: "begin_write record_git_mapping".to_string(),
            message: err.to_string(),
        })?;
        {
            let mut g2a = tx.open_table(super::schema::GIT_TO_ASPEN_TABLE).map_err(|err| {
                super::error::VcsStoreError::Database {
                    context: "open GIT_TO_ASPEN_TABLE".to_string(),
                    message: err.to_string(),
                }
            })?;
            let mut a2g = tx.open_table(super::schema::ASPEN_TO_GIT_TABLE).map_err(|err| {
                super::error::VcsStoreError::Database {
                    context: "open ASPEN_TO_GIT_TABLE".to_string(),
                    message: err.to_string(),
                }
            })?;
            g2a.insert(git_key.as_str(), aspen_digest.as_str()).map_err(|err| {
                super::error::VcsStoreError::Database {
                    context: "insert GIT_TO_ASPEN_TABLE".to_string(),
                    message: err.to_string(),
                }
            })?;
            a2g.insert(aspen_key.as_str(), git_oid).map_err(|err| super::error::VcsStoreError::Database {
                context: "insert ASPEN_TO_GIT_TABLE".to_string(),
                message: err.to_string(),
            })?;
        }
        tx.commit().map_err(|err| super::error::VcsStoreError::Database {
            context: "commit record_git_mapping".to_string(),
            message: err.to_string(),
        })?;
        Ok(())
    }

    /// Looks up the Aspen [`molten_vcs_core::VcsDigest`] mapped to `(repo, git_oid)`.
    pub fn lookup_aspen_by_git(
        &self,
        repo: &str,
        git_oid: &str,
    ) -> Result<Option<molten_vcs_core::VcsDigest>, super::error::VcsStoreError> {
        let key = format!("{repo}\0{git_oid}");
        let tx = self.db.begin_read().map_err(|err| super::error::VcsStoreError::Database {
            context: "begin_read lookup_aspen_by_git".to_string(),
            message: err.to_string(),
        })?;
        let table =
            tx.open_table(super::schema::GIT_TO_ASPEN_TABLE)
                .map_err(|err| super::error::VcsStoreError::Database {
                    context: "open GIT_TO_ASPEN_TABLE".to_string(),
                    message: err.to_string(),
                })?;
        match table.get(key.as_str()).map_err(|err| super::error::VcsStoreError::Database {
            context: "get GIT_TO_ASPEN_TABLE".to_string(),
            message: err.to_string(),
        })? {
            Some(guard) => Ok(Some(molten_vcs_core::VcsDigest::parse(guard.value())?)),
            None => Ok(None),
        }
    }

    /// Looks up the Git OID mapped to `(repo, aspen_digest)`.
    pub fn lookup_git_by_aspen(
        &self,
        repo: &str,
        aspen_digest: &molten_vcs_core::VcsDigest,
    ) -> Result<Option<String>, super::error::VcsStoreError> {
        let key = format!("{repo}\0{}", aspen_digest.as_str());
        let tx = self.db.begin_read().map_err(|err| super::error::VcsStoreError::Database {
            context: "begin_read lookup_git_by_aspen".to_string(),
            message: err.to_string(),
        })?;
        let table =
            tx.open_table(super::schema::ASPEN_TO_GIT_TABLE)
                .map_err(|err| super::error::VcsStoreError::Database {
                    context: "open ASPEN_TO_GIT_TABLE".to_string(),
                    message: err.to_string(),
                })?;
        Ok(table
            .get(key.as_str())
            .map_err(|err| super::error::VcsStoreError::Database {
                context: "get ASPEN_TO_GIT_TABLE".to_string(),
                message: err.to_string(),
            })?
            .map(|guard| guard.value().to_string()))
    }
}
