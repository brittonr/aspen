use std::io::Write;

use crate::*;

/// Remote roles are bounded on the client host even if the orchestrating ssh session is lost.
const REMOTE_ROLE_SECONDS: u64 = 90;
const ABSENT_STATUS: i32 = 3;
const SSH_OPTIONS: [&str; 8] = [
    "-o",
    "BatchMode=yes",
    "-o",
    "ConnectTimeout=10",
    "-o",
    "ServerAliveInterval=5",
    "-o",
    "ServerAliveCountMax=3",
];

/// The client host of a two-host run. ssh only orchestrates: it copies handoffs/evidence and
/// launches roles under one owned control connection. Every case directory lives under this run's
/// private, create-only run root. ssh hands each script to the client user's login shell, which
/// need not be POSIX (aspen3's is fish), so scripts use only what POSIX sh and fish parse alike:
/// simple commands joined by `;`, `&&` and `||`, with words from `quote`.
pub struct ClientHost {
    target: String,
    binary: std::path::PathBuf,
    run_root: std::path::PathBuf,
    control: std::path::PathBuf,
    master: std::process::Child,
}

impl ClientHost {
    /// `run_dir` names this run's create-only directory under `remote_root`. It is kept short
    /// because every client role's protected Unix socket lives below it.
    pub fn connect(
        settings: &twohost::settings::RunSpec,
        control_dir: &std::path::Path,
        run_dir: &str,
    ) -> TestResult<Self> {
        let run_root = settings.remote_root.join(run_dir);
        check_socket_paths(&run_root)?;
        let control = control_dir.join("ssh");
        let master = std::process::Command::new("ssh")
            .args(SSH_OPTIONS)
            .args(["-o", "ControlMaster=yes", "-o"])
            .arg(format!("ControlPath={}", control.display()))
            .args(["-N", "--", &settings.remote_ssh_target])
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn()?;
        let mut remote = Self {
            target: settings.remote_ssh_target.clone(),
            binary: settings.remote_binary.clone(),
            run_root,
            control,
            master,
        };
        remote.await_master()?;
        remote.exec(&format!("mkdir -m 700 -- {}", quote(&remote.run_root)?))?;
        debug_assert!(!remote.target.is_empty());
        debug_assert!(remote.control.exists());
        Ok(remote)
    }

    fn await_master(&mut self) -> TestResult {
        let mut deadline = molten::fabric_time::SupervisionDeadline::after(CHILD_BUDGET)?;
        while std::fs::symlink_metadata(&self.control).is_err() {
            if let Some(status) = self.master.try_wait()? {
                return Err(format!("ssh control connection to the client host exited: {status}").into());
            }
            if deadline.is_expired()? {
                return Err("ssh control connection to the client host was not ready".into());
            }
            std::thread::sleep(POLL);
        }
        Ok(())
    }

    fn command(&self, script: &str) -> std::process::Command {
        let mut command = std::process::Command::new("ssh");
        command
            .args(SSH_OPTIONS)
            .args(["-o", "ControlMaster=no", "-o"])
            .arg(format!("ControlPath={}", self.control.display()))
            .args(["--", &self.target, script]);
        command
    }

    fn output(&self, script: &str, input: &[u8]) -> TestResult<std::process::Output> {
        let mut child = self
            .command(script)
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .spawn()?;
        let mut stdin = child.stdin.take().ok_or("ssh stdin unavailable")?;
        stdin.write_all(input)?;
        drop(stdin);
        Ok(child.wait_with_output()?)
    }

    fn exec_with(&self, script: &str, input: &[u8]) -> TestResult<Vec<u8>> {
        let output = self.output(script, input)?;
        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            return Err(format!("client-host command failed: {}; {stderr}", output.status).into());
        }
        Ok(output.stdout)
    }

    fn exec(&self, script: &str) -> TestResult<Vec<u8>> {
        self.exec_with(script, &[])
    }

    /// Creates the private client-side directory of one case (create-only).
    pub fn case_root(&self, case: &str) -> TestResult<std::path::PathBuf> {
        let root = self.run_root.join(case);
        self.exec(&format!("mkdir -m 700 -- {}", quote(&root)?))?;
        Ok(root)
    }

    pub fn write(&self, path: &std::path::Path, bytes: &[u8]) -> TestResult {
        let target = quote(path)?;
        let pending = quote(&path.with_extension("pending"))?;
        self.exec_with(&format!("umask 077 && cat > {pending} && mv -f -- {pending} {target}"), bytes)?;
        Ok(())
    }

    pub fn read(&self, path: &std::path::Path) -> TestResult<Vec<u8>> {
        bounded(self.exec(&format!("head -c {} -- {}", MAX_ARTIFACT_BYTES + 1, quote(path)?))?)
    }

    /// One round trip: the artifact when it is a regular file, `None` while it is absent.
    pub fn read_if_present(&self, path: &std::path::Path) -> TestResult<Option<Vec<u8>>> {
        let output = self.output(&probe_script(path)?, &[])?;
        let code = output.status.code();
        if code == Some(0) {
            return Ok(Some(bounded(output.stdout)?));
        }
        if code == Some(ABSENT_STATUS) {
            return Ok(None);
        }
        Err(format!("client-host artifact probe failed: {}", output.status).into())
    }

    pub fn exists(&self, path: &std::path::Path) -> TestResult<bool> {
        let output = self.output(&format!("test -f {}", quote(path)?), &[])?;
        let code = output.status.code();
        if code == Some(0) {
            return Ok(true);
        }
        if code == Some(1) {
            return Ok(false);
        }
        Err(format!("client-host existence probe failed: {}", output.status).into())
    }

    /// Writes the role configuration on the client host and launches the same test binary there
    /// with a cleared environment, mirroring a local role child.
    pub fn spawn_role(
        &self,
        config: &config::RoleSpec,
        root: &std::path::Path,
        log: std::path::PathBuf,
    ) -> TestResult<OwnedChild> {
        let config_path = root.join(format!("{}-{}.json", config.role, config.generation));
        self.write(&config_path, &serde_json::to_vec(config)?)?;
        let script = format!(
            "cd {} && exec timeout -k 5 {REMOTE_ROLE_SECONDS} env -i {CONFIG_ENV}={} {} --exact {CHILD_ROLE} \
             --ignored --nocapture --test-threads=1",
            quote(root)?,
            quote(&config_path)?,
            quote(&self.binary)?,
        );
        OwnedChild::launch(self.command(&script), log)
    }

    /// Removes exactly this run's client-side run root, which `connect` created.
    pub fn remove_run_root(&self) -> TestResult {
        self.exec(&format!("rm -r -- {}", quote(&self.run_root)?))?;
        Ok(())
    }
}

/// Refuses, before any client-host effect, a run root under which some case's client role could
/// not bind its protected Unix socket. Both hosts run the same test binary (the run compares their
/// BLAKE3), so this host's Unix socket address limit is the one the client role meets.
pub fn check_socket_paths(run_root: &std::path::Path) -> TestResult {
    let too_long = twohost::PROCESS_CASES
        .iter()
        .flat_map(|case| [1, 2].map(|generation| (*case, role::socket_path(&run_root.join(case), true, generation))))
        .find(|(_, path)| std::os::unix::net::SocketAddr::from_pathname(path).is_err());
    match too_long {
        None => Ok(()),
        Some((case, path)) => Err(format!(
            "two-host-socket-path-too-long: the {case} client socket path is {} bytes, over the Unix socket \
             address limit; shorten remote_root",
            path.as_os_str().len()
        )
        .into()),
    }
}

impl Drop for ClientHost {
    fn drop(&mut self) {
        let _terminated = self.master.kill();
        let _reaped = self.master.wait();
    }
}

fn bounded(bytes: Vec<u8>) -> TestResult<Vec<u8>> {
    if bytes.len() as u64 > MAX_ARTIFACT_BYTES {
        return Err("client-host artifact exceeded the role artifact bound".into());
    }
    Ok(bytes)
}

/// Absent-or-artifact probe: exit `ABSENT_STATUS` while `path` is not a regular file, otherwise
/// its bounded bytes. No `if`/`fi`, which fish rejects.
pub fn probe_script(path: &std::path::Path) -> TestResult<String> {
    let path = quote(path)?;
    Ok(format!("test -f {path} || exit {ABSENT_STATUS}; head -c {} -- {path}", MAX_ARTIFACT_BYTES + 1))
}

/// Single-quoted shell word for a UTF-8 path that POSIX sh and fish read identically. A backslash
/// is refused: fish treats `\\` and `\'` as escapes inside single quotes, POSIX sh does not.
pub fn quote(path: &std::path::Path) -> TestResult<String> {
    let text = path.to_str().ok_or("two-host path is not UTF-8")?;
    if text.contains('\\') {
        return Err("two-host path contains a backslash".into());
    }
    Ok(format!("'{}'", text.replace('\'', r"'\''")))
}
