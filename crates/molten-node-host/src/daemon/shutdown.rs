//! Operating mode and cooperative graceful-shutdown signaling primitives for the serve loop.

/// Operating mode of [`super::ServeLoopController`].
#[derive(Clone)]
#[derive(Copy)]
#[derive(Debug)]
#[derive(Eq)]
#[derive(PartialEq)]
#[octet::sealed_enum]
pub enum ServeLoopMode {
    /// Production event-driven loop: runs until an explicit graceful shutdown signal or stop
    /// request, never truncating on a tick counter.
    Continuous,
    /// Deterministic bounded mode strictly for tests and backwards compatibility.
    MaxTicks(u64),
}

/// Cooperative handle for requesting graceful shutdown of a running serve loop.
#[derive(Clone)]
#[derive(Debug)]
pub struct ShutdownHandle {
    inner: std::sync::Arc<ShutdownState>,
}

/// Receiver side of a graceful shutdown signal observed by [`super::ServeLoopController`].
#[derive(Clone)]
#[derive(Debug)]
pub struct ShutdownSignal {
    inner: std::sync::Arc<ShutdownState>,
}

#[derive(Debug)]
struct ShutdownState {
    triggered: std::sync::atomic::AtomicBool,
    mutex: std::sync::Mutex<bool>,
    condvar: std::sync::Condvar,
}

impl ShutdownSignal {
    /// Create a linked `(ShutdownHandle, ShutdownSignal)` pair.
    #[must_use]
    pub fn pair() -> (ShutdownHandle, Self) {
        let inner = std::sync::Arc::new(ShutdownState {
            triggered: std::sync::atomic::AtomicBool::new(false),
            mutex: std::sync::Mutex::new(false),
            condvar: std::sync::Condvar::new(),
        });
        (
            ShutdownHandle {
                inner: std::sync::Arc::clone(&inner),
            },
            Self { inner },
        )
    }

    /// True if graceful shutdown has been requested.
    #[must_use]
    pub fn is_triggered(&self) -> bool {
        self.inner.triggered.load(std::sync::atomic::Ordering::Acquire)
    }

    /// Sleep up to `duration`, waking immediately if shutdown is triggered. Returns `true` if
    /// shutdown was triggered.
    #[must_use]
    pub fn wait_timeout(&self, duration: std::time::Duration) -> bool {
        if self.is_triggered() {
            return true;
        }
        let Ok(guard) = self.inner.mutex.lock() else {
            return true;
        };
        if *guard || self.is_triggered() {
            return true;
        }
        let Ok((guard, _timeout)) = self.inner.condvar.wait_timeout(guard, duration) else {
            return true;
        };
        *guard || self.is_triggered()
    }
}

impl ShutdownHandle {
    /// Signal graceful shutdown and wake any idle serve loop immediately.
    pub fn trigger(&self) {
        self.inner.triggered.store(true, std::sync::atomic::Ordering::Release);
        if let Ok(mut guard) = self.inner.mutex.lock() {
            *guard = true;
            self.inner.condvar.notify_all();
        }
    }

    /// True if shutdown has already been triggered.
    #[must_use]
    pub fn is_triggered(&self) -> bool {
        self.inner.triggered.load(std::sync::atomic::Ordering::Acquire)
    }
}
