//! Private-permission file write and append helpers for local break-glass persistence.

use std::io::Write;

pub(super) fn write_private_file(path: &std::path::Path, bytes: &[u8]) -> Result<(), String> {
    let mut opts = std::fs::OpenOptions::new();
    opts.write(true).create(true).truncate(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.mode(0o600);
    }
    let mut file = opts.open(path).map_err(|err| format!("cannot open {} for writing: {err}", path.display()))?;
    file.write_all(bytes).map_err(|err| format!("cannot write {}: {err}", path.display()))?;
    file.sync_all().map_err(|err| format!("cannot fsync {}: {err}", path.display()))?;
    Ok(())
}

pub(super) fn append_private_line(path: &std::path::Path, line: &str) -> Result<(), String> {
    let mut opts = std::fs::OpenOptions::new();
    opts.create(true).append(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.mode(0o600);
    }
    let mut file = opts.open(path).map_err(|err| format!("cannot open {} for append: {err}", path.display()))?;
    writeln!(file, "{line}").map_err(|err| format!("cannot append to {}: {err}", path.display()))?;
    file.sync_all().map_err(|err| format!("cannot fsync {}: {err}", path.display()))?;
    Ok(())
}
