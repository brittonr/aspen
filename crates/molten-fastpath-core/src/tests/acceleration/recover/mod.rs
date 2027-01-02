//! Ordered view-change recovery against a brute-force reference model of
//! `verification/tla/ConsensusFastPath.tla`: `Supported`, `AgreeRecoverySet`, `FastCommit` with
//! the proposer's acknowledgement, and `Recoverability`.

mod boundary;
mod exhaustive;
mod properties;

type Operation = crate::quorate::OperationIdentity;

const COMMANDS: [&str; 3] = ["command-a", "command-b", "command-c"];

fn commands(count: usize) -> Vec<Operation> {
    COMMANDS.iter().take(count).map(|command| crate::tests::support::operation(command)).collect()
}

/// `Orders(S)`: every duplicate-free sequence over `commands`, the empty one included.
fn orders(commands: &[Operation]) -> Vec<Vec<Operation>> {
    let mut all = vec![Vec::new()];
    let mut frontier: Vec<Vec<Operation>> = vec![Vec::new()];
    for _ in commands {
        frontier = frontier
            .iter()
            .flat_map(|order| {
                commands.iter().filter(|command| !order.contains(command)).map(move |command| {
                    let mut longer = order.clone();
                    longer.push(command.clone());
                    longer
                })
            })
            .collect();
        all.extend(frontier.iter().cloned());
    }
    all
}

fn quorums(node_count: usize) -> crate::acceleration::recover::RecoveryQuorums {
    crate::acceleration::recover::RecoveryQuorums {
        replicas: (0..node_count).map(crate::tests::support::replica).collect(),
        quorums: crate::tests::support::quorums(node_count),
    }
}

fn threshold(node_count: usize) -> usize {
    crate::acceleration::recover::recovery_threshold(&quorums(node_count)).expect("derived quorums")
}

/// One report per log, from distinct admitted replicas, all in the next view.
fn reports(logs: &[&[Operation]]) -> Vec<crate::acceleration::recover::RecoveryReport> {
    logs.iter()
        .enumerate()
        .map(|(index, log)| crate::acceleration::recover::RecoveryReport {
            replica_id: crate::tests::support::replica(index),
            base_view: crate::tests::support::NEXT_VIEW,
            accepted: log.to_vec(),
        })
        .collect()
}

/// `Supported(Q, e)`: at every position of `e`, `threshold` logs hold `base \o e[1..k]`.
fn supported(logs: &[&[Operation]], base: &[Operation], extension: &[Operation], threshold: usize) -> bool {
    (1..=extension.len()).all(|length| {
        let prefix: Vec<Operation> = base.iter().chain(&extension[..length]).cloned().collect();
        logs.iter().filter(|log| log.starts_with(&prefix)).count() >= threshold
    })
}

/// Every `e` that `AgreeRecoverySet` may choose: supported and not extendable by any command.
fn admissible(
    logs: &[&[Operation]],
    base: &[Operation],
    universe: &[Operation],
    threshold: usize,
) -> Vec<Vec<Operation>> {
    let fresh: Vec<Operation> = universe.iter().filter(|command| !base.contains(command)).cloned().collect();
    orders(&fresh)
        .into_iter()
        .filter(|extension| supported(logs, base, extension, threshold))
        .filter(|extension| {
            !fresh.iter().filter(|command| !extension.contains(command)).any(|command| {
                let mut longer = extension.clone();
                longer.push(command.clone());
                supported(logs, base, &longer, threshold)
            })
        })
        .collect()
}

/// `FastCommit` with an order-preserving proposer: positions of the proposer's log that a
/// superquorum holds behind the same prefix.
fn fast_chosen(logs: &[&[Operation]], proposer: &[Operation], superquorum: usize) -> Vec<(usize, Operation)> {
    (1..=proposer.len())
        .filter(|length| logs.iter().filter(|log| log.starts_with(&proposer[..*length])).count() >= superquorum)
        .map(|length| (length, proposer[length - 1].clone()))
        .collect()
}

/// `Recoverability`: every decision survives at its position in the recovered order.
fn recovers(chosen: &[(usize, Operation)], recovered: &[Operation]) -> bool {
    chosen.iter().all(|(position, command)| recovered.get(position - 1) == Some(command))
}

struct MultisetSpec {
    bound: usize,
    pick_count: usize,
}

/// Multisets of `spec.pick_count` indices below `spec.bound`, as non-decreasing index vectors.
fn multisets(spec: MultisetSpec) -> Vec<Vec<usize>> {
    let mut all: Vec<Vec<usize>> = vec![Vec::new()];
    for _ in 0..spec.pick_count {
        all = all
            .iter()
            .flat_map(|prefix| {
                let start = prefix.last().copied().unwrap_or(0);
                (start..spec.bound).map(move |next| {
                    let mut longer = prefix.clone();
                    longer.push(next);
                    longer
                })
            })
            .collect();
    }
    all
}

/// The planned recovered order: the base log, then the plan's ordered appends.
fn planned(logs: &[&[Operation]], base: &[Operation], node_count: usize) -> Vec<Operation> {
    let plan = crate::acceleration::recover::plan_recovery(&reports(logs), base, &quorums(node_count))
        .expect("plan from a recovery quorum");
    base.iter().chain(&plan.ordered).cloned().collect()
}
