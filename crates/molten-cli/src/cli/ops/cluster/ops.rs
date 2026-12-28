mod args;
mod harness;
mod join;
mod ledger;
mod lifecycle;
#[cfg(test)]
mod tests;

pub(crate) use self::args::Command;

pub(super) const RUNNING_STATUS: &str = "running";

pub(crate) fn run(command: Command) -> molten::failures::Result<()> {
    match command {
        Command::Init(input) => lifecycle::init(input),
        Command::IssueJoinToken(input) => join::issue_join_token(input),
        Command::Join(input) => join::join(input),
        Command::Start(input) => lifecycle::start(input),
        Command::Status(input) => lifecycle::status(input),
        Command::Stop(input) => lifecycle::stop(input),
        Command::HarnessRun(input) => harness::harness_run(input),
        Command::HarnessVerify(input) => harness::harness_verify(input),
        Command::FabricTransportRun(input) => harness::fabric_transport_run(input),
        Command::FabricTransportVerify(input) => harness::fabric_transport_verify(input),
        Command::FabricTransportListenerChild(input) => {
            molten::cluster_harness::run_distinct_process_listener_child(&input.run_dir)
        }
        Command::FabricTransportClientChild(input) => {
            molten::cluster_harness::run_distinct_process_client_child(&input.run_dir)
        }
    }
}
