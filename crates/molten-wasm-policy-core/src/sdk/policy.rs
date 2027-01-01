//! Closed capability vocabulary, fail-closed actor allowlists, budgets, and bounded guest guards.

/// Explicit, closed set of capabilities gated by [`super::TypedEffectDispatcher`].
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
pub enum EffectCapability {
    KvRead,
    KvWrite,
    DataspaceAssert,
    DataspaceRetract,
    TimerSchedule,
    BlobGet,
    BlobPut,
    EmitTelemetry,
}

impl EffectCapability {
    /// Complete ordered list of all declared capabilities in `molten.wasm.component.effects.v1`.
    pub const ALL: [Self; 8] = [
        Self::KvRead,
        Self::KvWrite,
        Self::DataspaceAssert,
        Self::DataspaceRetract,
        Self::TimerSchedule,
        Self::BlobGet,
        Self::BlobPut,
        Self::EmitTelemetry,
    ];

    /// Canonical wire identifier for this capability.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::KvRead => "kv.read",
            Self::KvWrite => "kv.write",
            Self::DataspaceAssert => "dataspace.assert",
            Self::DataspaceRetract => "dataspace.retract",
            Self::TimerSchedule => "timer.schedule",
            Self::BlobGet => "blob.get",
            Self::BlobPut => "blob.put",
            Self::EmitTelemetry => "telemetry.emit",
        }
    }

    /// Parses a canonical wire identifier into an [`EffectCapability`], failing closed on unknowns.
    pub fn parse(name: &str) -> Option<Self> {
        match name {
            "kv.read" => Some(Self::KvRead),
            "kv.write" => Some(Self::KvWrite),
            "dataspace.assert" => Some(Self::DataspaceAssert),
            "dataspace.retract" => Some(Self::DataspaceRetract),
            "timer.schedule" => Some(Self::TimerSchedule),
            "blob.get" => Some(Self::BlobGet),
            "blob.put" => Some(Self::BlobPut),
            "telemetry.emit" => Some(Self::EmitTelemetry),
            _ => None,
        }
    }
}

impl core::fmt::Display for EffectCapability {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Fail-closed per-actor capability allowlist. Empty by default.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ActorCapabilityAllowlist {
    allowed: alloc::collections::BTreeSet<EffectCapability>,
}

impl ActorCapabilityAllowlist {
    /// Constructs an empty allowlist that denies every effect.
    pub const fn empty() -> Self {
        Self {
            allowed: alloc::collections::BTreeSet::new(),
        }
    }

    /// Constructs an allowlist from an explicit slice of capabilities.
    pub fn from_capabilities(capabilities: &[EffectCapability]) -> Self {
        let mut allowed = alloc::collections::BTreeSet::new();
        for cap in capabilities {
            allowed.insert(*cap);
        }
        Self { allowed }
    }

    /// Grants one explicit capability.
    pub fn allow(&mut self, capability: EffectCapability) {
        self.allowed.insert(capability);
    }

    /// Returns `true` iff `capability` is explicitly present in the allowlist.
    pub fn allows(&self, capability: EffectCapability) -> bool {
        self.allowed.contains(&capability)
    }

    /// Returns the number of granted capabilities.
    pub fn len(&self) -> u32 {
        let mut count: u32 = 0;
        for _ in &self.allowed {
            count = count.saturating_add(1);
        }
        count
    }

    /// Returns `true` when no capabilities are granted.
    pub fn is_empty(&self) -> bool {
        self.allowed.is_empty()
    }

    /// Returns the canonically ordered capability set.
    pub fn capabilities(&self) -> &alloc::collections::BTreeSet<EffectCapability> {
        &self.allowed
    }
}

/// Strict per-turn fuel, payload-size, memory, and effect-count ceilings.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct EffectBudget {
    pub max_fuel: u64,
    pub fuel_per_effect: u64,
    pub max_payload_bytes: u64,
    pub max_effects_per_turn: u32,
    pub max_memory_bytes: u64,
}

impl Default for EffectBudget {
    fn default() -> Self {
        Self {
            max_fuel: super::DEFAULT_TURN_FUEL_BUDGET,
            fuel_per_effect: super::DEFAULT_FUEL_PER_EFFECT,
            max_payload_bytes: super::DEFAULT_MAX_EFFECT_PAYLOAD_BYTES,
            max_effects_per_turn: super::DEFAULT_MAX_EFFECTS_PER_TURN,
            max_memory_bytes: super::DEFAULT_GUEST_MEMORY_LIMIT_BYTES,
        }
    }
}

impl EffectBudget {
    /// Validates that every ceiling is strictly positive and internally coherent.
    pub fn validate(&self) -> Result<(), super::EffectDispatchError> {
        if self.max_fuel == 0 {
            return Err(super::EffectDispatchError::InvalidBudget("max_fuel must be positive"));
        }
        if self.fuel_per_effect == 0 || self.fuel_per_effect > self.max_fuel {
            return Err(super::EffectDispatchError::InvalidBudget("fuel_per_effect must be positive and <= max_fuel"));
        }
        if self.max_payload_bytes == 0 {
            return Err(super::EffectDispatchError::InvalidBudget("max_payload_bytes must be positive"));
        }
        if self.max_effects_per_turn == 0 {
            return Err(super::EffectDispatchError::InvalidBudget("max_effects_per_turn must be positive"));
        }
        if self.max_memory_bytes == 0 {
            return Err(super::EffectDispatchError::InvalidBudget("max_memory_bytes must be positive"));
        }
        Ok(())
    }
}

/// Default maximum encoded request/response envelope size in bytes (64 KiB).
pub const DEFAULT_MAX_EFFECT_PAYLOAD_BYTES: u64 = 65_536;
/// Default fuel ceiling per actor turn.
pub const DEFAULT_TURN_FUEL_BUDGET: u64 = 100_000;
/// Default fuel cost charged per effect invocation.
pub const DEFAULT_FUEL_PER_EFFECT: u64 = 250;
/// Default maximum effect calls permitted in one actor turn.
pub const DEFAULT_MAX_EFFECTS_PER_TURN: u32 = 64;
/// Default guest scratch memory budget in bytes (256 KiB).
pub const DEFAULT_GUEST_MEMORY_LIMIT_BYTES: u64 = 262_144;

/// Bounded memory, fuel, and effect-count guard carried by `#![no_std]` guest turns.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BoundedGuestGuard {
    max_fuel: u64,
    fuel_spent: u64,
    memory_limit_bytes: u64,
    memory_used_bytes: u64,
    max_effects: u32,
    effects_used: u32,
}

impl BoundedGuestGuard {
    /// Creates a guard from an [`EffectBudget`].
    pub const fn from_budget(budget: EffectBudget) -> Self {
        Self {
            max_fuel: budget.max_fuel,
            fuel_spent: 0,
            memory_limit_bytes: budget.max_memory_bytes,
            memory_used_bytes: 0,
            max_effects: budget.max_effects_per_turn,
            effects_used: 0,
        }
    }

    /// Charges deterministic guest fuel, failing closed on exhaustion or overflow.
    pub fn charge_fuel(&mut self, amount: u64) -> Result<(), super::GuestGuardError> {
        let remaining = self.fuel_remaining();
        let Some(next) = self.fuel_spent.checked_add(amount) else {
            return Err(super::GuestGuardError::FuelExhausted {
                requested: amount,
                remaining,
            });
        };
        if next > self.max_fuel {
            return Err(super::GuestGuardError::FuelExhausted {
                requested: amount,
                remaining,
            });
        }
        self.fuel_spent = next;
        Ok(())
    }

    /// Reserves bounded scratch memory in the guest turn accounting, failing closed on overflow.
    pub fn reserve_memory(&mut self, bytes: u64) -> Result<(), super::GuestGuardError> {
        let remaining = self.memory_remaining();
        let Some(next) = self.memory_used_bytes.checked_add(bytes) else {
            return Err(super::GuestGuardError::MemoryExceeded {
                requested: bytes,
                remaining,
            });
        };
        if next > self.memory_limit_bytes {
            return Err(super::GuestGuardError::MemoryExceeded {
                requested: bytes,
                remaining,
            });
        }
        self.memory_used_bytes = next;
        Ok(())
    }

    /// Records one outbound effect invocation against the turn ceiling, failing closed on overflow.
    pub fn record_effect(&mut self) -> Result<(), super::GuestGuardError> {
        let Some(next) = self.effects_used.checked_add(1) else {
            return Err(super::GuestGuardError::EffectLimitExceeded {
                max_effects: self.max_effects,
            });
        };
        if next > self.max_effects {
            return Err(super::GuestGuardError::EffectLimitExceeded {
                max_effects: self.max_effects,
            });
        }
        self.effects_used = next;
        Ok(())
    }

    pub const fn fuel_spent(&self) -> u64 {
        self.fuel_spent
    }

    pub const fn fuel_remaining(&self) -> u64 {
        match self.max_fuel.checked_sub(self.fuel_spent) {
            Some(rem) => rem,
            None => 0,
        }
    }

    pub const fn memory_used(&self) -> u64 {
        self.memory_used_bytes
    }

    pub const fn memory_remaining(&self) -> u64 {
        match self.memory_limit_bytes.checked_sub(self.memory_used_bytes) {
            Some(rem) => rem,
            None => 0,
        }
    }

    pub const fn effects_used(&self) -> u32 {
        self.effects_used
    }
}
