//! Effect ports of the campaign driver. The shell binds them to root ssh, the live client and the
//! pinned checker; [`super::simulated`] binds them for dry runs and CI.

/// One finished remote action.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Output {
    /// The remote exit status; 255 when ssh itself failed (unreachable host).
    pub exit: i32,
    pub stdout: Vec<u8>,
    pub stderr: Vec<u8>,
}

impl Output {
    pub fn is_success(&self) -> bool {
        self.exit == 0
    }

    /// Trimmed UTF-8 stdout; invalid UTF-8 reads as empty.
    pub fn text(&self) -> &str {
        core::str::from_utf8(&self.stdout).unwrap_or("").trim()
    }
}

/// A root shell on each member (`ssh root@<host>`).
pub trait Remote: Sync {
    fn run(
        &self,
        config: &super::super::config::Selection,
        host: &super::super::config::Host,
        action: &super::super::actions::Action,
    ) -> Output;
}

/// The public client, signing as `molten reliability adapter` does.
pub trait Client: Sync {
    /// Signs `request` with the controller authority root for its endpoint and the client key;
    /// `fence_term` is the Raft term a write is fenced to (0 for reads and teardowns).
    fn sign(
        &self,
        request: &crate::live_reliability::protocol::Request,
        fence_term: u64,
    ) -> Result<crate::live_reliability::protocol::Request, String>;

    /// Sends `request` unchanged to `target` (an admitted public endpoint), bounded by its
    /// deadline. Transport loss is an uncertain response, never an error.
    fn send(
        &self,
        request: &crate::live_reliability::protocol::Request,
        target: &str,
    ) -> crate::live_reliability::protocol::Response;
}

/// The controller's monotonic clock in nanoseconds.
pub trait Clock: Sync {
    fn now_ns(&self) -> u64;
    fn sleep_ms(&self, milliseconds: u64);
}

/// The operator-pinned semantic-history checker.
pub trait Checker: Sync {
    fn check(&self, history: &serde_json::Value) -> Result<serde_json::Value, String>;
}

/// Every port one campaign uses.
#[derive(Clone, Copy)]
pub struct Bindings<'a> {
    pub remote: &'a dyn Remote,
    pub client: &'a dyn Client,
    pub clock: &'a dyn Clock,
    pub checker: &'a dyn Checker,
}
