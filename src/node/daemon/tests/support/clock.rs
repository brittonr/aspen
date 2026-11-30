//! A deterministic service wait clock: time advances only when the service sleeps.

type Event = Box<dyn FnOnce()>;

pub(super) struct ManualWait {
    now_ms: std::cell::Cell<u64>,
    slept_ms: std::cell::Cell<u64>,
    sleeps: std::cell::Cell<u64>,
    events: std::cell::RefCell<Vec<(u64, Event)>>,
    on_sleep: std::cell::RefCell<Option<Box<dyn FnMut()>>>,
}

impl ManualWait {
    pub(super) fn new() -> Self {
        Self {
            now_ms: std::cell::Cell::new(0),
            slept_ms: std::cell::Cell::new(0),
            sleeps: std::cell::Cell::new(0),
            events: std::cell::RefCell::new(Vec::new()),
            on_sleep: std::cell::RefCell::new(None),
        }
    }

    /// Runs `event` once, at the first sleep that reaches `at_ms`.
    pub(super) fn at(&self, at_ms: u64, event: impl FnOnce() + 'static) {
        self.events.borrow_mut().push((at_ms, Box::new(event)));
    }

    /// Runs `hook` after every sleep.
    pub(super) fn every_sleep(&self, hook: impl FnMut() + 'static) {
        *self.on_sleep.borrow_mut() = Some(Box::new(hook));
    }

    pub(super) fn now(&self) -> u64 {
        self.now_ms.get()
    }

    pub(super) fn slept(&self) -> u64 {
        self.slept_ms.get()
    }

    pub(super) fn sleep_count(&self) -> u64 {
        self.sleeps.get()
    }

    fn due_events(&self) -> Vec<(u64, Event)> {
        let now = self.now_ms.get();
        let pending = std::mem::take(&mut *self.events.borrow_mut());
        let (due, later): (Vec<_>, Vec<_>) = pending.into_iter().partition(|(at_ms, _)| *at_ms <= now);
        *self.events.borrow_mut() = later;
        due
    }
}

impl super::super::pacing::ServiceWaitPort for ManualWait {
    fn now_ms(&self) -> u64 {
        self.now_ms.get()
    }

    fn sleep_ms(&self, ms: u64) {
        self.now_ms.set(self.now_ms.get().saturating_add(ms));
        self.slept_ms.set(self.slept_ms.get().saturating_add(ms));
        self.sleeps.set(self.sleeps.get().saturating_add(1));
        for (_, event) in self.due_events() {
            event();
        }
        if let Some(hook) = self.on_sleep.borrow_mut().as_mut() {
            hook();
        }
    }
}

/// Serves through the injected clock instead of the live monotonic clock.
pub(super) fn serve_paced(
    input: &super::super::requests::ControlServeInput<'_>,
    clock: &ManualWait,
) -> crate::error::Result<super::super::outcomes::ControlServe> {
    let root = crate::node_state::DirectoryRoot::open(input.state_root)?;
    super::super::serving::serve_control_with_root(&root, input, clock)
}

/// An idle-service input with no supervisor policy.
pub(super) fn serve_input(
    state_root: &std::path::Path,
    max_ticks: u64,
    tick_interval_ms: u64,
) -> super::super::requests::ControlServeInput<'_> {
    super::super::requests::ControlServeInput {
        state_root,
        topic: super::super::settings::DEFAULT_CONTROL_INGRESS_TOPIC,
        max_ticks,
        tick_interval_ms,
        max_requests_per_tick: 1,
        supervisor_policy_value: None,
        stop_marker: None,
    }
}
