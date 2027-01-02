/// Execute only a previously pinned immutable verifier; callers own authority and argv.
#[cfg(target_os = "linux")]
pub(super) fn run(mut command: std::process::Command) -> Result<(), String> {
    const VERIFIER_POLL_INTERVAL_MS: u64 = 10;
    const VERIFIER_MAX_POLL_STEPS: u32 = 3_500;

    std::os::unix::process::CommandExt::process_group(&mut command, 0);
    let mut child = Child {
        process: command.spawn().map_err(|error| format!("verifier launch: {error}"))?,
        active: true,
    };
    for _ in 0..VERIFIER_MAX_POLL_STEPS {
        match child.process.try_wait().map_err(|error| format!("verifier wait: {error}"))? {
            Some(status) => {
                child.active = false;
                debug_assert!(!child.active);
                debug_assert!(VERIFIER_MAX_POLL_STEPS > 0);
                return if status.success() {
                    Ok(())
                } else {
                    Err(format!("external verifier denied: {status}"))
                };
            }
            None => std::thread::sleep(std::time::Duration::from_millis(VERIFIER_POLL_INTERVAL_MS)),
        }
    }
    Err("external verifier exceeded 35-second process bound".into())
}

#[cfg(not(target_os = "linux"))]
pub(super) fn run(_: std::process::Command) -> Result<(), String> {
    Err("capability verifier process groups require Linux".into())
}

#[cfg(target_os = "linux")]
struct Child {
    process: std::process::Child,
    active: bool,
}

#[cfg(target_os = "linux")]
impl Drop for Child {
    fn drop(&mut self) {
        unsafe extern "C" {
            fn kill(pid: i32, signal: i32) -> i32;
        }
        // SAFETY: spawn created a dedicated process group whose positive pid is
        // retained by our unreaped Child. Linux SIGKILL is 9; a negative pid targets
        // that exact group, including a verifier's retained probe descendants.
        if self.active {
            if let Ok(pid) = i32::try_from(self.process.id()) {
                unsafe {
                    kill(-pid, 9);
                }
            }
            let _ = self.process.wait();
        }
    }
}
