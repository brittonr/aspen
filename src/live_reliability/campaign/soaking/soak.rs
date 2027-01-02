//! Resource-soak evaluation for the `bounded-resources` evidence class: parses per-host
//! `systemctl show` samples of the coordination unit and checks that every declared host was
//! sampled across the declared span, never restarted, and stayed within finite declared limits.
//! The report is evidence only; it grants no production admission.

pub const REPORT_SCHEMA: &str = "molten.live-cohort-soak-report.v1";
pub const UNIT: &str = "molten-coordination.service";
/// The `systemctl show -p` argument; one sample requires each property exactly once.
pub const PROPERTIES: &str =
    "MainPID,NRestarts,ActiveState,MemoryCurrent,MemoryPeak,MemoryMax,TasksCurrent,TasksMax,CPUUsageNSec,LimitNOFILE";
const MAX_HOST_BYTES: usize = 253;
const NS_PER_MS: u64 = 1_000_000;

/// One timestamped observation of the coordination unit on one host.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Sample {
    pub host: String,
    pub at_ns: u64,
    pub main_pid: u64,
    pub restarts: u64,
    pub active_state: String,
    pub memory_current: u64,
    pub memory_peak: u64,
    /// `None` is systemd's `infinity`: no declared limit.
    pub memory_max: Option<u64>,
    pub tasks_current: u64,
    pub tasks_max: Option<u64>,
    pub cpu_usage_ns: u64,
    pub limit_nofile: Option<u64>,
    pub fds: u64,
    pub redb_bytes: u64,
}

/// The soak profile a campaign declares before sampling.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Declared {
    pub hosts: std::collections::BTreeSet<String>,
    pub duration_ms: u64,
    pub interval_ms: u64,
    pub max_gap_ms: u64,
    pub redb_max_bytes: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Report {
    pub schema: String,
    pub declared: Declared,
    pub hosts: Vec<HostReport>,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HostReport {
    pub host: String,
    pub samples: u64,
    pub first_ns: u64,
    pub last_ns: u64,
    pub span_ms: u64,
    pub largest_gap_ms: u64,
    pub main_pid: u64,
    pub restarts: u64,
    pub max_memory_current: u64,
    pub max_memory_peak: u64,
    pub max_tasks: u64,
    pub max_fds: u64,
    pub max_redb_bytes: u64,
    pub memory_max: u64,
    pub tasks_max: u64,
    #[serde(rename = "limit_nofile")]
    pub nofile_cap: u64,
}

/// Declares `Issue` and its stable kebab-case `as_str` names from one list.
macro_rules! issues {
    ($($variant:ident => $name:literal),* $(,)?) => {
        #[derive(Debug, Clone, Copy, PartialEq, Eq)]
        pub enum Issue {
            $($variant,)*
        }

        impl Issue {
            pub const fn as_str(self) -> &'static str {
                match self {
                    $(Self::$variant => $name,)*
                }
            }
        }
    };
}

issues! {
    Host => "host", Line => "line", Key => "key", DuplicateKey => "duplicate-key", MissingKey => "missing-key",
    NotSet => "not-set", Number => "number", Hosts => "hosts", Duration => "duration", Interval => "interval",
    UndeclaredHost => "undeclared-host", UnsampledHost => "unsampled-host", Order => "order", Gap => "gap",
    Span => "span", Inactive => "inactive", Restart => "restart", Unbounded => "unbounded",
    LimitChanged => "limit-changed", Memory => "memory", Tasks => "tasks", Fds => "fds", Redb => "redb",
}

impl core::fmt::Display for Issue {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        formatter.write_str(self.as_str())
    }
}

impl core::error::Error for Issue {}

#[derive(Clone, Copy)]
pub struct SampleInput<'a> {
    pub host: &'a str,
    pub at_ns: u64,
    pub show: &'a str,
    pub fds: u64,
    pub redb_bytes: u64,
}

/// Parses the stdout of `systemctl show -p <PROPERTIES> molten-coordination.service`.
pub fn parse_sample(input: SampleInput<'_>) -> Result<Sample, Issue> {
    if !host_admitted(input.host) {
        return Err(Issue::Host);
    }
    let fields = properties(input.show)?;
    debug_assert!(!input.host.is_empty());
    debug_assert!(!fields.is_empty());
    Ok(Sample {
        host: input.host.to_owned(),
        at_ns: input.at_ns,
        main_pid: current(&fields, "MainPID")?,
        restarts: current(&fields, "NRestarts")?,
        active_state: value(&fields, "ActiveState")?.to_owned(),
        memory_current: current(&fields, "MemoryCurrent")?,
        memory_peak: current(&fields, "MemoryPeak")?,
        memory_max: limit(&fields, "MemoryMax")?,
        tasks_current: current(&fields, "TasksCurrent")?,
        tasks_max: limit(&fields, "TasksMax")?,
        cpu_usage_ns: current(&fields, "CPUUsageNSec")?,
        limit_nofile: limit(&fields, "LimitNOFILE")?,
        fds: input.fds,
        redb_bytes: input.redb_bytes,
    })
}

/// Checks the declared soak against every sample and reports per-host coverage and maxima.
// r[impl molten.testing.live_reliability_campaign_non_claims]
pub fn evaluate(declared: &Declared, samples: &[Sample]) -> Result<Report, Issue> {
    validate_declared(declared)?;
    let mut series: std::collections::BTreeMap<&str, Vec<&Sample>> = std::collections::BTreeMap::new();
    for sample in samples {
        if !declared.hosts.contains(&sample.host) {
            return Err(Issue::UndeclaredHost);
        }
        series.entry(sample.host.as_str()).or_default().push(sample);
    }
    let mut hosts = Vec::with_capacity(declared.hosts.len());
    for host in &declared.hosts {
        let host_series = series.get(host.as_str()).ok_or(Issue::UnsampledHost)?;
        hosts.push(evaluate_host(declared, host_series)?);
    }
    debug_assert_eq!(hosts.len(), declared.hosts.len());
    debug_assert!(!hosts.is_empty());
    Ok(Report {
        schema: REPORT_SCHEMA.to_owned(),
        declared: declared.clone(),
        hosts,
    })
}

fn host_admitted(host: &str) -> bool {
    let is_charset = host.bytes().all(|byte| byte.is_ascii_alphanumeric() || b"-._:".contains(&byte));
    (1..=MAX_HOST_BYTES).contains(&host.len()) && is_charset
}

fn properties(show: &str) -> Result<std::collections::BTreeMap<&str, &str>, Issue> {
    let mut fields = std::collections::BTreeMap::new();
    for line in show.lines().filter(|line| !line.is_empty()) {
        let (key, text) = line.split_once('=').ok_or(Issue::Line)?;
        if !PROPERTIES.split(',').any(|property| property == key) {
            return Err(Issue::Key);
        }
        if fields.insert(key, text).is_some() {
            return Err(Issue::DuplicateKey);
        }
    }
    Ok(fields)
}

fn value<'a>(fields: &std::collections::BTreeMap<&str, &'a str>, key: &str) -> Result<&'a str, Issue> {
    fields.get(key).copied().ok_or(Issue::MissingKey)
}
fn current(fields: &std::collections::BTreeMap<&str, &str>, key: &str) -> Result<u64, Issue> {
    numeric(value(fields, key)?)
}
fn limit(fields: &std::collections::BTreeMap<&str, &str>, key: &str) -> Result<Option<u64>, Issue> {
    match value(fields, key)? {
        "infinity" => Ok(None),
        text => numeric(text).map(Some),
    }
}
fn numeric(text: &str) -> Result<u64, Issue> {
    if text == "[not set]" {
        return Err(Issue::NotSet);
    }
    if text.is_empty() || !text.bytes().all(|byte| byte.is_ascii_digit()) {
        return Err(Issue::Number);
    }
    text.parse().map_err(|_| Issue::Number)
}
fn first_failed<const N: usize>(checks: [(bool, Issue); N]) -> Result<(), Issue> {
    checks.into_iter().find(|(held, _)| !held).map_or(Ok(()), |(_, issue)| Err(issue))
}
fn validate_declared(declared: &Declared) -> Result<(), Issue> {
    let has_hosts = !declared.hosts.is_empty() && declared.hosts.iter().all(|host| host_admitted(host));
    first_failed([
        (has_hosts, Issue::Hosts),
        (declared.duration_ms > 0, Issue::Duration),
        ((1..=declared.max_gap_ms).contains(&declared.interval_ms), Issue::Interval),
    ])
}
#[derive(PartialEq, Eq)]
struct Limits {
    memory: u64,
    tasks: u64,
    nofile: u64,
}
fn limits(sample: &Sample) -> Result<Limits, Issue> {
    let (Some(memory), Some(tasks), Some(nofile)) = (sample.memory_max, sample.tasks_max, sample.limit_nofile) else {
        return Err(Issue::Unbounded);
    };
    Ok(Limits { memory, tasks, nofile })
}

fn evaluate_host(declared: &Declared, series: &[&Sample]) -> Result<HostReport, Issue> {
    let (first, last) = (series[0], series[series.len().saturating_sub(1)]);
    let declared_limits = limits(first)?;
    for sample in series {
        first_failed([
            (sample.active_state == "active", Issue::Inactive),
            (sample.main_pid != 0, Issue::Inactive),
            (sample.main_pid == first.main_pid, Issue::Restart),
            (sample.restarts == first.restarts, Issue::Restart),
        ])?;
        if limits(sample)? != declared_limits {
            return Err(Issue::LimitChanged);
        }
        within(declared, &declared_limits, sample)?;
    }
    for pair in series.windows(2) {
        let gap = pair[1].at_ns.checked_sub(pair[0].at_ns).filter(|gap| *gap > 0).ok_or(Issue::Order)?;
        if gap > declared.max_gap_ms.saturating_mul(NS_PER_MS) {
            return Err(Issue::Gap);
        }
    }
    if last.at_ns.saturating_sub(first.at_ns) < declared.duration_ms.saturating_mul(NS_PER_MS) {
        return Err(Issue::Span);
    }
    debug_assert!(!series.is_empty());
    debug_assert!(last.at_ns >= first.at_ns);
    Ok(summarize(series, &declared_limits))
}

fn within(declared: &Declared, limits: &Limits, sample: &Sample) -> Result<(), Issue> {
    first_failed([
        (sample.memory_current <= limits.memory, Issue::Memory),
        (sample.memory_peak <= limits.memory, Issue::Memory),
        (sample.tasks_current <= limits.tasks, Issue::Tasks),
        (sample.fds <= limits.nofile, Issue::Fds),
        (sample.redb_bytes <= declared.redb_max_bytes, Issue::Redb),
    ])
}

fn summarize(series: &[&Sample], limits: &Limits) -> HostReport {
    let (first, last) = (series[0], series[series.len().saturating_sub(1)]);
    let max = |field: fn(&Sample) -> u64| series.iter().map(|sample| field(sample)).max().unwrap_or(0);
    let largest_gap = series.windows(2).map(|pair| pair[1].at_ns.saturating_sub(pair[0].at_ns)).max().unwrap_or(0);
    debug_assert!(!series.is_empty());
    debug_assert!(last.at_ns >= first.at_ns);
    HostReport {
        host: first.host.clone(),
        samples: series.len() as u64,
        first_ns: first.at_ns,
        last_ns: last.at_ns,
        span_ms: last.at_ns.saturating_sub(first.at_ns) / NS_PER_MS,
        largest_gap_ms: largest_gap / NS_PER_MS,
        main_pid: first.main_pid,
        restarts: first.restarts,
        max_memory_current: max(|sample| sample.memory_current),
        max_memory_peak: max(|sample| sample.memory_peak),
        max_tasks: max(|sample| sample.tasks_current),
        max_fds: max(|sample| sample.fds),
        max_redb_bytes: max(|sample| sample.redb_bytes),
        memory_max: limits.memory,
        tasks_max: limits.tasks,
        nofile_cap: limits.nofile,
    }
}
