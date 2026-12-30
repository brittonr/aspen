//! Production cryptographic identity adapter shells and canonical evidence.

#![forbid(unsafe_code)]
#![cfg_attr(molten_nightly, feature(register_tool))]
#![cfg_attr(molten_nightly, register_tool(tigerstyle))]

mod artifact_auth;
mod canonical;
#[path = "file/adapter/mod.rs"]
mod file_adapter;
#[path = "hybrid_pq/mod.rs"]
mod kex;

pub mod hybrid_pq {
    pub use crate::kex::*;
}
mod integration;
mod tpm2;

pub use artifact_auth::*;
pub use canonical::*;
pub use file_adapter::*;
pub use integration::*;
pub use kex::*;
pub use molten_core::fabric_crypto_identity::*;
pub use tpm2::*;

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
