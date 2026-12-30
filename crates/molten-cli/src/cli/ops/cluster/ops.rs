pub(crate) mod args;
pub(crate) mod bound_join;
mod harness;
mod join;
mod ledger;
pub(crate) mod lifecycle;
#[cfg(test)]
mod tests;
pub(crate) mod topology;

pub(super) const RUNNING_STATUS: &str = "running";

pub(crate) fn run(command: args::Command) -> molten::failures::Result<()> {
    match command {
        args::Command::Init(input) => lifecycle::init(*input),
        args::Command::IssueJoinToken(input) => join::issue_join_token(*input),
        args::Command::Join(input) => join::join(*input),
        args::Command::Start(input) => lifecycle::start(input),
        args::Command::Status(input) => lifecycle::status(input),
        args::Command::Stop(input) => lifecycle::stop(input),
        args::Command::HarnessRun(input) => harness::harness_run(*input),
        args::Command::HarnessVerify(input) => harness::harness_verify(input),
        args::Command::FabricTransportRun(input) => harness::fabric_transport_run(input),
        args::Command::FabricTransportVerify(input) => harness::fabric_transport_verify(input),
        args::Command::FabricTransportListenerChild(input) => {
            molten::cluster_harness::run_distinct_process_listener_child(&input.run_dir)
        }
        args::Command::FabricTransportClientChild(input) => {
            molten::cluster_harness::run_distinct_process_client_child(&input.run_dir)
        }
    }
}
