//! Pre-serve Write-Ahead Log (WAL) recovery verification over capability-rooted node state.

/// Outcome of the pre-serve Write-Ahead Log (WAL) recovery check.
#[derive(Clone)]
#[derive(Debug)]
#[derive(Eq)]
#[derive(PartialEq)]
pub enum WalRecoveryStatus {
    /// WAL was absent or every record verified cleanly with zero truncation.
    Clean { verified_entries: u64 },
    /// WAL had a clean prefix and a partial tail that was safely recovered.
    Recovered {
        replayed_entries: u64,
        truncated_tail_bytes: u64,
    },
    /// WAL is corrupted and cannot be safely replayed; startup must fail closed.
    Corrupted { detail: String },
}

/// Verify the optional `wal/journal.log` file inside `root` before entering the serve loop.
///
/// Missing WAL files are treated as `WalRecoveryStatus::Clean { verified_entries: 0 }`. Presence of
/// embedded NUL bytes or non-UTF8 corruption returns `WalRecoveryStatus::Corrupted`. A trailing
/// partial line without `\n` is reported as `WalRecoveryStatus::Recovered`.
///
/// # Errors
/// Returns [`crate::error::Failure`] if capability-rooted inspection fails.
pub fn verify_state_root_wal(root: &crate::node_state::DirectoryRoot) -> crate::error::Result<WalRecoveryStatus> {
    let wal_path = crate::node_state::RelativePath::parse("wal/journal.log")?;
    if !root.try_exists(&wal_path)? {
        return Ok(WalRecoveryStatus::Clean { verified_entries: 0 });
    }
    let bytes = root.read(&wal_path, super::MAX_WAL_VERIFY_BYTES)?;
    if bytes.is_empty() {
        return Ok(WalRecoveryStatus::Clean { verified_entries: 0 });
    }
    if bytes.contains(&0_u8) {
        return Ok(WalRecoveryStatus::Corrupted {
            detail: String::from("wal/journal.log contains embedded NUL bytes"),
        });
    }
    let Ok(text) = core::str::from_utf8(&bytes) else {
        return Ok(WalRecoveryStatus::Corrupted {
            detail: String::from("wal/journal.log is not valid UTF-8"),
        });
    };
    let has_trailing_newline = text.ends_with('\n');
    if has_trailing_newline {
        let verified_entries = text.lines().filter(|line| !line.trim().is_empty()).count() as u64;
        return Ok(WalRecoveryStatus::Clean { verified_entries });
    }
    let (complete_prefix, partial_tail) = match text.rsplit_once('\n') {
        Some((prefix, tail)) => (prefix, tail),
        None => ("", text),
    };
    let replayed_entries = complete_prefix.lines().filter(|line| !line.trim().is_empty()).count() as u64;
    debug_assert!(!has_trailing_newline);
    debug_assert!(!partial_tail.is_empty());
    Ok(WalRecoveryStatus::Recovered {
        replayed_entries,
        truncated_tail_bytes: partial_tail.len() as u64,
    })
}
