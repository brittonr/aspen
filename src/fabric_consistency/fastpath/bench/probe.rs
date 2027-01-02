//! The harness's measurement probes: the monotonic clock and procfs. CPU time and peak resident
//! memory come from each replica process's own procfs entries; network bytes are the loopback
//! interface's transmit counter of the harness's network namespace, which also counts any other
//! loopback traffic in that namespace. Every probe fails closed on an unreadable or malformed
//! entry. Linux only, like the distinct-process harness it measures.

/// The kernel's user-visible clock tick (`USER_HZ`), the unit of procfs CPU times on Linux.
const USER_HZ: u64 = 100;
const MICROS_PER_SECOND: u64 = 1_000_000;
/// `utime` and `stime` are the 12th and 13th fields after the parenthesized command name.
const UTIME_AFTER_COMMAND: usize = 11;
const STIME_AFTER_COMMAND: usize = 12;
/// Transmit bytes are the ninth counter of a `/proc/net/dev` interface line.
const TRANSMIT_BYTES_FIELD: usize = 8;
const LOOPBACK_INTERFACE: &str = "lo:";

/// The resource use of one replica process over its life so far.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct ChildSample {
    pub(super) cpu_micros: u64,
    pub(super) peak_rss_kib: u64,
}

/// The harness clock.
pub(super) fn now() -> std::time::Instant {
    std::time::Instant::now()
}

/// Whole microseconds since `start`, saturating.
pub(super) fn micros_since(start: std::time::Instant) -> u64 {
    u64::try_from(start.elapsed().as_micros()).unwrap_or(u64::MAX)
}

fn invalid(message: &str) -> crate::failures::Failure {
    crate::failures::Failure::invalid_harness(message)
}

fn read(path: &str) -> crate::failures::Result<String> {
    std::fs::read_to_string(path).map_err(crate::failures::Failure::from)
}

fn count(value: &str, what: crate::codec::FieldLabel<'_>) -> crate::failures::Result<u64> {
    value.parse().map_err(|_| invalid(what.0))
}

/// User plus system CPU time of a `/proc/<pid>/stat` line, in microseconds.
pub(super) fn cpu_micros_of_stat(stat: &str) -> crate::failures::Result<u64> {
    let (_, after_command) = stat.rsplit_once(") ").ok_or_else(|| invalid("procfs stat has no command name"))?;
    let fields: Vec<&str> = after_command.split_whitespace().collect();
    let field = |index: usize| fields.get(index).copied().ok_or_else(|| invalid("procfs stat is truncated"));
    let user = count(field(UTIME_AFTER_COMMAND)?, crate::codec::FieldLabel("procfs utime"))?;
    let system = count(field(STIME_AFTER_COMMAND)?, crate::codec::FieldLabel("procfs stime"))?;
    Ok(user.saturating_add(system).saturating_mul(MICROS_PER_SECOND / USER_HZ))
}

/// The `VmHWM` (peak resident set) of a `/proc/<pid>/status` file, in KiB.
pub(super) fn peak_rss_kib_of_status(status: &str) -> crate::failures::Result<u64> {
    let line = status
        .lines()
        .find_map(|line| line.strip_prefix("VmHWM:"))
        .ok_or_else(|| invalid("procfs status has no VmHWM"))?;
    let value = line.trim().strip_suffix("kB").ok_or_else(|| invalid("procfs VmHWM is not in kB"))?;
    count(value.trim(), crate::codec::FieldLabel("procfs VmHWM"))
}

/// The loopback transmit bytes of a `/proc/net/dev` table.
pub(super) fn loopback_bytes_of_dev(dev: &str) -> crate::failures::Result<u64> {
    let counters = dev
        .lines()
        .find_map(|line| line.trim_start().strip_prefix(LOOPBACK_INTERFACE))
        .ok_or_else(|| invalid("procfs net/dev has no loopback interface"))?;
    let field = counters
        .split_whitespace()
        .nth(TRANSMIT_BYTES_FIELD)
        .ok_or_else(|| invalid("procfs loopback counters are truncated"))?;
    count(field, crate::codec::FieldLabel("procfs loopback transmit bytes"))
}

/// The CPU time and peak memory of the live process `pid`.
pub(super) fn sample_pid(pid: u64) -> crate::failures::Result<ChildSample> {
    Ok(ChildSample {
        cpu_micros: cpu_micros_of_stat(&read(&format!("/proc/{pid}/stat"))?)?,
        peak_rss_kib: peak_rss_kib_of_status(&read(&format!("/proc/{pid}/status"))?)?,
    })
}

/// The loopback transmit bytes of this process's network namespace.
pub(super) fn loopback_bytes() -> crate::failures::Result<u64> {
    loopback_bytes_of_dev(&read("/proc/self/net/dev")?)
}
