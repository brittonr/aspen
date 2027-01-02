//! Sensitive-marker discovery and redaction over candidate bundle values.
//!
//! A value carries a sensitive token when it is a record whose symbol label, or a string whose
//! text, is one of the tokens [`is_sensitive_token`] names. The walk descends only record fields
//! and sequence items: labels, symbols, sets, dictionaries, embedded values, and other atoms are
//! neither tokens nor descended, and redaction copies them as they are. Each marker is identified
//! by the bundle, the `/`-separated child-index path, and the token ([`bundle_marker_ref`]).
//!
//! This is the exporter's disclosure law, not
//! `molten_preserves_core::inspect::catalog::find_sensitive`, which offers record labels and
//! symbols only, knows a smaller token set, descends sets, dictionaries, labels, and embedded
//! values, and stops at the first match.

use molten_preserves_core::model::*;

#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

const MARKERS_LABEL: &str = "retention bundle profile markers";
const SCAN_STACK_LABEL: &str = "retention bundle marker scan stack";
const REDACTION_STACK_LABEL: &str = "retention bundle redaction stack";

/// The tokens a bundle export treats as sensitive.
pub fn is_sensitive_token(value: &str) -> bool {
    matches!(
        value,
        "secret"
            | "confidential"
            | "credential"
            | "private"
            | "encrypted-ref"
            | "secret-ref-v1"
            | "encrypted-ref-v1"
            | crate::vocab::CLASS_PRIVATE_SECRET_REF
    )
}

/// Coordinates of one sensitive marker inside a retention bundle.
#[derive(Clone, Copy, Debug)]
pub struct MarkerTarget<'a> {
    pub bundle_ref: &'a str,
    pub path: &'a str,
    pub token: &'a str,
}

/// Starting path and bundle reference for sensitive-marker scanning and redaction.
#[derive(Clone, Copy, Debug)]
pub struct BundleScanTarget<'a> {
    pub path: &'a str,
    pub bundle_ref: &'a str,
}

/// The identity of one sensitive marker found at `target.path` inside `target.bundle_ref`.
pub fn bundle_marker_ref(target: MarkerTarget<'_>) -> String {
    molten_preserves_core::build::canonical_hash(&molten_preserves_core::build::record(
        "retention-bundle-sensitive-marker",
        vec![
            molten_preserves_core::build::string(target.bundle_ref),
            molten_preserves_core::build::string(target.path),
            molten_preserves_core::build::string(target.token),
        ],
    ))
}

/// The sensitive token `value` itself carries: its symbol record label, or its string.
fn sensitive_token(value: &PackedValue) -> Option<&str> {
    let token = match value {
        PackedValue::Record(record) => record.label.as_symbol(),
        PackedValue::String(text) => Some(text.as_str()),
        PackedValue::Boolean(_)
        | PackedValue::Double(_)
        | PackedValue::SignedInteger(_)
        | PackedValue::ByteString(_)
        | PackedValue::Symbol(_)
        | PackedValue::Sequence(_)
        | PackedValue::Set(_)
        | PackedValue::Dictionary(_)
        | PackedValue::Embedded(_) => None,
    };
    token.filter(|token| is_sensitive_token(token))
}

/// The fields of a record or the items of a sequence, with their indexes; nothing for any other
/// value.
fn indexed_children<'v>(value: &'v PackedValue, label: &str) -> crate::failure::Result<Vec<(usize, &'v PackedValue)>> {
    let values: &[PackedValue] = match value {
        PackedValue::Record(record) => &record.fields,
        PackedValue::Sequence(items) => items,
        PackedValue::Boolean(_)
        | PackedValue::Double(_)
        | PackedValue::SignedInteger(_)
        | PackedValue::ByteString(_)
        | PackedValue::String(_)
        | PackedValue::Symbol(_)
        | PackedValue::Set(_)
        | PackedValue::Dictionary(_)
        | PackedValue::Embedded(_) => &[],
    };
    let mut children = Vec::new();
    for child in values.iter().enumerate() {
        crate::guard::push_bounded(&mut children, child, crate::vocab::MAX_REFS, label)?;
    }
    debug_assert_eq!(children.len(), values.len());
    debug_assert!(u64::try_from(children.len()).is_ok_and(|n| n <= crate::vocab::MAX_REFS));
    Ok(children)
}

// r[impl molten.resources.no_std_retention_and_resources_kernels]
/// Appends the marker reference of every sensitive token in `value`, in preorder, without
/// deduplicating.
pub fn collect_sensitive_markers(
    value: &PackedValue,
    target: BundleScanTarget<'_>,
    marker_refs: &mut impl molten_preserves_core::bounded::VecSink<String>,
) -> crate::failure::Result<()> {
    let mut stack = Vec::new();
    crate::guard::push_bounded(&mut stack, (value, target.path.to_string()), crate::vocab::MAX_REFS, SCAN_STACK_LABEL)?;
    while let Some((current, current_path)) = stack.pop() {
        if let Some(token) = sensitive_token(current) {
            let marker_ref = bundle_marker_ref(MarkerTarget {
                bundle_ref: target.bundle_ref,
                path: &current_path,
                token,
            });
            crate::guard::push_bounded(marker_refs, marker_ref, crate::vocab::MAX_REFS, MARKERS_LABEL)?;
        }
        let children = indexed_children(current, "retention bundle marker scan children")?;
        for (index, child) in children.into_iter().rev() {
            let frame = (child, format!("{current_path}/{index}"));
            crate::guard::push_bounded(&mut stack, frame, crate::vocab::MAX_REFS, SCAN_STACK_LABEL)?;
        }
    }
    debug_assert!(stack.is_empty());
    debug_assert!(!target.bundle_ref.is_empty());
    Ok(())
}

// r[impl molten.resources.no_std_retention_and_resources_kernels]
/// `value` with every sensitive record or string replaced by
/// `<retention-bundle-redaction-marker "blake3:...">`; appends each marker reference in preorder.
pub fn redacted_value(
    value: &PackedValue,
    target: BundleScanTarget<'_>,
    marker_refs: &mut impl molten_preserves_core::bounded::VecSink<String>,
) -> crate::failure::Result<PackedValue> {
    let mut redaction = Redaction {
        bundle_ref: target.bundle_ref,
        marker_refs,
        frames: Vec::new(),
        results: Vec::new(),
    };
    redaction.push_frame(Frame::Visit {
        value,
        path: target.path.to_string(),
    })?;
    while let Some(frame) = redaction.frames.pop() {
        match frame {
            Frame::Visit { value, path } => redaction.visit(value, &path)?,
            Frame::Record { label, count } => {
                let fields = redaction.take_last(count, "retention bundle redaction record stack underflow")?;
                redaction.push_result(PackedValue::record(label.clone(), fields))?;
            }
            Frame::Sequence { count } => {
                let items = redaction.take_last(count, "retention bundle redaction sequence stack underflow")?;
                redaction.push_result(molten_preserves_core::build::sequence(items))?;
            }
        }
    }
    debug_assert!(redaction.frames.is_empty());
    debug_assert!(!target.bundle_ref.is_empty());
    redaction.finish()
}

/// One pending step of the iterative redaction walk.
#[octet::sealed_enum]
enum Frame<'v> {
    Visit { value: &'v PackedValue, path: String },
    Record { label: &'v PackedValue, count: usize },
    Sequence { count: usize },
}

/// The redaction walk's frame stack and finished values.
struct Redaction<'v, 'm, M> {
    bundle_ref: &'m str,
    marker_refs: &'m mut M,
    frames: Vec<Frame<'v>>,
    results: Vec<PackedValue>,
}

impl<'v, M> Redaction<'v, '_, M>
where M: molten_preserves_core::bounded::VecSink<String>
{
    fn push_frame(&mut self, frame: Frame<'v>) -> crate::failure::Result<()> {
        crate::guard::push_bounded(&mut self.frames, frame, crate::vocab::MAX_REFS, REDACTION_STACK_LABEL)
    }

    fn push_result(&mut self, value: PackedValue) -> crate::failure::Result<()> {
        crate::guard::push_bounded(&mut self.results, value, crate::vocab::MAX_REFS, "retention bundle redacted values")
    }

    /// Replaces a sensitive value, copies a value it does not descend, or schedules the rebuild
    /// of a record or sequence after its children.
    fn visit(&mut self, value: &'v PackedValue, path: &str) -> crate::failure::Result<()> {
        if let Some(token) = sensitive_token(value) {
            let marker_ref = bundle_marker_ref(MarkerTarget {
                bundle_ref: self.bundle_ref,
                path,
                token,
            });
            crate::guard::push_bounded(self.marker_refs, marker_ref.clone(), crate::vocab::MAX_REFS, MARKERS_LABEL)?;
            let marker = crate::codec::shapes::tagged_text(
                molten_preserves_core::view::FieldLabel("retention-bundle-redaction-marker"),
                &marker_ref,
            );
            return self.push_result(marker);
        }
        let frame = match value {
            PackedValue::Record(record) => Frame::Record {
                label: &record.label,
                count: record.fields.len(),
            },
            PackedValue::Sequence(items) => Frame::Sequence { count: items.len() },
            PackedValue::Boolean(_)
            | PackedValue::Double(_)
            | PackedValue::SignedInteger(_)
            | PackedValue::ByteString(_)
            | PackedValue::String(_)
            | PackedValue::Symbol(_)
            | PackedValue::Set(_)
            | PackedValue::Dictionary(_)
            | PackedValue::Embedded(_) => return self.push_result(value.clone()),
        };
        let children = indexed_children(value, "retention bundle redaction children")?;
        self.push_frame(frame)?;
        for (index, child) in children.into_iter().rev() {
            self.push_frame(Frame::Visit {
                value: child,
                path: format!("{path}/{index}"),
            })?;
        }
        debug_assert!(!self.frames.is_empty());
        debug_assert!(!self.bundle_ref.is_empty());
        Ok(())
    }

    /// The last `count` finished values, in order.
    fn take_last(&mut self, count: usize, message: &str) -> crate::failure::Result<Vec<PackedValue>> {
        let start = self
            .results
            .len()
            .checked_sub(count)
            .ok_or_else(|| crate::failure::KernelError::invalid_harness(message))?;
        Ok(self.results.split_off(start))
    }

    fn finish(mut self) -> crate::failure::Result<PackedValue> {
        if self.results.len() != 1 {
            return Err(crate::failure::KernelError::invalid_harness(
                "retention bundle redaction result stack mismatch",
            ));
        }
        self.results.pop().ok_or_else(|| {
            crate::failure::KernelError::invalid_harness("retention bundle redaction produced no result")
        })
    }
}
