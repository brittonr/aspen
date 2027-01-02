use super::*;

const CHILD_WAIT_POLL_MILLISECONDS: u64 = 10;

pub(super) struct ChildGuard {
    child: std::process::Child,
    finished: bool,
}

pub(super) struct SpawnSpec<'a> {
    pub(super) executable: &'a std::path::Path,
    pub(super) run_directory: &'a std::path::Path,
    pub(super) node_id: &'a str,
    pub(super) mode: ChildMode,
    pub(super) filter: &'a str,
}

impl ChildGuard {
    pub(super) fn spawn(
        executable: &std::path::Path,
        run_directory: &std::path::Path,
        node_id: &str,
        mode: ChildMode,
    ) -> crate::failures::Result<Self> {
        Self::spawn_entry(SpawnSpec {
            executable,
            run_directory,
            node_id,
            mode,
            filter: CHILD_TEST_FILTER,
        })
    }

    /// Spawn this test executable running only the child entry test `spec.filter`.
    pub(super) fn spawn_entry(spec: SpawnSpec<'_>) -> crate::failures::Result<Self> {
        let log_path = spec.run_directory.join(format!("{}-child.log", spec.node_id));
        let stdout = std::fs::File::create(log_path).map_err(crate::failures::Failure::from)?;
        let stderr = stdout.try_clone().map_err(crate::failures::Failure::from)?;
        let child = std::process::Command::new(spec.executable)
            .args(["--exact", spec.filter, "--nocapture"])
            .env(CHILD_NODE_ENV, spec.node_id)
            .env(CHILD_RUN_DIRECTORY_ENV, spec.run_directory)
            .env(CHILD_MODE_ENV, spec.mode.as_str())
            .stdout(std::process::Stdio::from(stdout))
            .stderr(std::process::Stdio::from(stderr))
            .spawn()
            .map_err(crate::failures::Failure::from)?;
        Ok(Self { child, finished: false })
    }

    pub(super) fn id(&self) -> u32 {
        self.child.id()
    }

    pub(super) fn crash(&mut self) -> crate::failures::Result<()> {
        self.child.kill().map_err(crate::failures::Failure::from)?;
        let _status = self.child.wait().map_err(crate::failures::Failure::from)?;
        self.finished = true;
        Ok(())
    }

    pub(super) fn wait_success(&mut self, timeout: std::time::Duration) -> crate::failures::Result<()> {
        let mut deadline = crate::fabric_time::SupervisionDeadline::after(timeout)?;
        while !deadline.is_expired()? {
            if let Some(status) = self.child.try_wait().map_err(crate::failures::Failure::from)? {
                self.finished = true;
                if status.success() {
                    return Ok(());
                }
                return Err(crate::failures::Failure::invalid_harness(format!("live Raft child exited with {status}")));
            }
            std::thread::sleep(std::time::Duration::from_millis(CHILD_WAIT_POLL_MILLISECONDS));
        }
        let _kill_result = self.child.kill();
        let _wait_result = self.child.wait();
        self.finished = true;
        Err(crate::failures::Failure::invalid_harness("live Raft child exceeded its bounded shutdown deadline"))
    }
}

impl Drop for ChildGuard {
    fn drop(&mut self) {
        if !self.finished {
            let _kill_result = self.child.kill();
            let _wait_result = self.child.wait();
            self.finished = true;
        }
    }
}
