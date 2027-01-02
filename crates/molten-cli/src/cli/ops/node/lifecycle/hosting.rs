//! Actual node-loop ownership of admitted native supervisors and journal locks.

#[path = "hosting/control.rs"]
pub(super) mod control;
#[path = "hosting/linuxobservation.rs"]
mod linuxobservation;

pub(super) struct Session {
    host: Option<molten::node_service_host::installed::Owner>,
    observer: Option<linuxobservation::StartupFence>,
}

impl Session {
    pub(super) fn open(
        state_root: &std::path::Path,
        linux_observation_selection: Option<&str>,
    ) -> molten::failures::Result<Self> {
        let root = molten::node_state::DirectoryRoot::open_existing(state_root)?;
        let gate = molten::daemon_core::admit_startup_source_gate_with_root(&root)?;
        let observer = linux_observation_selection
            .map(|selection| linuxobservation::at_start(&root, &gate, selection))
            .transpose()?
            .flatten();
        let host = molten::node_service_host::installed::Owner::open_after_source_admission(&root, &gate)?;
        Ok(Self { host, observer })
    }

    /// Publish only the current process's successfully authorized hosting owner.
    /// No persistent marker can be confused with a predecessor killed by a fault.
    pub(super) fn publish_ready(&mut self) -> molten::failures::Result<()> {
        if let Some(observer) = &mut self.observer {
            observer.validate()?;
        }
        if let Some(host) = &self.host {
            println!("{}", molten::codec::to_text(host.ready())?);
            std::io::Write::flush(&mut std::io::stdout()).map_err(molten::failures::Failure::from)?;
        }
        Ok(())
    }

    pub(super) fn respond(&mut self, frame: &[u8]) -> preserves::IOValue {
        let request = match control::Request::decode(frame) {
            Ok(request) => request,
            Err(detail) => {
                return control::error(control::ErrorFrame {
                    command: "invalid",
                    tick: 0,
                    detail,
                });
            }
        };
        let Some(host) = self.host.as_mut() else {
            return control::error(control::ErrorFrame {
                command: request.command,
                tick: request.tick,
                detail: "native service hosting is not selected",
            });
        };
        let value = match (request.mode, request.operation) {
            ("preview", control::Action::Host(operation)) => host
                .preview(&operation, request.tick)
                .map(|request| molten::node_service_host::command::request_value(&request)),
            (_, control::Action::Host(operation)) => host.execute(operation, request.tick),
            ("preview", control::Action::ScopeObserve { service, read }) => host
                .preview_scope(&service, &read, request.tick)
                .map(|request| molten::node_service_host::command::request_value(&request)),
            (_, control::Action::ScopeObserve { service, read }) => host.observe_scope(&service, &read, request.tick),
        };
        let result = match value {
            Ok(value) => molten::codec::record("node-service-host-control-result-v1", vec![
                molten::codec::string(request.mode),
                molten::codec::string(request.command),
                molten::codec::u64_value(request.tick),
                value,
            ]),
            Err(error) => control::error(control::ErrorFrame {
                command: request.command,
                tick: request.tick,
                detail: control::failure_detail(&error),
            }),
        };
        debug_assert!(result.is_record());
        debug_assert!(!request.command.is_empty());
        result
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        if let Some(host) = self.host.take() {
            host.close();
        }
    }
}
