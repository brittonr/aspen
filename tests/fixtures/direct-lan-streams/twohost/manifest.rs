use crate::*;

pub const FILE: &str = "run-manifest.preserves";
pub const TEXT_FILE: &str = "run-manifest.txt";
pub const EVIDENCE_LABEL: &str = "fabric-direct-stream-evidence-v1";
const EVIDENCE_ARITY: usize = 31;
const MAX_DETAIL_BYTES: usize = 2048;

/// The fields of one native evidence record that the run manifest repeats for review.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EvidenceSummary {
    pub evidence_ref: String,
    pub actual_peer: String,
    pub delivery: String,
    pub terminal: String,
    pub path: String,
    pub sent_bytes: u64,
    pub received_bytes: u64,
    pub duration_ms: u64,
}

impl EvidenceSummary {
    fn value(&self) -> preserves::IOValue {
        molten::codec::record("evidence", vec![
            molten::codec::string(&self.evidence_ref),
            molten::codec::string(&self.actual_peer),
            molten::codec::string(&self.delivery),
            molten::codec::string(&self.terminal),
            molten::codec::string(&self.path),
            molten::codec::u64_value(self.sent_bytes),
            molten::codec::u64_value(self.received_bytes),
            molten::codec::u64_value(self.duration_ms),
        ])
    }
}

pub fn summarize(bytes: &[u8]) -> TestResult<EvidenceSummary> {
    let value = molten::codec::parse_canonical_bytes(bytes)?;
    let fields = value
        .collect_simple_record(EVIDENCE_LABEL, Some(EVIDENCE_ARITY))
        .ok_or("retained output is not direct-stream evidence")?;
    let text = |index: usize| molten::codec::required_string_field(&fields[index], EVIDENCE_LABEL);
    let number = |index: usize| -> TestResult<u64> { Ok(fields[index].as_u64().ok_or("unsigned evidence field")??) };
    Ok(EvidenceSummary {
        evidence_ref: molten::codec::canonical_hash(&value)?,
        actual_peer: text(6)?,
        delivery: text(12)?,
        terminal: text(13)?,
        path: text(14)?,
        sent_bytes: number(15)?,
        received_bytes: number(16)?,
        duration_ms: number(21)?,
    })
}

/// One case's result: passed with its native evidence summaries, or failed with a redacted
/// diagnostic.
pub struct CaseRecord {
    pub name: String,
    pub failure: Option<String>,
    pub wall_ms: u64,
    pub listener: Option<EvidenceSummary>,
    pub client: Option<EvidenceSummary>,
}

impl CaseRecord {
    pub fn observe(
        name: &str,
        outcome: TestResult<CaseArtifacts>,
        wall_ms: u64,
        identities: &config::Identities,
        redactions: &[(String, &'static str)],
    ) -> Self {
        match outcome.and_then(|artifacts| summaries(&artifacts, identities)) {
            Ok((listener, client)) => Self {
                name: name.to_owned(),
                failure: None,
                wall_ms,
                listener,
                client,
            },
            Err(error) => {
                eprintln!("two-host case {name} failed: {error}");
                Self {
                    name: name.to_owned(),
                    failure: Some(redact(&error.to_string(), redactions)),
                    wall_ms,
                    listener: None,
                    client: None,
                }
            }
        }
    }

    pub fn is_passed(&self) -> bool {
        self.failure.is_none()
    }

    fn value(&self) -> preserves::IOValue {
        let summary = |summary: &Option<EvidenceSummary>| match summary {
            Some(summary) => summary.value(),
            None => molten::codec::record("no-evidence", vec![]),
        };
        molten::codec::record("case", vec![
            molten::codec::string(&self.name),
            molten::codec::string(if self.is_passed() { "passed" } else { "failed" }),
            molten::codec::string(self.failure.as_deref().unwrap_or("")),
            molten::codec::u64_value(self.wall_ms),
            summary(&self.listener),
            summary(&self.client),
        ])
    }
}

/// Each side's evidence must name the other host's key as the authenticated peer, and any delivered
/// stream must have used the `direct-ip` path.
fn summaries(
    artifacts: &CaseArtifacts,
    identities: &config::Identities,
) -> TestResult<(Option<EvidenceSummary>, Option<EvidenceSummary>)> {
    let listener = artifacts.listener.as_deref().map(summarize).transpose()?;
    let client = artifacts.client.as_deref().map(summarize).transpose()?;
    require_cross_host(listener.as_ref(), &identities.client)?;
    require_cross_host(client.as_ref(), &identities.listener)?;
    Ok((listener, client))
}

fn require_cross_host(summary: Option<&EvidenceSummary>, expected_peer: &str) -> TestResult {
    let Some(summary) = summary else {
        return Ok(());
    };
    if summary.actual_peer != "not-authenticated" && summary.actual_peer != expected_peer {
        return Err("evidence authenticated a peer other than the other host's key".into());
    }
    if summary.delivery == "delivered" && summary.path != "direct-ip" {
        return Err("delivered two-host stream did not use the direct-ip path".into());
    }
    Ok(())
}

/// Replaces host-local paths with placeholders and bounds the diagnostic.
pub fn redact(text: &str, redactions: &[(String, &'static str)]) -> String {
    let mut redacted = text.to_owned();
    for (needle, placeholder) in redactions.iter().filter(|(needle, _)| !needle.is_empty()) {
        redacted = redacted.replace(needle.as_str(), placeholder);
    }
    let mut end = redacted.len().min(MAX_DETAIL_BYTES);
    while !redacted.is_char_boundary(end) {
        end = end.saturating_sub(1);
    }
    redacted.truncate(end);
    redacted
}

pub struct Run<'a> {
    pub settings: &'a twohost::settings::RunSpec,
    pub run_id: &'a str,
    pub listener: &'a twohost::identity::HostObservation,
    pub client: &'a twohost::identity::HostObservation,
    pub cases: &'a [CaseRecord],
    pub started_ms: u64,
    pub finished_ms: u64,
}

pub fn value(run: &Run<'_>) -> preserves::IOValue {
    let settings = run.settings;
    let passed = run.cases.iter().filter(|case| case.is_passed()).count() as u64;
    let listener_summaries = run.cases.iter().filter_map(|case| case.listener.as_ref());
    let stream_bytes = listener_summaries
        .clone()
        .map(|summary| summary.sent_bytes.saturating_add(summary.received_bytes))
        .sum();
    let stream_ms = listener_summaries.map(|summary| summary.duration_ms).sum();
    debug_assert!(!run.run_id.is_empty());
    debug_assert!(passed <= run.cases.len() as u64);
    molten::codec::record("fabric-direct-stream-two-host-run-v1", vec![
        molten::codec::string("molten.fabric.transport.direct-stream-two-host-run.v1"),
        molten::codec::string(run.run_id),
        molten::codec::record("source", vec![
            molten::codec::string(&settings.source_revision),
            molten::codec::string(&settings.build_ref),
            molten::codec::string(&run.listener.binary_ref),
        ]),
        molten::codec::record("transport", vec![
            molten::codec::string(config::PROFILE_ID),
            molten::codec::string("direct-ip"),
            molten::codec::string("relay-disabled"),
            molten::codec::string("discovery-disabled"),
            molten::codec::string("explicit-unicast-bind"),
            molten::codec::u64_value(u64::from(settings.listener_port)),
        ]),
        host("listener", run.listener, address(settings.listener_ip, Some(settings.listener_port))),
        host("client", run.client, address(settings.client_ip, None)),
        molten::codec::sequence(run.cases.iter().map(CaseRecord::value).collect()),
        molten::codec::record("totals", vec![
            molten::codec::u64_value(run.cases.len() as u64),
            molten::codec::u64_value(passed),
            molten::codec::u64_value((run.cases.len() as u64).saturating_sub(passed)),
            molten::codec::u64_value(stream_bytes),
            molten::codec::u64_value(stream_ms),
        ]),
        molten::codec::u64_value(run.started_ms),
        molten::codec::u64_value(run.finished_ms),
        molten::codec::string("not-kiln-or-cloud-hypervisor-qualification"),
        molten::codec::string("not-vm-migration-resume-or-placement-authority"),
        molten::codec::string("not-throughput-wan-or-nat-qualification"),
    ])
}

/// Host names and LAN addresses are host-specific material that published evidence must not carry
/// (CONTRIBUTING.md, "Publishing evidence"). The manifest binds them by BLAKE3 of their exact text
/// instead, so the operator can check them against the private settings; EndpointIds, the
/// machine-id digest and the kernel release are recorded as they are.
fn host(
    role: &str,
    observation: &twohost::identity::HostObservation,
    address: preserves::IOValue,
) -> preserves::IOValue {
    molten::codec::record("host", vec![
        molten::codec::string(role),
        molten::codec::string(&observation.endpoint_id),
        molten::codec::string(text_ref(&observation.hostname)),
        molten::codec::string(&observation.machine_ref),
        molten::codec::string(&observation.kernel),
        address,
    ])
}

/// `<address class blake3("<ip>" or "<ip>:<port>") port-or-"ephemeral">`.
fn address(ip: std::net::IpAddr, port: Option<u16>) -> preserves::IOValue {
    let (text, port) = match port {
        Some(port) => (std::net::SocketAddr::new(ip, port).to_string(), molten::codec::u64_value(u64::from(port))),
        None => (ip.to_string(), molten::codec::string("ephemeral")),
    };
    molten::codec::record("address", vec![
        molten::codec::string(address_class(ip)),
        molten::codec::string(text_ref(&text)),
        port,
    ])
}

pub fn address_class(ip: std::net::IpAddr) -> &'static str {
    match ip {
        std::net::IpAddr::V4(v4) if v4.is_private() => "private-ipv4",
        std::net::IpAddr::V4(v4) if v4.octets()[0] == 100 && v4.octets()[1] & 0xc0 == 64 => "shared-ipv4",
        std::net::IpAddr::V4(_) => "public-ipv4",
        std::net::IpAddr::V6(v6) if v6.is_unique_local() => "unique-local-ipv6",
        std::net::IpAddr::V6(_) => "global-ipv6",
    }
}

pub fn text_ref(text: &str) -> String {
    format!("blake3:{}", blake3::hash(text.as_bytes()).to_hex())
}

/// Writes the canonical manifest and its text rendering, create-only, into the run's evidence
/// directory.
pub fn write(run: &Run<'_>) -> TestResult {
    let value = value(run);
    let directory = &run.settings.evidence_dir;
    create_new(&directory.join(FILE), &molten::codec::canonical_bytes(&value)?)?;
    create_new(&directory.join(TEXT_FILE), format!("{}\n", molten::codec::to_text(&value)?).as_bytes())
}

fn create_new(path: &std::path::Path, bytes: &[u8]) -> TestResult {
    let mut file = std::fs::OpenOptions::new().write(true).create_new(true).open(path)?;
    std::io::Write::write_all(&mut file, bytes)?;
    Ok(())
}
