//! Cumulative memory, byte, call-count, fuel, and host-future deadline budgets for
//! `molten.wasm.component.fabric.v1`.
// r[impl molten.wasm_component.admitted_fabric_effect_world]

/// Reviewed measured execution budget tiers matching
/// `config/wasm-component-runtime/fabric-profile.ncl`.
#[derive(
    Clone,
    Copy,
    Debug,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    Hash,
    serde::Serialize,
    serde::Deserialize
)]
#[serde(rename_all = "kebab-case")]
#[octet::sealed_enum]
pub enum Tier {
    MicroCallback,
    ActorTurn,
    ServiceHandler,
}

impl Tier {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::MicroCallback => "micro-callback",
            Self::ActorTurn => "actor-turn",
            Self::ServiceHandler => "service-handler",
        }
    }

    pub const fn limits(self) -> Limits {
        match self {
            Self::MicroCallback => Limits {
                max_fuel: 250_000,
                max_memory_bytes: 4_194_304,
                max_single_hostcall_bytes: 65_536,
                max_cumulative_hostcall_bytes: 262_144,
                max_hostcalls_per_turn: 16,
                epoch_deadline_ticks: 1_000,
                epoch_tick_interval_ms: 1,
                host_future_deadline_ms: 500,
                host_cleanup_deadline_ms: 100,
            },
            Self::ActorTurn => Limits {
                max_fuel: 2_000_000,
                max_memory_bytes: 16_777_216,
                max_single_hostcall_bytes: 65_536,
                max_cumulative_hostcall_bytes: 1_048_576,
                max_hostcalls_per_turn: 64,
                epoch_deadline_ticks: 5_000,
                epoch_tick_interval_ms: 1,
                host_future_deadline_ms: 5_000,
                host_cleanup_deadline_ms: 500,
            },
            Self::ServiceHandler => Limits {
                max_fuel: 10_000_000,
                max_memory_bytes: 33_554_432,
                max_single_hostcall_bytes: 262_144,
                max_cumulative_hostcall_bytes: 4_194_304,
                max_hostcalls_per_turn: 256,
                epoch_deadline_ticks: 15_000,
                epoch_tick_interval_ms: 1,
                host_future_deadline_ms: 15_000,
                host_cleanup_deadline_ms: 1_000,
            },
        }
    }
}

/// Finite ceilings governing one `molten.wasm.component.fabric.v1` execution turn or instance.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Limits {
    pub max_fuel: u64,
    pub max_memory_bytes: u64,
    pub max_single_hostcall_bytes: u64,
    pub max_cumulative_hostcall_bytes: u64,
    pub max_hostcalls_per_turn: u32,
    pub epoch_deadline_ticks: u64,
    pub epoch_tick_interval_ms: u64,
    pub host_future_deadline_ms: u64,
    pub host_cleanup_deadline_ms: u64,
}

impl Limits {
    /// Verifies that every bound is strictly positive and internally coherent.
    pub fn validate(&self) -> super::Result<()> {
        let required_positive = [
            ("max_fuel", self.max_fuel),
            ("max_memory_bytes", self.max_memory_bytes),
            ("max_single_hostcall_bytes", self.max_single_hostcall_bytes),
            ("max_cumulative_hostcall_bytes", self.max_cumulative_hostcall_bytes),
            ("max_hostcalls_per_turn", u64::from(self.max_hostcalls_per_turn)),
            ("epoch_deadline_ticks", self.epoch_deadline_ticks),
            ("epoch_tick_interval_ms", self.epoch_tick_interval_ms),
            ("host_future_deadline_ms", self.host_future_deadline_ms),
            ("host_cleanup_deadline_ms", self.host_cleanup_deadline_ms),
        ];
        for (label, value) in required_positive {
            if value == 0 {
                return Err(super::Denial::new(
                    super::DenialClass::InvalidBudget,
                    alloc::format!("budget field {label} must be positive"),
                ));
            }
        }
        if self.max_single_hostcall_bytes > self.max_cumulative_hostcall_bytes {
            return Err(super::Denial::new(
                super::DenialClass::InvalidBudget,
                "max_single_hostcall_bytes must not exceed max_cumulative_hostcall_bytes",
            ));
        }
        if self.host_cleanup_deadline_ms > self.host_future_deadline_ms {
            return Err(super::Denial::new(
                super::DenialClass::InvalidBudget,
                "host_cleanup_deadline_ms must not exceed host_future_deadline_ms",
            ));
        }
        debug_assert!(self.max_single_hostcall_bytes <= self.max_cumulative_hostcall_bytes);
        debug_assert!(self.host_cleanup_deadline_ms <= self.host_future_deadline_ms);
        Ok(())
    }
}

/// Checked cumulative accounting ledger that denies before mutating any counter.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Ledger {
    limits: Limits,
    fuel_spent: u64,
    memory_used_bytes: u64,
    cumulative_hostcall_bytes: u64,
    hostcalls_used: u32,
}

/// Fuel and payload-byte charge for one outbound hostcall.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HostcallCharge {
    pub fuel_units: u64,
    pub payload_bytes: u64,
}

impl Ledger {
    pub fn new(limits: Limits) -> super::Result<Self> {
        limits.validate()?;
        Ok(Self {
            limits,
            fuel_spent: 0,
            memory_used_bytes: 0,
            cumulative_hostcall_bytes: 0,
            hostcalls_used: 0,
        })
    }

    pub const fn limits(&self) -> Limits {
        self.limits
    }

    pub const fn fuel_spent(&self) -> u64 {
        self.fuel_spent
    }

    pub const fn memory_used_bytes(&self) -> u64 {
        self.memory_used_bytes
    }

    pub const fn cumulative_hostcall_bytes(&self) -> u64 {
        self.cumulative_hostcall_bytes
    }

    pub const fn hostcalls_used(&self) -> u32 {
        self.hostcalls_used
    }

    /// Charges deterministic guest fuel, failing closed without mutation on exhaustion or overflow.
    pub fn charge_fuel(&mut self, fuel_units: u64) -> super::Result<()> {
        let next = self.checked_fuel_total(fuel_units)?;
        self.fuel_spent = next;
        Ok(())
    }

    /// Reserves cumulative linear memory bytes, failing closed without mutation on overflow.
    pub fn reserve_memory_bytes(&mut self, additional_bytes: u64) -> super::Result<()> {
        let next = self
            .memory_used_bytes
            .checked_add(additional_bytes)
            .filter(|total| *total <= self.limits.max_memory_bytes)
            .ok_or_else(|| {
                super::Denial::new(
                    super::DenialClass::MemoryBudgetExceeded,
                    alloc::format!(
                        "memory request of {additional_bytes} bytes exceeds remaining limit (used {} / {})",
                        self.memory_used_bytes,
                        self.limits.max_memory_bytes
                    ),
                )
            })?;
        self.memory_used_bytes = next;
        Ok(())
    }

    /// Validates a requested host-future timeout against the independent host deadline ceiling.
    pub fn validate_host_deadline_ms(&self, requested_timeout_ms: u64) -> super::Result<u64> {
        if requested_timeout_ms == 0 || requested_timeout_ms > self.limits.host_future_deadline_ms {
            return Err(super::Denial::new(
                super::DenialClass::HostDeadlineExceeded,
                alloc::format!(
                    "host deadline {requested_timeout_ms}ms must be within 1..={}ms",
                    self.limits.host_future_deadline_ms
                ),
            ));
        }
        Ok(requested_timeout_ms)
    }

    /// Atomically checks and commits one outbound hostcall's fuel, payload bytes, and call count.
    pub fn commit_outbound_hostcall(&mut self, charge: HostcallCharge) -> super::Result<()> {
        let next_fuel = self.checked_fuel_total(charge.fuel_units)?;
        let next_bytes = self.checked_hostcall_bytes(charge.payload_bytes)?;
        let next_count = self
            .hostcalls_used
            .checked_add(1)
            .filter(|count| *count <= self.limits.max_hostcalls_per_turn)
            .ok_or_else(|| {
                super::Denial::new(
                    super::DenialClass::HostcallCountExceeded,
                    alloc::format!("hostcall count exceeds turn ceiling {}", self.limits.max_hostcalls_per_turn),
                )
            })?;
        self.fuel_spent = next_fuel;
        self.cumulative_hostcall_bytes = next_bytes;
        self.hostcalls_used = next_count;
        Ok(())
    }

    /// Charges inbound response payload bytes against both single-call and cumulative ceilings.
    pub fn commit_response_bytes(&mut self, response_bytes: u64) -> super::Result<()> {
        let next_bytes = self.checked_hostcall_bytes(response_bytes)?;
        self.cumulative_hostcall_bytes = next_bytes;
        Ok(())
    }

    fn checked_fuel_total(&self, fuel_units: u64) -> super::Result<u64> {
        self.fuel_spent
            .checked_add(fuel_units)
            .filter(|total| *total <= self.limits.max_fuel)
            .ok_or_else(|| {
                super::Denial::new(
                    super::DenialClass::FuelExhausted,
                    alloc::format!(
                        "fuel request {fuel_units} exceeds remaining budget (spent {} / {})",
                        self.fuel_spent,
                        self.limits.max_fuel
                    ),
                )
            })
    }

    fn checked_hostcall_bytes(&self, payload_bytes: u64) -> super::Result<u64> {
        if payload_bytes > self.limits.max_single_hostcall_bytes {
            return Err(super::Denial::new(
                super::DenialClass::HostcallByteBudgetExceeded,
                alloc::format!(
                    "hostcall payload of {payload_bytes} bytes exceeds single-call cap {}",
                    self.limits.max_single_hostcall_bytes
                ),
            ));
        }
        let next = self
            .cumulative_hostcall_bytes
            .checked_add(payload_bytes)
            .filter(|total| *total <= self.limits.max_cumulative_hostcall_bytes)
            .ok_or_else(|| {
                super::Denial::new(
                    super::DenialClass::HostcallByteBudgetExceeded,
                    alloc::format!(
                        "hostcall payload of {payload_bytes} bytes exceeds cumulative cap (used {} / {})",
                        self.cumulative_hostcall_bytes,
                        self.limits.max_cumulative_hostcall_bytes
                    ),
                )
            })?;
        debug_assert!(payload_bytes <= self.limits.max_single_hostcall_bytes);
        debug_assert!(next <= self.limits.max_cumulative_hostcall_bytes);
        Ok(next)
    }
}
