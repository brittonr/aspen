#[path = "ops/join.rs"]
mod admit;
pub(crate) mod args;
#[path = "ops/ledger.rs"]
mod book;
#[path = "ops/harness.rs"]
mod driver;
#[path = "ops/bound_join/mod.rs"]
pub(crate) mod enroll;
#[path = "ops/topology/mod.rs"]
pub(crate) mod graph;
pub(crate) mod lifecycle;
#[cfg(test)]
mod tests;

pub(super) const RUNNING_STATUS: &str = "running";

pub(crate) fn run(command: args::Command) -> molten::failures::Result<()> {
    match command {
        args::Command::Init(input) => lifecycle::init(*input),
        args::Command::IssueJoinToken(input) => admit::issue_join_token(*input),
        args::Command::Join(input) => admit::join(*input),
        args::Command::Start(input) => lifecycle::start(input),
        args::Command::Status(input) => lifecycle::status(input),
        args::Command::Stop(input) => lifecycle::stop(input),
        args::Command::HarnessRun(input) => driver::harness_run(*input),
        args::Command::HarnessVerify(input) => driver::harness_verify(input),
        args::Command::FabricTransportRun(input) => driver::fabric_transport_run(input),
        args::Command::FabricTransportVerify(input) => driver::fabric_transport_verify(input),
        args::Command::FabricTransportListenerChild(input) => {
            molten::cluster_harness::run_distinct_process_listener_child(&input.run_dir)
        }
        args::Command::FabricTransportClientChild(input) => {
            molten::cluster_harness::run_distinct_process_client_child(&input.run_dir)
        }
    }
}
