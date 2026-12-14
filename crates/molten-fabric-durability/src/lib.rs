//! Canonical durable-state artifacts and adapter shells.
//!
//! Pure transition laws are owned by `molten-core`; this crate adds canonical
//! Preserves/BLAKE3 evidence plus capability-rooted Redb and deterministic
//! adapter shells.

#![forbid(unsafe_code)]
#![cfg_attr(molten_nightly, feature(register_tool))]
#![cfg_attr(molten_nightly, register_tool(tigerstyle))]
#![cfg_attr(
    molten_nightly,
    allow(
        tigerstyle::module_file_count,
        reason = "durability separates core projection, ports, shells, mechanisms, and tests into owned modules"
    )
)]

mod adapters;
mod canonical;
mod ports;
mod shell;

#[cfg(any(test, feature = "test-fixtures"))]
pub mod tests;

pub use adapters::*;
pub use canonical::*;
pub use molten_core::fabric_durability::*;
pub use ports::*;
pub use shell::*;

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
