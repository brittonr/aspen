use std::io::Read;

pub(super) const MAX_GIT_META_BYTES: u64 = 16 * 1024 * 1024;
const MAX_STDERR_BYTES: usize = 64 * 1024;

pub(super) fn peel_tag_to_commit(
    git_dir: &std::path::Path,
    tag_oid: &str,
) -> Result<String, crate::store::RepositoryStoreError> {
    let peeled_spec = format!("{tag_oid}^{{commit}}");
    let out = run_git(git_dir, &["rev-parse", "--verify", &peeled_spec], 256)?;
    let oid = String::from_utf8_lossy(&out).trim().to_string();
    molten_vcs_core::validate_git_oid(&oid)?;
    Ok(oid)
}

pub(super) fn resolve_git_dir(
    path: &std::path::Path,
) -> Result<std::path::PathBuf, crate::store::RepositoryStoreError> {
    crate::store::reject_if_symlink(path)?;
    let dot_git = path.join(".git");
    if dot_git.is_dir() {
        crate::store::reject_if_symlink(&dot_git)?;
        return Ok(dot_git);
    }
    if path.join("HEAD").is_file() && path.join("objects").is_dir() {
        return Ok(path.to_path_buf());
    }
    Err(crate::store::RepositoryStoreError::InvalidData {
        context: format!("resolve git dir {}", path.display()),
        message: "path is neither a Git working tree nor a bare Git repository".to_string(),
    })
}

/// Executes `git` safely without shell interpolation and with bounded stdout/stderr reads.
pub fn run_git(
    git_dir: &std::path::Path,
    args: &[&str],
    max_stdout: u64,
) -> Result<Vec<u8>, crate::store::RepositoryStoreError> {
    let mut cmd = std::process::Command::new("git");
    cmd.env("GIT_TERMINAL_PROMPT", "0")
        .arg("--git-dir")
        .arg(git_dir)
        .arg("--no-replace-objects")
        .args(args)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped());

    let mut child = cmd.spawn().map_err(|err| crate::store::RepositoryStoreError::Io {
        context: format!("spawn git {args:?}"),
        message: err.to_string(),
    })?;

    let (stdout_res, stderr_res) = drain_child_pipes(&mut child, args, max_stdout);
    let stdout_buf = match stdout_res {
        Ok(buf) => buf,
        Err(err) => {
            if let Err(wait_err) = child.wait() {
                return Err(crate::store::RepositoryStoreError::Io {
                    context: format!("wait git {args:?} after error: {err}"),
                    message: wait_err.to_string(),
                });
            }
            return Err(err);
        }
    };
    let stderr_buf = stderr_res.map_err(|err| crate::store::RepositoryStoreError::Io {
        context: format!("read git stderr {args:?}"),
        message: err.to_string(),
    })?;

    let status = child.wait().map_err(|err| crate::store::RepositoryStoreError::Io {
        context: format!("wait git {args:?}"),
        message: err.to_string(),
    })?;

    if !status.success() {
        return Err(crate::store::RepositoryStoreError::SubprocessFailed {
            program: "git",
            args: args.iter().map(|s| (*s).to_string()).collect(),
            status: status.code(),
            stderr: String::from_utf8_lossy(&stderr_buf).trim().to_string(),
        });
    }
    debug_assert!(status.success());
    debug_assert!(u64::try_from(stdout_buf.len()).is_ok_and(|len| len <= max_stdout));
    Ok(stdout_buf)
}

fn drain_child_pipes(
    child: &mut std::process::Child,
    args: &[&str],
    max_stdout: u64,
) -> (Result<Vec<u8>, crate::store::RepositoryStoreError>, Result<Vec<u8>, std::io::Error>) {
    let stdout_pipe = child.stdout.take();
    let stderr_pipe = child.stderr.take();
    debug_assert!(child.stdout.is_none());
    debug_assert!(child.stderr.is_none());

    std::thread::scope(|scope| {
        let stderr_handle = scope.spawn(move || -> Result<Vec<u8>, std::io::Error> {
            let mut buf = Vec::new();
            if let Some(mut stderr) = stderr_pipe {
                let mut limited = (&mut stderr).take(MAX_STDERR_BYTES as u64);
                limited.read_to_end(&mut buf)?;
                let mut sink = std::io::sink();
                std::io::copy(&mut stderr, &mut sink)?;
            }
            Ok(buf)
        });
        let stdout_res = read_bounded_stdout(child, stdout_pipe, args, max_stdout);
        let stderr_res = match stderr_handle.join() {
            Ok(res) => res,
            Err(_) => Err(std::io::Error::other("git stderr reader thread panicked")),
        };
        (stdout_res, stderr_res)
    })
}

fn read_bounded_stdout(
    child: &mut std::process::Child,
    stdout_pipe: Option<std::process::ChildStdout>,
    args: &[&str],
    max_stdout: u64,
) -> Result<Vec<u8>, crate::store::RepositoryStoreError> {
    let mut stdout_buf = Vec::new();
    let Some(stdout) = stdout_pipe else {
        return Ok(stdout_buf);
    };
    let max_stdout_usize = usize::try_from(max_stdout).map_err(|err| crate::store::RepositoryStoreError::Io {
        context: format!("convert max_stdout for git {args:?}"),
        message: err.to_string(),
    })?;
    let mut limited = stdout.take(max_stdout.saturating_add(1));
    limited.read_to_end(&mut stdout_buf).map_err(|err| crate::store::RepositoryStoreError::Io {
        context: format!("read git stdout {args:?}"),
        message: err.to_string(),
    })?;
    if stdout_buf.len() > max_stdout_usize {
        if let Err(kill_err) = child.kill()
            && kill_err.kind() != std::io::ErrorKind::InvalidInput
        {
            return Err(crate::store::RepositoryStoreError::Io {
                context: format!("kill oversized git {args:?}"),
                message: kill_err.to_string(),
            });
        }
        return Err(crate::store::RepositoryStoreError::OutputLimitExceeded {
            program: "git",
            limit_bytes: max_stdout_usize,
        });
    }
    debug_assert!(stdout_buf.len() <= max_stdout_usize);
    debug_assert!(u64::try_from(stdout_buf.len()).is_ok_and(|len| len <= max_stdout));
    Ok(stdout_buf)
}
