use super::*;

#[test]
fn render_aspen_top_formats_voters_learners_workloads_and_vault_alert_deterministically() {
    let snapshot = AspenTopSnapshot {
        cluster_id: String::from("aspen-prod"),
        raft_term: 14,
        raft_commit_index: 1_024,
        raft_leader: Some(String::from("aspen1")),
        quorum_healthy: true,
        members: vec![
            TopClusterMember {
                node_id: String::from("aspen1"),
                role: TopMemberRole::Voter,
                healthy: true,
                match_index: 1_024,
                rtt_ms: Some(1),
            },
            TopClusterMember {
                node_id: String::from("aspen2"),
                role: TopMemberRole::Learner,
                healthy: true,
                match_index: 1_020,
                rtt_ms: Some(3),
            },
            TopClusterMember {
                node_id: String::from("aspen-w"),
                role: TopMemberRole::Witness,
                healthy: false,
                match_index: 990,
                rtt_ms: None,
            },
        ],
        active_leases: 6,
        active_schedules: 4,
        active_actors: 11,
        vault_status: TopVaultStatus {
            present: true,
            secret_count: 19,
            revoked_principals: 2,
            kek_epoch: 3,
            mandatory_kek_rotation_required: true,
            reveals_total: 42,
            denials_total: 5,
        },
    };

    let first = render_aspen_top(&snapshot);
    let second = render_aspen_top(&snapshot);
    assert_eq!(first, second);
    assert!(first.contains("cluster=aspen-prod"));
    assert!(first.contains("raft_term=14"));
    assert!(first.contains("voters=1 learners=1 witnesses=1"));
    assert!(first.contains("actors=11 | schedules=4 | leases=6"));
    assert!(first.contains("kek_rotation_required=YES"));
    assert!(first.contains("ALERT     | offline break-glass recovery recorded"));
}

#[test]
fn inspect_state_root_readonly_never_creates_or_mutates_files() {
    let dir = tempfile::tempdir().expect("tempdir");
    let before: Vec<_> = std::fs::read_dir(dir.path()).expect("read dir").collect();
    assert!(before.is_empty());

    let snapshot = inspect_state_root_readonly(dir.path(), Some("ro-test")).expect("readonly inspect");
    assert_eq!(snapshot.cluster_id, "ro-test");
    assert!(!snapshot.quorum_healthy);
    assert!(!snapshot.vault_status.present);

    let after: Vec<_> = std::fs::read_dir(dir.path()).expect("read dir after").collect();
    assert!(after.is_empty(), "aspen top must never create files in state_root");
}

#[test]
fn render_aspen_top_truncates_multibyte_utf8_safely_at_char_boundary() {
    let multibyte_cluster = "🚀é".repeat(20_000);
    let snapshot = AspenTopSnapshot {
        cluster_id: multibyte_cluster,
        raft_term: 1,
        raft_commit_index: 5,
        raft_leader: None,
        quorum_healthy: false,
        members: Vec::new(),
        active_leases: 0,
        active_schedules: 0,
        active_actors: 0,
        vault_status: TopVaultStatus::default(),
    };
    let rendered = render_aspen_top(&snapshot);
    assert!(rendered.len() <= MAX_TOP_RENDER_BYTES);
    assert!(rendered.is_char_boundary(rendered.len()));
}
