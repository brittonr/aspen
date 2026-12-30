//! Canonical delivery idempotency, deduplication window, and publication-intent shell.

#![forbid(unsafe_code)]
#![cfg_attr(molten_nightly, feature(register_tool))]
#![cfg_attr(molten_nightly, register_tool(tigerstyle))]

use redb::ReadableDatabase;
use redb::ReadableTable;

mod codec;
mod decisions;
#[path = "store.rs"]
mod ledger;
mod model;
mod outbox;
#[path = "check.rs"]
mod probe;
mod sync;

pub mod world_replication {
    pub use crate::sync::*;
}

pub use self::codec::*;
use self::decisions::*;
use self::ledger::*;
pub use self::model::*;
pub use self::outbox::*;
pub use self::probe::*;
pub use self::sync::*;

#[cfg(test)]
pub(crate) mod test_support {
    pub(crate) struct ProcessWorkspace {
        _temp_dir: tempfile::TempDir,
        state_path: std::path::PathBuf,
    }

    impl std::ops::Deref for ProcessWorkspace {
        type Target = std::path::Path;

        fn deref(&self) -> &Self::Target {
            &self.state_path
        }
    }

    impl AsRef<std::path::Path> for ProcessWorkspace {
        fn as_ref(&self) -> &std::path::Path {
            &self.state_path
        }
    }

    pub(crate) fn process_workspace(logical_label: &str) -> std::io::Result<ProcessWorkspace> {
        let temp_dir = tempfile::Builder::new().prefix(logical_label).tempdir()?;
        let state_path = temp_dir.path().join("state");
        std::fs::create_dir(&state_path)?;
        Ok(ProcessWorkspace {
            _temp_dir: temp_dir,
            state_path,
        })
    }
}

#[cfg(test)]
mod tests;
