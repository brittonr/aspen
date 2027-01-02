//! Retained native effects: fresh scope authority, real Raft, durable completion.

mod authority;
mod config;
mod diagnostic;
mod live;
mod proof;
mod worker;
pub use config::*;
pub use diagnostic::Observation;
pub use diagnostic::Observer;

pub(in super::super) type Replica = crate::fabric_consistency::raft::ScopedLiveReplica<
    crate::fabric_consistency::raft::ConcreteReplicaPortBundle<
        crate::fabric_time::OperatingSystemEntropySource,
        super::super::Application,
    >,
>;
pub(in super::super) struct Parts {
    service: Replica,
    ingress: crate::fabric_consistency::raft::ReplicaIngressPump,
    sender: tokio::sync::mpsc::Sender<crate::fabric_consistency::raft::ReplicaEvent>,
    control: tokio::sync::mpsc::Receiver<crate::fabric_consistency::raft::ReplicaObservation>,
    installation: super::super::Installation,
    timeout: std::time::Duration,
    authority: authority::config::Bound,
}
pub(in super::super) struct Driver {
    service: Replica,
    ingress: crate::fabric_consistency::raft::ReplicaIngressPump,
    sender: tokio::sync::mpsc::Sender<crate::fabric_consistency::raft::ReplicaEvent>,
    control: tokio::sync::mpsc::Receiver<crate::fabric_consistency::raft::ReplicaObservation>,
    installation: super::super::Installation,
    timeout: std::time::Duration,
    authority: authority::config::Bound,
    port: super::super::native::hook::CommitPort,
    is_uncertain: bool,
}

#[octet::sealed_enum]
enum Message {
    Route(
        Box<crate::fabric::CanonicalPortBinding>,
        crate::system_extension::TypedEffectRequest,
        std::sync::mpsc::SyncSender<Result<crate::system_extension::PortEffectOutput, String>>,
    ),
    Observe(super::super::RequestRef, std::sync::mpsc::SyncSender<Result<Observation, String>>),
}

/// Opening is an effect-shell operation. The public host checks the independent
/// current install-effects grant before calling it; source bytes grant nothing.
pub struct Worker {
    sender: Option<tokio::sync::mpsc::Sender<Message>>,
    stop: std::sync::Arc<tokio::sync::Notify>,
    thread: Option<std::thread::JoinHandle<()>>,
    timeout: std::time::Duration,
    is_uncertain: bool,
}
impl Worker {
    pub fn open(root: &crate::node_state::DirectoryRoot, plan: AdmittedPlan) -> crate::failures::Result<Self> {
        let (sender, receiver) = tokio::sync::mpsc::channel(16);
        let (ready, startup) = std::sync::mpsc::sync_channel(1);
        let stop = std::sync::Arc::new(tokio::sync::Notify::new());
        let stopped = std::sync::Arc::clone(&stop);
        let root = root.clone();
        let thread = std::thread::Builder::new()
            .name("collaboration-scope".to_string())
            .spawn(move || worker::run(root, plan, receiver, ready, stopped))
            .map_err(|_| super::super::denied(super::super::Denial::Uncertain))?;
        let timeout = startup
            .recv_timeout(std::time::Duration::from_secs(120))
            .map_err(|_| super::super::denied(super::super::Denial::Uncertain))?
            .map_err(|_| super::super::denied(super::super::Denial::Uncertain))?;
        debug_assert!(!timeout.is_zero());
        debug_assert!(!sender.is_closed());
        Ok(Self {
            sender: Some(sender),
            stop,
            thread: Some(thread),
            timeout,
            is_uncertain: false,
        })
    }
    /// Build a diagnostic client only when the installing owner requests one.
    pub fn observer(&self) -> crate::failures::Result<Observer> {
        if self.is_uncertain {
            return Err(super::super::denied(super::super::Denial::Uncertain));
        }
        Ok(Observer {
            sender: self.sender.as_ref().ok_or_else(|| super::super::denied(super::super::Denial::Uncertain))?.clone(),
            timeout: self.timeout,
        })
    }
    fn send(&self, message: Message) -> Result<(), String> {
        if self.is_uncertain {
            return Err("collaboration storage or worker outcome uncertain".to_string());
        }
        self.sender
            .as_ref()
            .ok_or_else(|| "collaboration runtime closed".to_string())?
            .try_send(message)
            .map_err(|_| "collaboration runtime queue unavailable".to_string())
    }
    fn receive<T>(&mut self, result: std::sync::mpsc::Receiver<Result<T, String>>) -> Result<T, String> {
        match result.recv_timeout(self.timeout + std::time::Duration::from_secs(1)) {
            Ok(result) => result,
            Err(_) => {
                self.is_uncertain = true;
                Err("collaboration worker completion uncertain".to_string())
            }
        }
    }
}
impl crate::system_extension::FabricEffectPort for Worker {
    fn route(
        &mut self,
        binding: &crate::fabric::CanonicalPortBinding,
        effect: &crate::system_extension::TypedEffectRequest,
    ) -> crate::fabric::BoundaryResult<crate::system_extension::PortEffectOutput> {
        let (reply, result) = std::sync::mpsc::sync_channel(1);
        self.send(Message::Route(Box::new(binding.clone()), effect.clone(), reply))
            .map_err(crate::fabric::BoundaryError::malformed)?;
        self.receive(result).map_err(crate::fabric::BoundaryError::malformed)
    }
}
impl Drop for Worker {
    fn drop(&mut self) {
        self.stop.notify_one();
        if let Some(sender) = self.sender.take() {
            drop(sender);
        }
        if let Some(thread) = self.thread.take() {
            let _stopped = thread.join();
        }
    }
}
