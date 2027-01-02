//! The retractable service demand record and the demand set derived from the live dataspace
//! assertions.
//!
//! A demand is a requirement, not a counter: one live demand record per owner and service. The
//! demand assertion is owned by the demanding scope, so retracting it withdraws the demand and
//! owner-scope cleanup removes a dead demander's facts with the rest of its scope.

use molten_preserves_core::build::*;
use molten_preserves_core::model::*;
use molten_preserves_core::view::*;

use crate::datum::*;
use crate::denial::*;
use crate::journal::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

pub const SERVICE_DEMAND_SCHEMA: &str = "runtime-service-demand-v1";
const SERVICE_DEMAND_RECORD: &str = "runtime-service-demand-v1";
const SERVICE_DEMAND_FIELD_COUNT: usize = 5;
const MAX_SERVICE_DEMAND_RECORDS: usize = 1_024;

/// The two demand forms. Dependency-gated demand waits for the declared dependencies; force-run
/// demand bypasses that order only because the record declares it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum ServiceDemandKind {
    DependencyGated,
    ForceRun,
}

impl ServiceDemandKind {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::DependencyGated => "dependency-gated",
            Self::ForceRun => "force-run",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "dependency-gated" => Some(Self::DependencyGated),
            "force-run" => Some(Self::ForceRun),
            _ => None,
        }
    }

    /// The explicit precedence of one demand form over another for the same demander and service.
    /// Force-run outranks dependency-gated regardless of the order in which the records are read or
    /// how their names sort.
    pub const fn precedence(self) -> u8 {
        match self {
            Self::DependencyGated => 0,
            Self::ForceRun => 1,
        }
    }
}

/// One demand assertion: the service, the demand form, the demanding scope, and the operation
/// identity that created the demand.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ServiceDemandAssertion {
    pub service_ref: String,
    pub kind: ServiceDemandKind,
    pub demander_ref: String,
    pub operation_identity: String,
}

fn demand_error(message: String) -> KernelError {
    KernelError::Demand(message)
}

struct DemandFieldSpec<'a> {
    index: usize,
    label: &'a str,
    subject: &'a str,
}

/// The string field at `spec.index`, denied with `the {subject} is unreadable: {reason}`.
fn demand_field(fields: &[PackedValue], spec: DemandFieldSpec<'_>) -> Result<String> {
    required_string_field(&fields[spec.index], spec.label).map_err(|error| {
        demand_error(format!("the {} is unreadable: {NESTED_INVALID_HARNESS_PREFIX}{error}", spec.subject))
    })
}

impl ServiceDemandAssertion {
    /// The canonical demand record.
    pub fn to_value(&self) -> PackedValue {
        record(SERVICE_DEMAND_RECORD, vec![
            string(SERVICE_DEMAND_SCHEMA),
            string(&self.service_ref),
            string(self.kind.as_str()),
            string(&self.demander_ref),
            string(&self.operation_identity),
        ])
    }

    /// The demand record as an assertion value.
    pub fn to_assertion_value(&self) -> RuntimeValue {
        RuntimeValue::new(self.to_value())
    }

    /// Decode one demand record.
    pub fn from_value(value: &PackedValue) -> Result<Self> {
        let fields = crate::packed::symbol_record_any(value, SERVICE_DEMAND_RECORD)
            .ok_or_else(|| demand_error("the service demand record is malformed".into()))?;
        let field_count = fields.len();
        if field_count != SERVICE_DEMAND_FIELD_COUNT {
            return Err(demand_error(format!(
                "the service demand record has {field_count} fields, expected {SERVICE_DEMAND_FIELD_COUNT}"
            )));
        }
        let schema = demand_field(fields, DemandFieldSpec {
            index: 0,
            label: "demand schema",
            subject: "demand schema",
        })?;
        if schema != SERVICE_DEMAND_SCHEMA {
            return Err(demand_error("the service demand schema is not admitted".into()));
        }
        let service_ref = demand_field(fields, DemandFieldSpec {
            index: 1,
            label: "demand service",
            subject: "demanded service",
        })?;
        let kind = demand_field(fields, DemandFieldSpec {
            index: 2,
            label: "demand kind",
            subject: "demand kind",
        })?;
        let demander_ref = demand_field(fields, DemandFieldSpec {
            index: 3,
            label: "demand demander",
            subject: "demander",
        })?;
        let operation_identity = demand_field(fields, DemandFieldSpec {
            index: 4,
            label: "demand operation",
            subject: "demand operation identity",
        })?;
        let kind = ServiceDemandKind::parse(&kind)
            .ok_or_else(|| demand_error(format!("the demand kind {kind} is not admitted")))?;
        debug_assert_eq!(field_count, SERVICE_DEMAND_FIELD_COUNT);
        debug_assert_eq!(schema, SERVICE_DEMAND_SCHEMA);
        Ok(Self {
            service_ref,
            kind,
            demander_ref,
            operation_identity,
        })
    }
}

// r[impl molten.runtime_spine.demand_assertion_lifetime]
/// The live demand set derived from the dataspace's assertions.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ServiceDemandSet {
    demands: Vec<ServiceDemandAssertion>,
}

impl ServiceDemandSet {
    /// Derive the live demand set from the live assertions.
    ///
    /// Assertions that are not demand records are ignored. A demand record that is malformed is a
    /// typed failure, because a half-read demand must never look like no demand. Each diagnostic
    /// is the shell message of the denial.
    pub fn derive(assertions: &[RuntimeAssertion]) -> core::result::Result<Self, Vec<String>> {
        let mut diagnostics = Vec::with_capacity(4);
        let mut set = Self {
            demands: Vec::with_capacity(MAX_SERVICE_DEMAND_RECORDS.min(assertions.len())),
        };
        let records = assertions
            .iter()
            .map(|assertion| assertion.value.as_packed())
            .filter(|value| is_demand_record(value));
        let mut is_bound_exceeded = false;
        for value in records {
            match ServiceDemandAssertion::from_value(value) {
                // r[impl molten.runtime_spine.dataspace_determinism_and_rollback_integrity]
                Ok(demand) => match set.merge(demand) {
                    Ok(next_set) => set = next_set,
                    Err(prev_set) => {
                        set = prev_set;
                        is_bound_exceeded = true;
                        break;
                    }
                },
                Err(error) => diagnostics.push(error.shell_display()),
            }
        }
        if is_bound_exceeded {
            diagnostics.push("the live service demand set exceeds its bound".to_string());
            return Err(diagnostics);
        }
        if diagnostics.is_empty() {
            debug_assert!(set.demands.len() <= MAX_SERVICE_DEMAND_RECORDS);
            debug_assert!(!is_bound_exceeded);
            Ok(set)
        } else {
            Err(diagnostics)
        }
    }

    /// Merges one demand: a higher-precedence form replaces the same demander's demand for the same
    /// service. Returns `Err(self)` when a new demand would exceed the bound.
    fn merge(mut self, demand: ServiceDemandAssertion) -> core::result::Result<Self, Self> {
        let position = self.demands.iter().position(|existing| {
            existing.demander_ref == demand.demander_ref && existing.service_ref == demand.service_ref
        });
        match position {
            Some(index) => {
                if demand.kind.precedence() > self.demands[index].kind.precedence() {
                    self.demands[index] = demand;
                }
                Ok(self)
            }
            None if self.demands.len() >= MAX_SERVICE_DEMAND_RECORDS => Err(self),
            None => {
                self.demands.push(demand);
                Ok(self)
            }
        }
    }

    /// The demanded services, in a stable order.
    pub fn demanded_service_refs(&self) -> Vec<String> {
        sorted_unique(self.demands.iter().map(|demand| &demand.service_ref))
    }

    /// The services whose live demand declares force-run.
    pub fn force_run_service_refs(&self) -> Vec<String> {
        let force_run = self.demands.iter().filter(|demand| demand.kind == ServiceDemandKind::ForceRun);
        sorted_unique(force_run.map(|demand| &demand.service_ref))
    }

    /// The demanding scopes that still demand the service.
    pub fn demanders_for(&self, service_ref: &str) -> Vec<String> {
        let demanders = self.demands.iter().filter(|demand| demand.service_ref == service_ref);
        sorted_unique(demanders.map(|demand| &demand.demander_ref))
    }

    /// The number of live demands for the service.
    pub fn live_demand_count(&self, service_ref: &str) -> u64 {
        let mut count = 0_u64;
        for _demand in self.demands.iter().filter(|demand| demand.service_ref == service_ref) {
            count = count.saturating_add(1);
        }
        count
    }

    /// Whether the last live demand for the service is withdrawn.
    ///
    /// The rule is about demand only: the normal shutdown admission, resource, and receipt gates
    /// still apply.
    pub fn is_shutdown_eligible(&self, service_ref: &str) -> bool {
        self.live_demand_count(service_ref) == 0
    }
}

fn sorted_unique<'a>(refs: impl Iterator<Item = &'a String>) -> Vec<String> {
    refs.cloned().collect::<alloc::collections::BTreeSet<String>>().into_iter().collect()
}

fn is_demand_record(value: &PackedValue) -> bool {
    crate::packed::symbol_record_any(value, SERVICE_DEMAND_RECORD).is_some()
}
