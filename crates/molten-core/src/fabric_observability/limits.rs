//! Bounded cardinality admission for live Prometheus/OpenMetrics and OTLP telemetry.
//!
//! Enforces strict ceilings on active series and distinct values per label key, folding excess
//! combinations into an explicit bounded overflow bucket instead of growing memory unboundedly.

use alloc::collections::*;

use super::*;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

/// Label value substituted when a label key or series table exceeds its cardinality budget.
pub const OVERFLOW_LABEL_VALUE: &str = "__overflow__";
/// Synthetic metric series carrying folded cardinality overflow counts.
pub const OVERFLOW_SERIES_METRIC: &str = "aspen_observability_cardinality_overflow_total";

/// Explicit upper bounds enforced by [`CardinalityBudget`].
// r[impl molten.fabric_observability.live_telemetry_and_causal_propagation]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CardinalityBudgetConfig {
    pub max_series: u32,
    pub max_labels_per_series: u32,
    pub max_label_name_bytes: u32,
    pub max_label_value_bytes: u32,
    pub max_values_per_label_key: u32,
}

/// Validation failure returned when cardinality configuration or input labels are malformed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CardinalityIssue {
    ZeroBound(&'static str),
    InvalidMetricName,
    InvalidLabelName(String),
    LabelCountExceeded { maximum: u32 },
    LabelNameTooLong { name: String, maximum: u32 },
    LabelValueTooLong { name: String, maximum: u32 },
    DuplicateLabelName(String),
}

/// Canonical, sorted identity of one admitted or overflow metric series.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct CardinalitySeriesKey {
    pub metric_name: String,
    pub labels: Vec<(String, String)>,
}

/// Why a candidate series was folded into the bounded overflow bucket.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CardinalityOverflowReason {
    SeriesLimitReached,
    LabelValueLimitReached { label_name: String },
}

/// Outcome of admitting a metric series against a [`CardinalityBudget`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CardinalityDecision {
    Admitted {
        series_key: CardinalitySeriesKey,
        active_series: u32,
    },
    FoldedToOverflow {
        overflow_series_key: CardinalitySeriesKey,
        overflow_count: u64,
        reason: CardinalityOverflowReason,
    },
}

/// Pure, bounded telemetry series cardinality limiter.
// r[impl molten.fabric_observability.live_telemetry_and_causal_propagation]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CardinalityBudget {
    config: CardinalityBudgetConfig,
    admitted_series: BTreeSet<CardinalitySeriesKey>,
    active_series_count: u32,
    admitted_metrics: BTreeSet<String>,
    distinct_values_by_label: BTreeMap<String, (BTreeSet<String>, u32)>,
    overflow_count: u64,
}

impl CardinalityBudget {
    /// Construct a cardinality budget, rejecting any zero bound fail-closed.
    pub fn new(config: CardinalityBudgetConfig) -> Result<Self, CardinalityIssue> {
        validate_config(config)?;
        Ok(Self {
            config,
            admitted_series: BTreeSet::new(),
            active_series_count: 0,
            admitted_metrics: BTreeSet::new(),
            distinct_values_by_label: BTreeMap::new(),
            overflow_count: 0,
        })
    }

    /// Admit a candidate `(metric_name, labels)` series or fold excess cardinality to overflow.
    pub fn admit(
        &mut self,
        metric_name: &str,
        labels: &[(&str, &str)],
    ) -> Result<CardinalityDecision, CardinalityIssue> {
        let normalized_labels = normalize_and_validate(self.config, metric_name, labels)?;
        let candidate = CardinalitySeriesKey {
            metric_name: metric_name.to_string(),
            labels: normalized_labels,
        };
        if self.admitted_series.contains(&candidate) {
            return Ok(CardinalityDecision::Admitted {
                series_key: candidate,
                active_series: self.active_series_count,
            });
        }
        if let Some(overflow_label) = self.first_overflowing_label(&candidate.labels) {
            self.overflow_count = self.overflow_count.saturating_add(1);
            let source_metric = self.bounded_metric_tag(metric_name);
            return Ok(CardinalityDecision::FoldedToOverflow {
                overflow_series_key: overflow_series_key(OverflowDimension {
                    source_metric,
                    overflow_dimension: &overflow_label,
                }),
                overflow_count: self.overflow_count,
                reason: CardinalityOverflowReason::LabelValueLimitReached {
                    label_name: overflow_label,
                },
            });
        }
        if self.active_series_count >= self.config.max_series {
            self.overflow_count = self.overflow_count.saturating_add(1);
            let source_metric = self.bounded_metric_tag(metric_name);
            return Ok(CardinalityDecision::FoldedToOverflow {
                overflow_series_key: overflow_series_key(OverflowDimension {
                    source_metric,
                    overflow_dimension: "__series__",
                }),
                overflow_count: self.overflow_count,
                reason: CardinalityOverflowReason::SeriesLimitReached,
            });
        }
        self.record_admitted(candidate.clone());
        debug_assert!(self.admitted_series.contains(&candidate));
        debug_assert!(self.active_series_count <= self.config.max_series);
        Ok(CardinalityDecision::Admitted {
            series_key: candidate,
            active_series: self.active_series_count,
        })
    }

    pub const fn config(&self) -> CardinalityBudgetConfig {
        self.config
    }

    pub const fn active_series_count(&self) -> u32 {
        self.active_series_count
    }

    pub const fn overflow_count(&self) -> u64 {
        self.overflow_count
    }

    pub fn distinct_values_for_label(&self, label_name: &str) -> u32 {
        self.distinct_values_by_label.get(label_name).map_or(0, |(_, count)| *count)
    }

    fn first_overflowing_label(&self, labels: &[(String, String)]) -> Option<String> {
        for (name, value) in labels {
            if let Some((seen, count)) = self.distinct_values_by_label.get(name)
                && !seen.contains(value)
                && *count >= self.config.max_values_per_label_key
            {
                return Some(name.clone());
            }
        }
        None
    }

    fn bounded_metric_tag<'a>(&self, metric_name: &'a str) -> &'a str {
        if self.admitted_metrics.contains(metric_name) {
            metric_name
        } else {
            OVERFLOW_LABEL_VALUE
        }
    }

    fn record_admitted(&mut self, series: CardinalitySeriesKey) {
        self.admitted_metrics.insert(series.metric_name.clone());
        for (name, value) in &series.labels {
            let (seen, count) = self.distinct_values_by_label.entry(name.clone()).or_default();
            if seen.insert(value.clone()) {
                *count = count.saturating_add(1);
            }
        }
        if self.admitted_series.insert(series) {
            self.active_series_count = self.active_series_count.saturating_add(1);
        }
    }
}

fn validate_config(config: CardinalityBudgetConfig) -> Result<(), CardinalityIssue> {
    for (field, value) in [
        ("max_series", config.max_series),
        ("max_labels_per_series", config.max_labels_per_series),
        ("max_label_name_bytes", config.max_label_name_bytes),
        ("max_label_value_bytes", config.max_label_value_bytes),
        ("max_values_per_label_key", config.max_values_per_label_key),
    ] {
        if value == 0 {
            return Err(CardinalityIssue::ZeroBound(field));
        }
    }
    Ok(())
}

fn len_exceeds_u32(len: usize, maximum: u32) -> bool {
    match u32::try_from(len) {
        Ok(actual) => actual > maximum,
        Err(_) => true,
    }
}

fn normalize_and_validate(
    config: CardinalityBudgetConfig,
    metric_name: &str,
    labels: &[(&str, &str)],
) -> Result<Vec<(String, String)>, CardinalityIssue> {
    if metric_name.is_empty()
        || metric_name.len() > MAX_OBSERVATION_TEXT_BYTES
        || !crate::fabric::valid_fabric_token(metric_name)
    {
        return Err(CardinalityIssue::InvalidMetricName);
    }
    if len_exceeds_u32(labels.len(), config.max_labels_per_series) {
        return Err(CardinalityIssue::LabelCountExceeded {
            maximum: config.max_labels_per_series,
        });
    }
    let mut seen_names = BTreeSet::new();
    for &(name, value) in labels {
        validate_label_pair(config, LabelPair { name, value })?;
        if !seen_names.insert(name) {
            return Err(CardinalityIssue::DuplicateLabelName(name.to_string()));
        }
    }
    let mut normalized: Vec<(String, String)> =
        labels.iter().map(|&(name, value)| (name.to_string(), value.to_string())).collect();
    normalized.sort();
    debug_assert_eq!(normalized.len(), labels.len());
    debug_assert_eq!(seen_names.len(), labels.len());
    Ok(normalized)
}

struct LabelPair<'a> {
    name: &'a str,
    value: &'a str,
}

struct OverflowDimension<'a> {
    source_metric: &'a str,
    overflow_dimension: &'a str,
}

fn validate_label_pair(config: CardinalityBudgetConfig, pair: LabelPair<'_>) -> Result<(), CardinalityIssue> {
    if pair.name.is_empty() || !crate::fabric::valid_fabric_token(pair.name) {
        return Err(CardinalityIssue::InvalidLabelName(pair.name.to_string()));
    }
    if len_exceeds_u32(pair.name.len(), config.max_label_name_bytes) {
        return Err(CardinalityIssue::LabelNameTooLong {
            name: pair.name.to_string(),
            maximum: config.max_label_name_bytes,
        });
    }
    if len_exceeds_u32(pair.value.len(), config.max_label_value_bytes) {
        return Err(CardinalityIssue::LabelValueTooLong {
            name: pair.name.to_string(),
            maximum: config.max_label_value_bytes,
        });
    }
    Ok(())
}

fn overflow_series_key(overflow: OverflowDimension<'_>) -> CardinalitySeriesKey {
    CardinalitySeriesKey {
        metric_name: OVERFLOW_SERIES_METRIC.to_string(),
        labels: vec![
            ("overflow_dimension".to_string(), overflow.overflow_dimension.to_string()),
            ("source_metric".to_string(), overflow.source_metric.to_string()),
        ],
    }
}
