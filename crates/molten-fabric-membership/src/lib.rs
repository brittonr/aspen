//! Canonical evidence and thin adapters for membership and placement.

#![forbid(unsafe_code)]
#![cfg_attr(molten_nightly, feature(register_tool))]
#![cfg_attr(molten_nightly, register_tool(tigerstyle))]
#![cfg_attr(
    molten_nightly,
    allow(
        tigerstyle::module_file_count,
        reason = "membership separates core projection, ports, shells, mechanisms, and tests into owned modules"
    )
)]

mod adapters;
mod canonical;
#[path = "live_mesh/mod.rs"]
mod overlay;
pub mod persistence;
mod ports;
mod shell;

pub use adapters::*;
pub use canonical::*;
pub mod live_mesh {
    pub use crate::overlay::*;
}
pub use molten_core::fabric_membership::*;
pub use overlay::*;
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

#[cfg(test)]
mod tests;
