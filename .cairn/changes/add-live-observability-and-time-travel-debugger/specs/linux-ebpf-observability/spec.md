## ADDED Requirements

### Requirement: Continuous bounded Linux eBPF host-observation streaming handles collector loss and restart cleanly
r[molten.linux_ebpf_observability.continuous_bounded_stream] Aspen MUST support a continuous bounded capability-rooted Linux eBPF host-observation stream (`LinuxHostObservationStream` in `crates/molten-runtime-shell/src/observability/`) alongside startup reads so `molten node serve` consumes ongoing bounded host observations without blocking node serving. Collector disconnect, truncated/malformed frames, or collector restart MUST transition the stream explicitly to `Unavailable` / `Reconnecting` with gap watermarks and MUST NEVER crash the node daemon or fabricate host observations.

#### Scenario: Live eBPF stream ingests observations and recovers across collector restart
- GIVEN a live node daemon connected to a bounded capability-rooted eBPF collector stream
- WHEN the collector emits valid host observations, terminates abruptly, and later restarts
- THEN the daemon marks the gap explicitly as `Unavailable` during the outage without stalling serving or fabricating zeroed metrics, and cleanly resumes bounded ingestion once the collector restarts.

#### Scenario: Malformed or over-bound eBPF stream frame is rejected without poisoning node serving
- GIVEN a collector emitting an over-bound or malformed observation frame
- WHEN the continuous stream adapter validates the frame
- THEN it rejects the frame with a typed diagnostic, retains prior valid status/unavailability truth, and keeps the node daemon serving normally.
