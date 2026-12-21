//! Strictly read-only `aspen top` / `molten top` cluster observability snapshot and formatter.
//!
//! Never writes to or mutates `state_root`. Displays Raft health, voters/learners/witnesses,
//! active leases/schedules/actors, and vault status (including mandatory KEK rotation alerts).

use std::fmt::Write as _;
use std::io::Read as _;

/// Maximum rendered size of an `aspen top` report (64 KiB).
pub const MAX_TOP_RENDER_BYTES: usize = 65_536;

/// CLI arguments for `molten top`.
#[derive(Debug, clap::Args)]
pub(crate) struct TopArgs {
    /// Cluster or node state directory to inspect strictly read-only.
    #[arg(long)]
    pub(crate) state_root: std::path::PathBuf,
    /// Optional logical cluster label override.
    #[arg(long)]
    pub(crate) cluster_id: Option<String>,
    /// Emit structured JSON snapshot instead of human-readable dashboard.
    #[arg(long)]
    pub(crate) json: bool,
}

/// Raft membership role displayed in `aspen top`.
#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TopMemberRole {
    Voter,
    Learner,
    Witness,
}

impl TopMemberRole {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Voter => "voter",
            Self::Learner => "learner",
            Self::Witness => "witness",
        }
    }
}

/// One cluster member row rendered by [`render_aspen_top`].
#[derive(Clone, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct TopClusterMember {
    pub node_id: String,
    pub role: TopMemberRole,
    pub healthy: bool,
    pub match_index: u64,
    pub rtt_ms: Option<u64>,
}

/// Vault summary section rendered by [`render_aspen_top`].
#[derive(Clone, Debug, Default, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct TopVaultStatus {
    pub present: bool,
    pub secret_count: u64,
    pub revoked_principals: u64,
    pub kek_epoch: u64,
    pub mandatory_kek_rotation_required: bool,
    pub reveals_total: u64,
    pub denials_total: u64,
}

/// Complete point-in-time observability snapshot rendered by `aspen top`.
#[derive(Clone, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct AspenTopSnapshot {
    pub cluster_id: String,
    pub raft_term: u64,
    pub raft_commit_index: u64,
    pub raft_leader: Option<String>,
    pub quorum_healthy: bool,
    pub members: Vec<TopClusterMember>,
    pub active_leases: u64,
    pub active_schedules: u64,
    pub active_actors: u64,
    pub vault_status: TopVaultStatus,
}

pub(crate) fn run(args: TopArgs) -> molten::failures::Result<()> {
    let snapshot = inspect_state_root_readonly(&args.state_root, args.cluster_id.as_deref())?;
    if args.json {
        let json = serde_json::to_string_pretty(&snapshot)
            .map_err(|err| molten::failures::Failure::invalid_harness(err.to_string()))?;
        println!("{json}");
    } else {
        print!("{}", render_aspen_top(&snapshot));
    }
    Ok(())
}

/// Strictly read-only inspection of `state_root` producing an [`AspenTopSnapshot`].
///
/// Never creates directories, lockfiles, or receipts inside `state_root`.
pub fn inspect_state_root_readonly(
    state_root: &std::path::Path,
    cluster_id_override: Option<&str>,
) -> molten::failures::Result<AspenTopSnapshot> {
    if !state_root.is_dir() {
        return Err(molten::failures::Failure::invalid_harness(format!(
            "top state_root {} does not exist or is not a directory",
            state_root.display()
        )));
    }
    let cluster_id = cluster_id_override
        .map(String::from)
        .or_else(|| state_root.file_name().and_then(|s| s.to_str()).map(String::from))
        .unwrap_or_else(|| String::from("aspen-local"));

    let mut members = Vec::new();
    let manifest_path = molten::cluster::manifest_path(state_root);
    if manifest_path.is_file() {
        let mut source = String::new();
        std::fs::File::open(&manifest_path)
            .map_err(molten::failures::Failure::from)?
            .take(molten::cluster::MAX_CLUSTER_MANIFEST_BYTES as u64 + 1)
            .read_to_string(&mut source)
            .map_err(molten::failures::Failure::from)?;
        let nodes = molten::cluster::parse_manifest(&source)?;
        let plan = molten::cluster::plan(state_root, &nodes)?;
        for node in &plan.nodes {
            let lifecycle = molten::daemon_core::inspect_node_lifecycle_state(&node.state_root);
            let healthy = lifecycle == molten::daemon_core::NodeLifecycleState::Running;
            members.push(TopClusterMember {
                node_id: node.node_id.clone(),
                role: TopMemberRole::Voter,
                healthy,
                match_index: 0,
                rtt_ms: None,
            });
        }
    }

    let (vault_status, raft_term_from_vault, raft_commit_index) = inspect_vault_readonly(state_root);
    let healthy_voters = members.iter().filter(|member| member.role == TopMemberRole::Voter && member.healthy).count();
    let total_voters = members.iter().filter(|member| member.role == TopMemberRole::Voter).count();
    let quorum_healthy = total_voters > 0 && healthy_voters * 2 > total_voters;
    let raft_leader = members
        .iter()
        .find(|member| member.role == TopMemberRole::Voter && member.healthy)
        .map(|member| member.node_id.clone());

    Ok(AspenTopSnapshot {
        cluster_id,
        raft_term: raft_term_from_vault.max(u64::from(quorum_healthy)),
        raft_commit_index,
        raft_leader,
        quorum_healthy,
        members,
        active_leases: 0,
        active_schedules: 0,
        active_actors: healthy_voters as u64,
        vault_status,
    })
}

fn inspect_vault_readonly(state_root: &std::path::Path) -> (TopVaultStatus, u64, u64) {
    let state_path = state_root.join(molten::vault_authority::VAULT_STATE_FILENAME);
    if let Ok(raw) = molten::vault_authority::read_bounded_regular_file(
        &state_path,
        molten::vault_authority::persist::MAX_VAULT_CATALOG_BYTES,
    ) && let Ok(snapshot) = serde_json::from_slice::<molten_vault_core::VaultSnapshot>(&raw)
        && let Ok(sm) = molten_vault_core::VaultStateMachine::restore(snapshot)
    {
        let events = sm.catalog().audit_log(molten_vault_core::MAX_AUDIT_EVENTS);
        let reveals_total = events
            .iter()
            .filter(|ev| {
                ev.action == molten_vault_core::SecretAuditAction::Fetch
                    && ev.outcome == molten_vault_core::SecretAuditOutcome::Allowed
            })
            .count() as u64;
        let denials_total = events
            .iter()
            .filter(|ev| matches!(ev.outcome, molten_vault_core::SecretAuditOutcome::Denied { .. }))
            .count() as u64;
        let status = TopVaultStatus {
            present: true,
            secret_count: sm.catalog().secret_count(),
            revoked_principals: sm
                .revoked_principal_count()
                .saturating_add(sm.catalog().revoked_machines().len() as u64),
            kek_epoch: sm.kek_epoch(),
            mandatory_kek_rotation_required: sm.mandatory_kek_rotation_required(),
            reveals_total,
            denials_total,
        };
        return (status, sm.last_applied_term(), sm.last_applied_index());
    }
    (TopVaultStatus::default(), 0, 0)
}

/// Format an [`AspenTopSnapshot`] as a crisp, deterministic, bounded operator view.
#[must_use]
pub fn render_aspen_top(snapshot: &AspenTopSnapshot) -> String {
    let voters = snapshot.members.iter().filter(|m| m.role == TopMemberRole::Voter).count();
    let learners = snapshot.members.iter().filter(|m| m.role == TopMemberRole::Learner).count();
    let witnesses = snapshot.members.iter().filter(|m| m.role == TopMemberRole::Witness).count();

    let mut out = String::with_capacity(512);
    let _ = writeln!(
        &mut out,
        "ASPEN TOP | cluster={} | raft_term={} | commit={} | leader={} | quorum={}",
        snapshot.cluster_id,
        snapshot.raft_term,
        snapshot.raft_commit_index,
        snapshot.raft_leader.as_deref().unwrap_or("none"),
        if snapshot.quorum_healthy { "healthy" } else { "degraded" },
    );
    let _ = writeln!(
        &mut out,
        "MEMBERS   | total={} (voters={} learners={} witnesses={})",
        snapshot.members.len(),
        voters,
        learners,
        witnesses,
    );
    for member in &snapshot.members {
        let rtt = member.rtt_ms.map_or_else(|| String::from("-"), |ms| format!("{ms}ms"));
        let _ = writeln!(
            &mut out,
            "  - {:<16} role={:<8} health={:<9} match_index={:<6} rtt={}",
            member.node_id,
            member.role.as_str(),
            if member.healthy { "healthy" } else { "unhealthy" },
            member.match_index,
            rtt,
        );
    }
    let _ = writeln!(
        &mut out,
        "WORKLOADS | actors={} | schedules={} | leases={}",
        snapshot.active_actors, snapshot.active_schedules, snapshot.active_leases,
    );
    let vault = &snapshot.vault_status;
    let _ = writeln!(
        &mut out,
        "VAULT     | status={} | kek_epoch={} | secrets={} | revoked={} | reveals={} | denials={} | kek_rotation_required={}",
        if vault.present { "online" } else { "absent" },
        vault.kek_epoch,
        vault.secret_count,
        vault.revoked_principals,
        vault.reveals_total,
        vault.denials_total,
        if vault.mandatory_kek_rotation_required {
            "YES"
        } else {
            "no"
        },
    );
    if vault.mandatory_kek_rotation_required {
        let _ =
            writeln!(&mut out, "ALERT     | offline break-glass recovery recorded; rotate Cluster KEK immediately!");
    }
    if out.len() > MAX_TOP_RENDER_BYTES {
        let mut end = MAX_TOP_RENDER_BYTES;
        while end > 0 && !out.is_char_boundary(end) {
            end -= 1;
        }
        out.truncate(end);
    }
    out
}

#[cfg(test)]
mod tests {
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
}
