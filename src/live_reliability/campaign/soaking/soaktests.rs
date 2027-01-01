//! Resource-soak parsing and evaluation; every rule has an admitted and a refused case.

const SHOW: &str = "MainPID=4242\nNRestarts=0\nActiveState=active\nMemoryCurrent=104857600\n\
    MemoryPeak=209715200\nMemoryMax=1073741824\nTasksCurrent=12\nTasksMax=512\nCPUUsageNSec=123456789\n\
    LimitNOFILE=65536\n";
const HOSTS: [&str; 3] = ["aspen1", "aspen3", "britton-desktop"];

/// `SHOW` with `key` replaced by `value`, or removed when `value` is `None`.
fn show_with(key: &str, value: Option<&str>) -> String {
    let line = |line: &str| {
        if let Some((name, _)) = line.split_once('=')
            && name == key
        {
            return value.map(|value| format!("{name}={value}"));
        }
        Some(line.to_owned())
    };
    SHOW.lines().filter_map(line).collect::<Vec<_>>().join("\n")
}

fn parsed(key: &str, value: Option<&str>) -> Result<super::super::soak::Sample, super::super::soak::Issue> {
    super::super::soak::parse_sample("aspen1", 0, &show_with(key, value), 1, 1)
}

fn sample(host: &str, at_ms: u64) -> super::super::soak::Sample {
    super::super::soak::parse_sample(host, at_ms * 1_000_000, SHOW, 100, 1 << 20).expect("fixture sample")
}

fn declared() -> super::super::soak::Declared {
    super::super::soak::Declared {
        hosts: HOSTS.iter().map(|host| (*host).to_owned()).collect(),
        duration_ms: 10_000,
        interval_ms: 1_000,
        max_gap_ms: 2_000,
        redb_max_bytes: 1 << 30,
    }
}

/// One sample per second per host, covering exactly the declared ten seconds.
fn series() -> Vec<super::super::soak::Sample> {
    HOSTS.iter().flat_map(|host| (0..=10).map(move |second| sample(host, second * 1_000))).collect()
}

fn verdict(
    edit: impl FnOnce(&mut super::super::soak::Declared, &mut Vec<super::super::soak::Sample>),
) -> Result<super::super::soak::Report, super::super::soak::Issue> {
    let (mut declared, mut samples) = (declared(), series());
    edit(&mut declared, &mut samples);
    super::super::soak::evaluate(&declared, &samples)
}

fn refused(
    edit: impl FnOnce(&mut super::super::soak::Declared, &mut Vec<super::super::soak::Sample>),
) -> super::super::soak::Issue {
    verdict(edit).expect_err("soak refused")
}

fn at<'a>(
    samples: &'a mut [super::super::soak::Sample],
    host: &str,
    second: u64,
) -> &'a mut super::super::soak::Sample {
    let at_ns = second * 1_000_000_000;
    samples
        .iter_mut()
        .find(|sample| sample.host == host && sample.at_ns == at_ns)
        .expect("fixture sample")
}

#[test]
fn parse_reads_every_property_and_keeps_infinite_limits_as_none() {
    let sample = sample("aspen1", 5);
    assert_eq!((sample.main_pid, sample.restarts, sample.active_state.as_str()), (4242, 0, "active"));
    assert_eq!(
        (sample.memory_current, sample.memory_peak, sample.memory_max),
        (104_857_600, 209_715_200, Some(1 << 30))
    );
    assert_eq!((sample.tasks_current, sample.tasks_max, sample.limit_nofile), (12, Some(512), Some(65_536)));
    assert_eq!(
        (sample.cpu_usage_ns, sample.fds, sample.redb_bytes, sample.at_ns),
        (123_456_789, 100, 1 << 20, 5_000_000)
    );
    for key in ["MemoryMax", "TasksMax", "LimitNOFILE"] {
        let unbounded = parsed(key, Some("infinity")).expect("infinity parses");
        let limits = [unbounded.memory_max, unbounded.tasks_max, unbounded.limit_nofile];
        assert_eq!(limits.iter().filter(|limit| limit.is_none()).count(), 1, "{key}");
    }
    assert_eq!(parsed("MemoryCurrent", Some("infinity")).err(), Some(super::super::soak::Issue::Number));
}

#[test]
fn parse_refuses_not_set_missing_duplicate_and_unknown_properties() {
    for key in [
        "MemoryCurrent",
        "MemoryPeak",
        "TasksCurrent",
        "CPUUsageNSec",
        "MemoryMax",
    ] {
        assert_eq!(parsed(key, Some("[not set]")).err(), Some(super::super::soak::Issue::NotSet), "{key}");
        assert_eq!(parsed(key, None).err(), Some(super::super::soak::Issue::MissingKey), "{key}");
    }
    let duplicated = format!("{SHOW}NRestarts=1\n");
    assert_eq!(
        super::super::soak::parse_sample("aspen1", 0, &duplicated, 1, 1).err(),
        Some(super::super::soak::Issue::DuplicateKey)
    );
    let unknown = format!("{SHOW}Description=coordination\n");
    assert_eq!(
        super::super::soak::parse_sample("aspen1", 0, &unknown, 1, 1).err(),
        Some(super::super::soak::Issue::Key)
    );
    let malformed = format!("{SHOW}garbage\n");
    assert_eq!(
        super::super::soak::parse_sample("aspen1", 0, &malformed, 1, 1).err(),
        Some(super::super::soak::Issue::Line)
    );
}

#[test]
fn parse_refuses_non_decimal_values_and_unbounded_host_names() {
    assert_eq!(parsed("MainPID", Some("18446744073709551615")).map(|sample| sample.main_pid), Ok(u64::MAX));
    for text in ["abc", "+5", "-1", "", "1G", "18446744073709551616"] {
        assert_eq!(parsed("MainPID", Some(text)).err(), Some(super::super::soak::Issue::Number), "{text:?}");
    }
    assert!(super::super::soak::parse_sample(&"h".repeat(253), 0, SHOW, 1, 1).is_ok());
    for host in ["", "aspen 1", "aspen/1", "h".repeat(254).as_str()] {
        assert_eq!(
            super::super::soak::parse_sample(host, 0, SHOW, 1, 1).err(),
            Some(super::super::soak::Issue::Host),
            "{host:?}"
        );
    }
}

// r[verify molten.testing.live_reliability_campaign_non_claims]
#[test]
fn complete_soak_reports_coverage_maxima_and_limits() {
    let report = verdict(|_, samples| at(samples, "aspen3", 4).fds = 400).expect("admitted soak");
    assert_eq!(report.schema, super::super::soak::REPORT_SCHEMA);
    assert_eq!(report.declared, declared());
    let hosts: Vec<&str> = report.hosts.iter().map(|host| host.host.as_str()).collect();
    assert_eq!(hosts, HOSTS);
    let aspen3 = &report.hosts[1];
    assert_eq!((aspen3.samples, aspen3.span_ms, aspen3.largest_gap_ms), (11, 10_000, 1_000));
    assert_eq!((aspen3.max_fds, aspen3.max_memory_peak, aspen3.max_tasks), (400, 209_715_200, 12));
    assert_eq!((aspen3.memory_max, aspen3.tasks_max, aspen3.limit_nofile), (1 << 30, 512, 65_536));
    assert_eq!(report.hosts[0].max_fds, 100);
    assert!(serde_json::to_value(&report).is_ok());
}

#[test]
fn declared_profile_needs_hosts_duration_and_an_interval_within_the_gap() {
    assert!(verdict(|declared, _| declared.interval_ms = declared.max_gap_ms).is_ok());
    assert_eq!(refused(|declared, _| declared.interval_ms = 0), super::super::soak::Issue::Interval);
    assert_eq!(
        refused(|declared, _| declared.interval_ms = declared.max_gap_ms + 1),
        super::super::soak::Issue::Interval
    );
    assert_eq!(refused(|declared, _| declared.duration_ms = 0), super::super::soak::Issue::Duration);
    assert_eq!(refused(|declared, _| declared.hosts.clear()), super::super::soak::Issue::Hosts);
    let misnamed = |declared: &mut super::super::soak::Declared, _: &mut Vec<super::super::soak::Sample>| {
        declared.hosts.insert("bad host".into());
    };
    assert_eq!(refused(misnamed), super::super::soak::Issue::Hosts);
    let unknown = serde_json::json!({"hosts": ["aspen1"], "duration_ms": 1, "interval_ms": 1, "max_gap_ms": 1,
        "redb_max_bytes": 1, "production_admission": "admitted"});
    assert!(serde_json::from_value::<super::super::soak::Declared>(unknown).is_err());
}

#[test]
fn every_declared_host_and_only_declared_hosts_are_sampled() {
    assert_eq!(
        refused(|_, samples| samples.push(sample("intruder", 5_000))),
        super::super::soak::Issue::UndeclaredHost
    );
    assert_eq!(
        refused(|_, samples| samples.retain(|sample| sample.host != "aspen3")),
        super::super::soak::Issue::UnsampledHost
    );
    let subset = |declared: &mut super::super::soak::Declared, samples: &mut Vec<super::super::soak::Sample>| {
        declared.hosts.remove("aspen3");
        samples.retain(|sample| sample.host != "aspen3");
    };
    assert!(verdict(subset).is_ok());
}

#[test]
fn timestamps_increase_within_the_gap_and_cover_the_duration() {
    assert_eq!(refused(|_, samples| samples.swap(3, 4)), super::super::soak::Issue::Order);
    assert_eq!(refused(|_, samples| samples[4].at_ns = samples[3].at_ns), super::super::soak::Issue::Order);
    assert!(verdict(|_, samples| drop(samples.remove(5))).is_ok());
    assert_eq!(refused(|_, samples| drop(samples.drain(5..7))), super::super::soak::Issue::Gap);
    assert_eq!(refused(|_, samples| drop(samples.remove(10))), super::super::soak::Issue::Span);
    let shifted = |_: &mut super::super::soak::Declared, samples: &mut Vec<super::super::soak::Sample>| {
        samples.iter_mut().for_each(|sample| sample.at_ns += 7);
    };
    assert!(verdict(shifted).is_ok());
}

#[test]
fn the_unit_stays_active_without_any_restart() {
    assert_eq!(
        refused(|_, samples| at(samples, "aspen1", 3).active_state = "activating".into()),
        super::super::soak::Issue::Inactive
    );
    let stopped = |_: &mut super::super::soak::Declared, samples: &mut Vec<super::super::soak::Sample>| {
        samples.iter_mut().filter(|sample| sample.host == "aspen1").for_each(|sample| sample.main_pid = 0);
    };
    assert_eq!(refused(stopped), super::super::soak::Issue::Inactive);
    assert_eq!(refused(|_, samples| at(samples, "aspen1", 6).main_pid = 4243), super::super::soak::Issue::Restart);
    assert_eq!(
        refused(|_, samples| at(samples, "britton-desktop", 10).restarts = 1),
        super::super::soak::Issue::Restart
    );
    let restarted_before = |_: &mut super::super::soak::Declared, samples: &mut Vec<super::super::soak::Sample>| {
        samples.iter_mut().filter(|sample| sample.host == "aspen1").for_each(|sample| sample.restarts = 2);
    };
    assert!(verdict(restarted_before).is_ok());
}

#[test]
fn unit_limits_are_finite_and_constant() {
    assert_eq!(
        refused(|_, samples| at(samples, "aspen1", 0).memory_max = None),
        super::super::soak::Issue::Unbounded
    );
    assert_eq!(
        refused(|_, samples| at(samples, "aspen1", 0).tasks_max = None),
        super::super::soak::Issue::Unbounded
    );
    assert_eq!(
        refused(|_, samples| at(samples, "aspen3", 0).limit_nofile = None),
        super::super::soak::Issue::Unbounded
    );
    assert_eq!(
        refused(|_, samples| at(samples, "aspen3", 8).limit_nofile = None),
        super::super::soak::Issue::Unbounded
    );
    assert_eq!(
        refused(|_, samples| at(samples, "aspen3", 8).tasks_max = Some(1_024)),
        super::super::soak::Issue::LimitChanged
    );
    let raised = |_: &mut super::super::soak::Declared, samples: &mut Vec<super::super::soak::Sample>| {
        samples
            .iter_mut()
            .filter(|sample| sample.host == "aspen3")
            .for_each(|sample| sample.tasks_max = Some(1_024));
    };
    assert_eq!(verdict(raised).map(|report| report.hosts[1].tasks_max), Ok(1_024));
}

#[test]
fn every_sample_stays_within_its_limits() {
    let edge = |_: &mut super::super::soak::Declared, samples: &mut Vec<super::super::soak::Sample>| {
        let sample = at(samples, "aspen1", 2);
        (sample.memory_current, sample.memory_peak) = (1 << 30, 1 << 30);
        (sample.tasks_current, sample.fds, sample.redb_bytes) = (512, 65_536, 1 << 30);
    };
    assert!(verdict(edge).is_ok());
    assert_eq!(
        refused(|_, samples| at(samples, "aspen1", 2).memory_current = (1 << 30) + 1),
        super::super::soak::Issue::Memory
    );
    assert_eq!(
        refused(|_, samples| at(samples, "aspen1", 2).memory_peak = (1 << 30) + 1),
        super::super::soak::Issue::Memory
    );
    assert_eq!(refused(|_, samples| at(samples, "aspen1", 2).tasks_current = 513), super::super::soak::Issue::Tasks);
    assert_eq!(refused(|_, samples| at(samples, "aspen1", 2).fds = 65_537), super::super::soak::Issue::Fds);
    assert_eq!(
        refused(|_, samples| at(samples, "aspen1", 2).redb_bytes = (1 << 30) + 1),
        super::super::soak::Issue::Redb
    );
}

// r[verify molten.testing.live_reliability_campaign_non_claims]
#[hegel::test(test_cases = 64)]
fn hegel_bounded_gaps_pass_exactly_when_the_span_covers_the_duration(tc: hegel::TestCase) {
    let gap = hegel::generators::integers::<u64>().min_value(1).max_value(2_000);
    let gaps = tc.draw(hegel::generators::vecs(gap).min_size(1).max_size(16));
    let mut declared = declared();
    declared.hosts = std::collections::BTreeSet::from(["aspen1".to_owned()]);
    let mut at_ms = 0;
    let mut samples = vec![sample("aspen1", 0)];
    for gap in gaps {
        at_ms += gap;
        samples.push(sample("aspen1", at_ms));
    }
    let outcome = super::super::soak::evaluate(&declared, &samples);
    if at_ms >= declared.duration_ms {
        assert_eq!(outcome.map(|report| report.hosts[0].span_ms), Ok(at_ms));
    } else {
        assert_eq!(outcome.err(), Some(super::super::soak::Issue::Span));
    }
}
