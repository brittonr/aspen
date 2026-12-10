//! Guest-mode node entry for one single-vCPU ChaosControl guest. The libtest entry
//! [`chaoscontrol_guest_node`] runs only when a guest launch is selected (environment or
//! `molten.guest.*` kernel command line) and exits with the documented guest status. It shares no
//! run directory with other guests and never uses the same-VM file-signal protocol.

use super::*;
use crate::fabric_consistency::chaoscontrol::conformance::cohort::*;

mod export;
mod node;
mod run;
mod workload;

use export::*;
use node::*;
use run::*;
use workload::*;

#[cfg(test)]
mod tests;

/// Line-framed record sink; every record is flushed before the node continues. The first record
/// is preceded by a newline because single-threaded libtest leaves its `test <name> ... ` progress
/// text open on the current line while the entry runs.
pub(super) struct Emitter<W: std::io::Write> {
    out: W,
    is_started: bool,
}

impl<W: std::io::Write> Emitter<W> {
    pub(super) const fn new(out: W) -> Self {
        Self { out, is_started: false }
    }

    pub(super) fn emit(&mut self, record: &GuestRecord) -> crate::failures::Result<()> {
        let line = encode_record(record)?;
        let separator = if self.is_started { "" } else { "\n" };
        writeln!(self.out, "{separator}{line}").map_err(crate::failures::Failure::from)?;
        self.is_started = true;
        self.out.flush().map_err(crate::failures::Failure::from)
    }
}

#[test]
fn chaoscontrol_guest_node() {
    let cmdline = std::fs::read_to_string("/proc/cmdline").unwrap_or_default();
    let status = match guest_launch(|name| std::env::var(name).ok(), &cmdline) {
        Ok(None) => return,
        Ok(Some(launch)) => run_guest(launch),
        Err(error) => {
            eprintln!("molten guest launch rejected: {error}");
            GUEST_EXIT_REJECTED
        }
    };
    std::process::exit(status);
}

/// Where a guest run stopped: before any durable effect, or after the node started.
enum Stop {
    Rejected(crate::failures::Failure),
    Failed(crate::failures::Failure),
}

/// Run one admitted guest node to its deadline and map the outcome to the guest exit status.
pub(super) fn run_guest(launch: GuestLaunch) -> i32 {
    let result = tokio::runtime::Runtime::new()
        .map_err(|error| Stop::Failed(crate::failures::Failure::from(error)))
        .and_then(|runtime| runtime.block_on(drive(launch, &mut Emitter::new(std::io::stdout().lock()))));
    match result {
        Ok(true) => GUEST_EXIT_COMPLETE,
        Ok(false) => GUEST_EXIT_INCOMPLETE,
        Err(Stop::Rejected(error)) => {
            eprintln!("molten guest input rejected: {error}");
            GUEST_EXIT_REJECTED
        }
        Err(Stop::Failed(error)) => {
            eprintln!("molten guest run failed: {error}");
            GUEST_EXIT_FAILED
        }
    }
}

async fn drive(launch: GuestLaunch, emitter: &mut Emitter<impl std::io::Write>) -> Result<bool, Stop> {
    let admitted = admit(launch).await.map_err(Stop::Rejected)?;
    let run_for = std::time::Duration::from_millis(admitted.input.run_millis);
    let (node, input, launch) = start(admitted, emitter).await.map_err(Stop::Failed)?;
    let driver = Driver::new(node, &input, &launch, emitter).map_err(Stop::Failed)?;
    driver.run(run_for).await.map_err(Stop::Failed)
}
