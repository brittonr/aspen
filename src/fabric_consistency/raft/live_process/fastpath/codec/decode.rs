//! Strict decoding of a child's published state: every record, arity, and enumeration is checked,
//! so a state of another schema or shape never reaches an assertion.

use preserves::ValueImpl as _;

use super::super::*;

type Counters = crate::fabric_consistency::fastpath::shell::FastPathCounters;
type Value = preserves::Value<preserves::IOValue>;

const SHELL_ARITY: usize = 13;

fn counters_of(values: &[u64]) -> crate::failures::Result<Counters> {
    let [
        accepted,
        acknowledged,
        withheld,
        persist_failures,
        frames_sent,
        frames_received,
        frames_rejected,
        fast_commits,
        original_commits,
        duplicates_suppressed,
        recovered,
        recovered_duplicates,
        order_violations,
        held,
        fallbacks,
        conflicts,
        original_only,
    ] = <[u64; super::state::COUNTER_COUNT]>::try_from(values)
        .map_err(|_| crate::failures::Failure::invalid_harness("fast-path live counters have the wrong arity"))?;
    debug_assert_eq!(values.len(), super::state::COUNTER_COUNT);
    debug_assert!(super::state::COUNTER_COUNT > 0);
    Ok(Counters {
        accepted,
        acknowledged,
        withheld,
        persist_failures,
        frames_sent,
        frames_received,
        frames_rejected,
        fast_commits,
        original_commits,
        duplicates_suppressed,
        recovered,
        recovered_duplicates,
        order_violations,
        held,
        fallbacks,
        conflicts,
        original_only,
    })
}

fn items(value: &Value, label: &str) -> crate::failures::Result<Vec<Value>> {
    let items = value
        .collect_sequence()
        .ok_or_else(|| crate::failures::Failure::invalid_harness(format!("fast-path live {label} is not a sequence")))?;
    Ok(items.iter().collect())
}

fn strings_of(value: &Value, label: &str) -> crate::failures::Result<Vec<String>> {
    items(value, label)?.as_slice().iter().map(|item| canonical::required_string(item, label)).collect()
}

fn numbers_of(value: &Value, label: &str) -> crate::failures::Result<Vec<u64>> {
    items(value, label)?.as_slice().iter().map(|item| canonical::required_u64(item, label)).collect()
}

fn role_of(name: &str) -> crate::failures::Result<ReplicaRole> {
    [ReplicaRole::Leader, ReplicaRole::Follower, ReplicaRole::Candidate]
        .into_iter()
        .find(|role| role.as_str() == name)
        .ok_or_else(|| crate::failures::Failure::invalid_harness("fast-path live state has an invalid role"))
}

fn entry_of(value: &Value) -> crate::failures::Result<super::state::LogEntry> {
    let fields = canonical::required_record(value, "entry", 5)?;
    let kind = canonical::required_string(&fields[2], "entry kind")?;
    Ok(super::state::LogEntry {
        index: canonical::required_u64(&fields[0], "entry index")?,
        term: canonical::required_u64(&fields[1], "entry term")?,
        kind: super::state::EntryKind::ALL
            .into_iter()
            .find(|candidate| candidate.as_str() == kind)
            .ok_or_else(|| crate::failures::Failure::invalid_harness("fast-path live entry has an invalid kind"))?,
        request_ref: canonical::required_string(&fields[3], "entry request")?,
        is_committed: canonical::required_bool(&fields[4], "entry committed")?,
    })
}

fn reply_of(value: &Value) -> crate::failures::Result<super::state::Reply> {
    let fields = canonical::required_record(value, "reply", 3)?;
    Ok(super::state::Reply {
        request_ref: canonical::required_string(&fields[0], "reply request")?,
        outcome: canonical::required_string(&fields[1], "reply outcome")?,
        is_before_base_commit: canonical::required_bool(&fields[2], "reply timing")?,
    })
}

fn shell_of(value: &Value) -> crate::failures::Result<super::state::ShellSnapshot> {
    let fields = canonical::required_record(value, "shell", SHELL_ARITY)?;
    Ok(super::state::ShellSnapshot {
        is_active: canonical::required_bool(&fields[0], "shell active")?,
        inactive: canonical::required_string(&fields[1], "shell inactive reason")?,
        supervision: canonical::required_string(&fields[2], "shell supervision")?,
        view: canonical::required_u64(&fields[3], "shell view")?,
        phase: canonical::required_string(&fields[4], "shell recovery phase")?,
        is_leading: canonical::required_bool(&fields[5], "shell leading")?,
        is_every_replica_required: canonical::required_bool(&fields[6], "shell three-replica limit")?,
        is_order_broken: canonical::required_bool(&fields[7], "shell order promise")?,
        fault: canonical::required_string(&fields[8], "shell fault")?,
        inflight: canonical::required_u64(&fields[9], "shell inflight")?,
        counters: counters_of(&numbers_of(&fields[10], "shell counters")?)?,
        accepted: strings_of(&fields[11], "shell acceptance order")?,
        has_table: canonical::required_bool(&fields[12], "shell table")?,
    })
}

pub(in super::super) fn state_of(value: &Value) -> crate::failures::Result<super::state::NodeSnapshot> {
    let fields = canonical::required_record(value, super::state::STATE_SCHEMA, super::state::STATE_ARITY)
        .map_err(|error| crate::failures::Failure::invalid_harness(format!("invalid fast-path live state: {error}")))?;
    let wire = <[u64; 4]>::try_from(numbers_of(&fields[9], "wire counts")?)
        .map_err(|_| crate::failures::Failure::invalid_harness("fast-path live wire counts have the wrong arity"))?;
    debug_assert_eq!(wire.len(), 4);
    debug_assert_eq!(fields.len(), super::state::STATE_ARITY);
    Ok(super::state::NodeSnapshot {
        node_id: canonical::required_string(&fields[0], "state node")?,
        process_id: canonical::required_u64(&fields[1], "state process")?,
        commands_done: canonical::required_u64(&fields[2], "state commands")?,
        role: role_of(&canonical::required_string(&fields[3], "state role")?)?,
        term: canonical::required_u64(&fields[4], "state term")?,
        commit_index: canonical::required_u64(&fields[5], "state commit")?,
        is_recovering: canonical::required_bool(&fields[6], "state recovering")?,
        log: items(&fields[7], "log")?.as_slice().iter().map(entry_of).collect::<crate::failures::Result<_>>()?,
        shell: shell_of(&fields[8])?,
        wire: super::state::WireCounts {
            sent: wire[0],
            received: wire[1],
            failed: wire[2],
            dropped: wire[3],
        },
        replies: items(&fields[10], "replies")?.as_slice().iter().map(reply_of).collect::<crate::failures::Result<_>>()?,
        evidence_ref: canonical::required_string(&fields[11], "state evidence")?,
        health_ref: canonical::required_string(&fields[12], "state health")?,
    })
}

pub(in super::super) fn read_state(path: &std::path::Path) -> crate::failures::Result<super::state::NodeSnapshot> {
    let value = read_value(path)?;
    state_of(&value)
}

#[test]
fn child_snapshot_round_trips_and_rejects_other_schemas() {
    let state = super::state::NodeSnapshot {
        node_id: VOTERS[0].to_owned(),
        process_id: 7,
        commands_done: 3,
        role: ReplicaRole::Leader,
        term: 2,
        commit_index: 4,
        is_recovering: true,
        log: vec![super::state::LogEntry {
            index: 4,
            term: 2,
            kind: super::state::EntryKind::Marker,
            request_ref: "blake3:marker".to_owned(),
            is_committed: true,
        }],
        shell: super::state::ShellSnapshot {
            is_active: true,
            supervision: "running".to_owned(),
            view: 2,
            phase: "normal".to_owned(),
            counters: Counters {
                fast_commits: 2,
                original_only: 1,
                ..Counters::default()
            },
            accepted: vec!["blake3:accepted".to_owned()],
            has_table: true,
            ..super::state::ShellSnapshot::default()
        },
        wire: super::state::WireCounts {
            sent: 5,
            received: 4,
            failed: 1,
            dropped: 2,
        },
        replies: vec![super::state::Reply {
            request_ref: "blake3:request".to_owned(),
            outcome: "committed".to_owned(),
            is_before_base_commit: true,
        }],
        evidence_ref: "blake3:evidence".to_owned(),
        health_ref: "blake3:health".to_owned(),
    };
    assert_eq!(state_of(&super::state::snapshot_value(&state)).expect("state decodes"), state);
    let error = state_of(&crate::codec::record("wrong-schema", Vec::new())).expect_err("wrong schema");
    assert!(error.to_string().contains("fast-path live state"), "{error}");
    let nested = crate::codec::record(super::state::STATE_SCHEMA, vec![super::state::snapshot_value(&state)]);
    assert!(state_of(&nested).is_err(), "a state of the wrong arity is refused");
}

#[test]
fn child_commands_round_trip_and_unknown_commands_are_refused() {
    type Command = super::script::Command;
    let puts = vec![super::script::Put::new("session-a", PutKey("k1")), super::script::Put::new("session-b", PutKey("k1"))];
    let commands = [
        Command::Campaign,
        Command::Lapse,
        Command::Heartbeat,
        Command::Submit {
            puts,
            when: super::script::When::Recovering,
        },
        Command::Set(super::script::Switch::FastFirst, true),
        Command::Replay { to: VOTERS[2].to_owned() },
        Command::Forge {
            to: VOTERS[1].to_owned(),
            forgery: super::script::Forgery::StaleFencing,
        },
        Command::SwapAccepts { to: VOTERS[2].to_owned() },
        Command::Stop,
    ];
    for command in commands {
        let value = super::script::command_value(&command);
        assert_eq!(super::script::command_of(&value).expect("command decodes"), command);
    }
    let unknown = crate::codec::record("set", vec![
        crate::codec::string("unscripted"),
        crate::codec::true_value(),
    ]);
    assert!(super::script::command_of(&unknown).is_err(), "an unknown switch is refused");
    let foreign = crate::codec::record("drop-table", Vec::new());
    assert!(super::script::command_of(&foreign).is_err(), "an unknown command is refused");
}
