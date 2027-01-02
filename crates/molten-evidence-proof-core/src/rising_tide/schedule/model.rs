//! Generation-fenced Rising-Tide schedules and consensus-backed `DurableScheduleV1` bridge.

/// Aspen-owned generation-fenced `fabric_time` verification schedule
/// (`aspen.rising-tide.schedule.v1`).
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RisingTideSchedule {
    pub schema: alloc::string::String,
    pub schedule_id: alloc::string::String,
    pub profile: alloc::string::String,
    pub required_verify_kvm: bool,
    pub required_arch: Option<alloc::string::String>,
    pub interval_secs: u64,
    pub generation_fence: u64,
    pub next_due_unix_secs: u64,
    pub last_claimed_by: Option<alloc::string::String>,
    pub last_receipt_blake3: Option<alloc::string::String>,
}

/// Raft lease fencing parameters for projecting a [`RisingTideSchedule`] into
/// [`DurableScheduleV1`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DurableScheduleBridgeOptions {
    pub lease_ttl_ticks: u64,
    pub catch_up: RisingTideCatchUpPolicy,
    pub fence_term: u64,
}

impl RisingTideSchedule {
    pub fn validate(&self) -> Result<(), crate::rising_tide::RisingTideError> {
        if self.schema != crate::rising_tide::RISING_TIDE_SCHEDULE_SCHEMA {
            return Err(crate::rising_tide::RisingTideError::InvalidSchema {
                expected: crate::rising_tide::RISING_TIDE_SCHEDULE_SCHEMA,
                actual: self.schema.clone(),
            });
        }
        crate::surge::crypto::require_non_empty(
            &self.schedule_id,
            molten_preserves_core::view::FieldLabel("schedule_id"),
        )?;
        crate::surge::crypto::require_non_empty(&self.profile, molten_preserves_core::view::FieldLabel("profile"))?;
        if self.interval_secs == 0 {
            return Err(crate::rising_tide::RisingTideError::InvalidSchedule(alloc::string::String::from(
                "interval_secs must be greater than zero",
            )));
        }
        if let Some(arch) = self.required_arch.as_deref() {
            crate::surge::crypto::require_non_empty(arch, molten_preserves_core::view::FieldLabel("required_arch"))?;
        }
        if let Some(receipt_ref) = self.last_receipt_blake3.as_deref() {
            crate::surge::crypto::validate_blake3_hex(
                receipt_ref,
                molten_preserves_core::view::FieldLabel("last_receipt_blake3"),
            )?;
        }
        debug_assert_eq!(self.schema, crate::rising_tide::RISING_TIDE_SCHEDULE_SCHEMA);
        debug_assert!(self.interval_secs > 0);
        Ok(())
    }

    /// Bridge a [`RisingTideSchedule`] into a consensus-backed [`DurableScheduleV1`] projection
    /// (`aspen.durable-schedule.v1`) carrying explicit Raft lease fencing (`fence_term`,
    /// `fence_index = generation_fence`), catch-up policy, and capability requirements.
    pub fn to_durable_schedule_v1(
        &self,
        options: DurableScheduleBridgeOptions,
    ) -> Result<DurableScheduleV1, crate::rising_tide::RisingTideError> {
        self.validate()?;
        if options.lease_ttl_ticks == 0 {
            return Err(crate::rising_tide::RisingTideError::InvalidSchedule(alloc::string::String::from(
                "lease_ttl_ticks must be greater than zero",
            )));
        }
        let mut required_capabilities = alloc::collections::BTreeSet::new();
        if self.required_verify_kvm {
            required_capabilities.insert(alloc::string::String::from("verify_kvm"));
        }
        if let Some(arch) = self.required_arch.as_deref() {
            required_capabilities.insert(alloc::format!("arch:{arch}"));
        }
        debug_assert!(options.lease_ttl_ticks > 0);
        debug_assert!(required_capabilities.len() <= 2);
        Ok(DurableScheduleV1 {
            schema: alloc::string::String::from(crate::rising_tide::RISING_TIDE_DURABLE_SCHEDULE_SCHEMA),
            schedule_id: self.schedule_id.clone(),
            target_job: self.profile.clone(),
            every_ticks: self.interval_secs,
            next_due_tick: self.next_due_unix_secs,
            lease_ttl_ticks: options.lease_ttl_ticks,
            catch_up: options.catch_up,
            fence_term: options.fence_term,
            fence_index: self.generation_fence,
            holder_node: self.last_claimed_by.clone(),
            last_receipt_ref: self.last_receipt_blake3.clone(),
            required_capabilities,
        })
    }

    /// Reconstruct a [`RisingTideSchedule`] from its consensus-backed [`DurableScheduleV1`] bridge
    /// projection, validating schema, capability tags, and receipt digests fail-closed.
    pub fn from_durable_schedule_v1(durable: &DurableScheduleV1) -> Result<Self, crate::rising_tide::RisingTideError> {
        durable.validate()?;
        let mut is_required_verify_kvm = false;
        let mut required_arch: Option<&str> = None;
        for cap in &durable.required_capabilities {
            if cap == "verify_kvm" {
                is_required_verify_kvm = true;
            } else if let Some(arch) = cap.strip_prefix("arch:") {
                if arch.trim().is_empty() {
                    return Err(crate::rising_tide::RisingTideError::InvalidSchedule(alloc::string::String::from(
                        "durable schedule arch:<target> capability must specify a non-empty arch",
                    )));
                }
                if required_arch.is_some() {
                    return Err(crate::rising_tide::RisingTideError::InvalidSchedule(alloc::string::String::from(
                        "durable schedule must declare at most one arch:<target> capability",
                    )));
                }
                required_arch = Some(arch);
            } else {
                return Err(crate::rising_tide::RisingTideError::InvalidSchedule(alloc::format!(
                    "unrecognized durable schedule capability `{cap}` (fail-closed)"
                )));
            }
        }
        let schedule = Self {
            schema: alloc::string::String::from(crate::rising_tide::RISING_TIDE_SCHEDULE_SCHEMA),
            schedule_id: durable.schedule_id.clone(),
            profile: durable.target_job.clone(),
            required_verify_kvm: is_required_verify_kvm,
            required_arch: required_arch.map(alloc::string::String::from),
            interval_secs: durable.every_ticks,
            generation_fence: durable.fence_index,
            next_due_unix_secs: durable.next_due_tick,
            last_claimed_by: durable.holder_node.clone(),
            last_receipt_blake3: durable.last_receipt_ref.clone(),
        };
        schedule.validate()?;
        debug_assert_eq!(schedule.schedule_id, durable.schedule_id);
        debug_assert_eq!(schedule.generation_fence, durable.fence_index);
        Ok(schedule)
    }
}

/// Deterministic catch-up policy for consensus-backed Rising-Tide schedules.
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    Hash,
    serde::Serialize,
    serde::Deserialize
)]
#[serde(rename_all = "snake_case")]
pub enum RisingTideCatchUpPolicy {
    SkipMissed,
    RunLatestOnce,
}

/// Schema-compatible `#![no_std]` bridge record mapping [`RisingTideSchedule`] onto Aspen's
/// consensus-backed `aspen.durable-schedule.v1` contract (`molten_fabric_time::DurableScheduleV1`).
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DurableScheduleV1 {
    pub schema: alloc::string::String,
    pub schedule_id: alloc::string::String,
    pub target_job: alloc::string::String,
    pub every_ticks: u64,
    pub next_due_tick: u64,
    pub lease_ttl_ticks: u64,
    pub catch_up: RisingTideCatchUpPolicy,
    pub fence_term: u64,
    pub fence_index: u64,
    pub holder_node: Option<alloc::string::String>,
    pub last_receipt_ref: Option<alloc::string::String>,
    pub required_capabilities: alloc::collections::BTreeSet<alloc::string::String>,
}

impl DurableScheduleV1 {
    pub fn validate(&self) -> Result<(), crate::rising_tide::RisingTideError> {
        if self.schema != crate::rising_tide::RISING_TIDE_DURABLE_SCHEDULE_SCHEMA {
            return Err(crate::rising_tide::RisingTideError::InvalidSchema {
                expected: crate::rising_tide::RISING_TIDE_DURABLE_SCHEDULE_SCHEMA,
                actual: self.schema.clone(),
            });
        }
        crate::surge::crypto::require_non_empty(
            &self.schedule_id,
            molten_preserves_core::view::FieldLabel("schedule_id"),
        )?;
        crate::surge::crypto::require_non_empty(
            &self.target_job,
            molten_preserves_core::view::FieldLabel("target_job"),
        )?;
        if self.every_ticks == 0 {
            return Err(crate::rising_tide::RisingTideError::InvalidSchedule(alloc::string::String::from(
                "every_ticks must be greater than zero",
            )));
        }
        if self.lease_ttl_ticks == 0 {
            return Err(crate::rising_tide::RisingTideError::InvalidSchedule(alloc::string::String::from(
                "lease_ttl_ticks must be greater than zero",
            )));
        }
        if let Some(receipt_ref) = self.last_receipt_ref.as_deref() {
            crate::surge::crypto::validate_blake3_hex(
                receipt_ref,
                molten_preserves_core::view::FieldLabel("last_receipt_ref"),
            )?;
        }
        debug_assert!(self.every_ticks > 0);
        debug_assert!(self.lease_ttl_ticks > 0);
        Ok(())
    }

    /// Evaluate whether `host_caps` satisfies all capability requirements carried on this durable
    /// schedule (`verify_kvm`, `arch:<arch>`).
    pub fn host_is_eligible(
        &self,
        host_caps: &crate::rising_tide::HostCapabilityProfile,
        now_tick: u64,
    ) -> Result<(), crate::rising_tide::RisingTideError> {
        let rt = RisingTideSchedule::from_durable_schedule_v1(self)?;
        match super::eval::check_schedule_eligibility(&rt, host_caps, now_tick) {
            Ok(()) => {
                debug_assert_eq!(rt.schedule_id, self.schedule_id);
                debug_assert!(now_tick >= self.next_due_tick);
                Ok(())
            }
            Err((crate::rising_tide::ScheduleSkipReason::NotYetDue, _)) => {
                Err(crate::rising_tide::RisingTideError::ScheduleNotDue {
                    schedule_id: self.schedule_id.clone(),
                    next_due_unix_secs: self.next_due_tick,
                    now_unix_secs: now_tick,
                })
            }
            Err((crate::rising_tide::ScheduleSkipReason::InvalidSchedule, detail)) => {
                Err(crate::rising_tide::RisingTideError::InvalidSchedule(detail))
            }
            Err((reason, _)) => Err(crate::rising_tide::RisingTideError::ScheduleNotEligible {
                schedule_id: self.schedule_id.clone(),
                reason,
            }),
        }
    }
}
