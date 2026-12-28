## ADDED Requirements

### Requirement: Hosted system-extension executor runs molten.wasm.component.fabric.v1 components with bounded host futures
r[molten.system_extension.fabric_component_execution] `system_extension::component::Executor` (`crates/molten-runtime-shell/src/extension/`) MUST host `molten.wasm.component.fabric.v1` Wasmtime 49 components as supervised extensions and actors backed by the unified node daemon's live dataspace, actor router, Prolly state store, durable `iroh-blobs`, and logical clock ports. Every effectful host future MUST be governed by an independently operated deadline and cancellation owner in addition to guest fuel and epoch bounds so an unresponsive remote call cannot stall OS worker threads or leave unrecorded state.

#### Scenario: Hosted Wasm extension checkpoints and fences stale work across upgrade
- GIVEN an admitted `molten.wasm.component.fabric.v1` system extension installed on the live node daemon
- WHEN it processes requests, checkpoints state to Prolly/Redb, and upgrades to generation `G+1`
- THEN delayed work from generation `G` is fenced out and generation `G+1` resumes cleanly from the verified checkpoint.

#### Scenario: Never-ready remote hostcall terminates within independent host deadline with explicit uncertainty
- GIVEN a hosted component invoking `actor.call` against a remote peer whose future never resolves
- WHEN the independent host deadline expires
- THEN the host cancels the future within budget without blocking the executor thread, poisons the session, and persists an explicit `Uncertain` outcome if submission occurred.
