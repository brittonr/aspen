use super::*;

#[derive(Clone, Copy)]
#[octet::sealed_enum]
enum PromMetricKind {
    Gauge,
    Counter,
}

impl PromMetricKind {
    const fn as_str(self) -> &'static str {
        match self {
            Self::Gauge => "gauge",
            Self::Counter => "counter",
        }
    }
}

struct PromMetric {
    name: &'static str,
    help: &'static str,
    kind: PromMetricKind,
}

pub(super) struct PromWriter {
    pub(super) out: String,
    node_label: String,
}

impl PromWriter {
    pub(super) fn new(node_label: String) -> Self {
        Self {
            out: String::with_capacity(1_024),
            node_label,
        }
    }

    pub(super) fn write_snapshot_metrics(&mut self, snapshot: &MetricsSnapshot) {
        self.write_cluster_metrics(snapshot);
        self.write_vault_and_runtime_metrics(snapshot);
    }

    fn write_cluster_metrics(&mut self, snapshot: &MetricsSnapshot) {
        let start_len = self.out.len();
        self.push(
            &PromMetric {
                name: "aspen_raft_term",
                help: "Current Raft consensus term.",
                kind: PromMetricKind::Gauge,
            },
            snapshot.raft_term,
        );
        self.push(
            &PromMetric {
                name: "aspen_raft_commit_index",
                help: "Highest committed Raft log index.",
                kind: PromMetricKind::Counter,
            },
            snapshot.raft_commit_index,
        );
        self.push_role(snapshot.raft_role.as_str());
        self.push(
            &PromMetric {
                name: "aspen_peers_healthy",
                help: "Number of healthy cluster peers.",
                kind: PromMetricKind::Gauge,
            },
            snapshot.peers_healthy,
        );
        self.push(
            &PromMetric {
                name: "aspen_peers_total",
                help: "Total configured cluster peers.",
                kind: PromMetricKind::Gauge,
            },
            snapshot.peers_total,
        );
        debug_assert!(self.out.len() > start_len);
        debug_assert!(self.out.ends_with('\n'));
    }

    fn write_vault_and_runtime_metrics(&mut self, snapshot: &MetricsSnapshot) {
        let start_len = self.out.len();
        self.push(
            &PromMetric {
                name: "aspen_vault_reveals_total",
                help: "Total authorized vault secret reveals.",
                kind: PromMetricKind::Counter,
            },
            snapshot.vault_reveals_total,
        );
        self.push(
            &PromMetric {
                name: "aspen_vault_denials_total",
                help: "Total denied vault secret access attempts.",
                kind: PromMetricKind::Counter,
            },
            snapshot.vault_denials_total,
        );
        self.push(
            &PromMetric {
                name: "aspen_vault_kek_rotation_required",
                help: "1 if post-break-glass KEK rotation is mandatory.",
                kind: PromMetricKind::Gauge,
            },
            u64::from(snapshot.mandatory_kek_rotation_required),
        );
        self.push(
            &PromMetric {
                name: "aspen_actors_active",
                help: "Number of active hosted actors.",
                kind: PromMetricKind::Gauge,
            },
            snapshot.actors_active,
        );
        self.push(
            &PromMetric {
                name: "aspen_schedules_active",
                help: "Number of active schedules.",
                kind: PromMetricKind::Gauge,
            },
            snapshot.schedules_active,
        );
        self.push(
            &PromMetric {
                name: "aspen_leases_active",
                help: "Number of active leases.",
                kind: PromMetricKind::Gauge,
            },
            snapshot.leases_active,
        );
        debug_assert!(self.out.len() > start_len);
        debug_assert!(self.out.ends_with('\n'));
    }

    fn push(&mut self, metric: &PromMetric, value: u64) {
        self.out.push_str(&format!(
            "# HELP {} {}\n# TYPE {} {}\n{}{{node=\"{}\"}} {value}\n",
            metric.name,
            metric.help,
            metric.name,
            metric.kind.as_str(),
            metric.name,
            self.node_label
        ));
    }

    fn push_role(&mut self, role: &str) {
        self.out.push_str(&format!(
            "# HELP aspen_raft_role Active Raft role indicator (1 for active role).\n# TYPE aspen_raft_role \
             gauge\naspen_raft_role{{node=\"{}\",role=\"{role}\"}} 1\n",
            self.node_label
        ));
    }

    pub(super) fn write_compute_metrics(&mut self, compute_metrics: &crate::compute_agent::ComputeMetricsSnapshot) {
        let start_len = self.out.len();
        self.push(
            &PromMetric {
                name: "aspen_compute_offers_published_total",
                help: "Total periodic compute offers published.",
                kind: PromMetricKind::Counter,
            },
            compute_metrics.offers_published_total,
        );
        self.push(
            &PromMetric {
                name: "aspen_compute_offer_revision",
                help: "Latest published compute offer revision.",
                kind: PromMetricKind::Gauge,
            },
            compute_metrics.last_offer_revision,
        );
        self.push(
            &PromMetric {
                name: "aspen_compute_pools_advertised",
                help: "Number of advertised hardware compute pools.",
                kind: PromMetricKind::Gauge,
            },
            compute_metrics.pools_advertised,
        );
        self.push(
            &PromMetric {
                name: "aspen_compute_reservations_active",
                help: "Active compute reservations held by node.",
                kind: PromMetricKind::Gauge,
            },
            compute_metrics.reservations_active,
        );
        self.push(
            &PromMetric {
                name: "aspen_compute_reservations_reaped_total",
                help: "Total expired compute reservations reaped.",
                kind: PromMetricKind::Counter,
            },
            compute_metrics.reservations_reaped_total,
        );
        debug_assert!(self.out.len() > start_len);
        debug_assert!(self.out.ends_with('\n'));
    }
}
