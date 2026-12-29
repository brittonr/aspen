mod args;
mod bound_join;
mod harness;
mod join;
mod ledger;
mod lifecycle;
#[cfg(test)]
mod tests;
mod topology;

pub(crate) use self::args::Command;
pub(crate) use self::args::Init;
pub(crate) use self::args::IssueJoinToken;
pub(crate) use self::args::Join;
pub(crate) use self::args::Root;
#[cfg(test)]
pub(crate) use self::bound_join::BoundClusterJoinInput;
pub(crate) use self::bound_join::LEARNER_ONBOARDING_RECEIPT_SCHEMA;
pub(crate) use self::bound_join::LearnerOnboardingReceipt;
#[cfg(test)]
pub(crate) use self::bound_join::issue_bound_join_token_wire;
#[cfg(test)]
pub(crate) use self::bound_join::redeem_bound_cluster_join;
#[cfg(test)]
pub(crate) use self::bound_join::redeem_bound_join_with_store;
#[cfg(test)]
pub(crate) use self::lifecycle::init_from_topology;
pub(crate) use self::topology::CLUSTER_TOPOLOGY_RECEIPT_SCHEMA;
pub(crate) use self::topology::ClusterTopologyInitReceipt;
#[cfg(test)]
pub(crate) use self::topology::MAX_CLUSTER_TOPOLOGY_BYTES;

pub(super) const RUNNING_STATUS: &str = "running";

pub(crate) fn run(command: Command) -> molten::failures::Result<()> {
    match command {
        Command::Init(input) => lifecycle::init(*input),
        Command::IssueJoinToken(input) => join::issue_join_token(*input),
        Command::Join(input) => join::join(*input),
        Command::Start(input) => lifecycle::start(input),
        Command::Status(input) => lifecycle::status(input),
        Command::Stop(input) => lifecycle::stop(input),
        Command::HarnessRun(input) => harness::harness_run(*input),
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
