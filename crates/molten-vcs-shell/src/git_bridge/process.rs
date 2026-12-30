use std::io::Read;
use std::path::Path;
use std::path::PathBuf;
use std::process::Command;
use std::process::Stdio;

use molten_vcs_core::validate_git_oid;

use crate::store::VcsStoreError;
use crate::store::reject_if_symlink;

pub(super) const MAX_GIT_META_BYTES: u64 = 16 * 1024 * 1024;
const MAX_STDERR_BYTES: usize = 64 * 1024;

pub(super) fn peel_tag_to_commit(git_dir: &Path, tag_oid: &str) -> Result<String, VcsStoreError> {
    let peeled_spec = format!("{tag_oid}^{{commit}}");
    let out = run_git(git_dir, &["rev-parse", "--verify", &peeled_spec], 256)?;
    let oid = String::from_utf8_lossy(&out).trim().to_string();
    validate_git_oid(&oid)?;
    Ok(oid)
}

pub(super) fn resolve_git_dir(path: &Path) -> Result<PathBuf, VcsStoreError> {
    reject_if_symlink(path)?;
    let dot_git = path.join(".git");
    if dot_git.is_dir() {
        reject_if_symlink(&dot_git)?;
        return Ok(dot_git);
    }
    if path.join("HEAD").is_file() && path.join("objects").is_dir() {
        return Ok(path.to_path_buf());
    }
    Err(VcsStoreError::InvalidData {
        context: format!("resolve git dir {}", path.display()),
        message: "path is neither a Git working tree nor a bare Git repository".to_string(),
    })
}

/// Executes `git` safely without shell interpolation and with bounded stdout/stderr reads.
pub fn run_git(git_dir: &Path, args: &[&str], max_stdout: u64) -> Result<Vec<u8>, VcsStoreError> {
    let mut cmd = Command::new("git");
    cmd.env("GIT_TERMINAL_PROMPT", "0")
        .arg("--git-dir")
        .arg(git_dir)
        .arg("--no-replace-objects")
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());

    let mut child = cmd.spawn().map_err(|err| VcsStoreError::Io {
        context: format!("spawn git {args:?}"),
        message: err.to_string(),
    })?;

    let stdout_pipe = child.stdout.take();
    let stderr_pipe = child.stderr.take();

    let (stdout_res, stderr_res): (Result<Vec<u8>, VcsStoreError>, Result<Vec<u8>, std::io::Error>) =
        std::thread::scope(|scope| {
            let stderr_handle = scope.spawn(move || -> Result<Vec<u8>, std::io::Error> {
                let mut buf = Vec::new();
                if let Some(mut stderr) = stderr_pipe {
                    // Drain up to MAX_STDERR_BYTES into `buf`, then discard any excess bytes so
                    // the child process can never block on a full stderr pipe.
                    let mut limited = (&mut stderr).take(MAX_STDERR_BYTES as u64);
                    limited.read_to_end(&mut buf)?;
                    let mut sink = std::io::sink();
                    std::io::copy(&mut stderr, &mut sink)?;
                }
                Ok(buf)
            });

            let stdout_res = (|| -> Result<Vec<u8>, VcsStoreError> {
                let mut stdout_buf = Vec::new();
                if let Some(stdout) = stdout_pipe {
                    let max_stdout_usize = usize::try_from(max_stdout).map_err(|err| VcsStoreError::Io {
                        context: format!("convert max_stdout for git {args:?}"),
                        message: err.to_string(),
                    })?;
                    let mut limited = stdout.take(max_stdout.saturating_add(1));
                    limited.read_to_end(&mut stdout_buf).map_err(|err| VcsStoreError::Io {
                        context: format!("read git stdout {args:?}"),
                        message: err.to_string(),
                    })?;
                    if stdout_buf.len() > max_stdout_usize {
                        if let Err(kill_err) = child.kill()
                            && kill_err.kind() != std::io::ErrorKind::InvalidInput
                        {
                            return Err(VcsStoreError::Io {
                                context: format!("kill oversized git {args:?}"),
                                message: kill_err.to_string(),
                            });
                        }
                        return Err(VcsStoreError::OutputLimitExceeded {
                            program: "git",
                            limit_bytes: max_stdout_usize,
                        });
                    }
                }
                Ok(stdout_buf)
            })();

            let stderr_res = match stderr_handle.join() {
                Ok(res) => res,
                Err(_) => Err(std::io::Error::other("git stderr reader thread panicked")),
            };
            (stdout_res, stderr_res)
        });

    let stdout_buf = match stdout_res {
        Ok(buf) => buf,
        Err(err) => {
            if let Err(wait_err) = child.wait() {
                return Err(VcsStoreError::Io {
                    context: format!("wait git {args:?} after error: {err}"),
                    message: wait_err.to_string(),
                });
            }
            return Err(err);
        }
    };
    let stderr_buf = stderr_res.map_err(|err| VcsStoreError::Io {
        context: format!("read git stderr {args:?}"),
        message: err.to_string(),
    })?;

    let status = child.wait().map_err(|err| VcsStoreError::Io {
        context: format!("wait git {args:?}"),
        message: err.to_string(),
    })?;

    if !status.success() {
        return Err(VcsStoreError::SubprocessFailed {
            program: "git",
            args: args.iter().map(|s| (*s).to_string()).collect(),
            status: status.code(),
            stderr: String::from_utf8_lossy(&stderr_buf).trim().to_string(),
        });
    }
    Ok(stdout_buf)
}
