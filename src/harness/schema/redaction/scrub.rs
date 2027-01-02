use preserves::ValueImpl;

const MAX_REDACTION_TRANSFORM_NODES: usize = 100_000;

const MAX_REDACTION_CONTAINER_ITEMS: usize = 100_000;

const _: () = assert!(MAX_REDACTION_TRANSFORM_NODES <= 1_000_000);

const _: () = assert!(MAX_REDACTION_CONTAINER_ITEMS <= 1_000_000);

#[octet::sealed_enum]
enum RedactionTraversalFrame {
    Enter {
        value: preserves::IOValue,
        path: String,
    },
    ExitRecord {
        original: preserves::IOValue,
        label: preserves::IOValue,
        field_count: usize,
    },
    ExitSequence {
        original: preserves::IOValue,
        item_count: usize,
    },
}

#[derive(Clone, Copy)]
pub(in super::super) struct BoundCap(pub(in super::super) usize);

pub(in super::super) fn ensure_redaction_bound(
    count: usize,
    limit: BoundCap,
    context: &str,
) -> crate::failures::Result<()> {
    let max_count = limit.0;
    if count > max_count {
        return Err(crate::failures::Failure::invalid_harness(format!(
            "{context} exceeds redaction transform bound {max_count}"
        )));
    }
    Ok(())
}

struct RedactionFrameStack {
    frames: Vec<RedactionTraversalFrame>,
}

impl RedactionFrameStack {
    fn new() -> Self {
        Self {
            frames: Vec::with_capacity(1),
        }
    }

    fn push(&mut self, frame: RedactionTraversalFrame) -> crate::failures::Result<()> {
        ensure_redaction_bound(
            self.frames.len().saturating_add(1),
            BoundCap(MAX_REDACTION_TRANSFORM_NODES),
            "redaction traversal stack",
        )?;
        self.frames.push(frame);
        Ok(())
    }

    fn pop(&mut self) -> Option<RedactionTraversalFrame> {
        self.frames.pop()
    }

    fn push_children(&mut self, child_entries: Vec<(preserves::IOValue, String)>) -> crate::failures::Result<()> {
        ensure_redaction_bound(
            self.frames.len().saturating_add(child_entries.len()),
            BoundCap(MAX_REDACTION_TRANSFORM_NODES),
            "redaction traversal stack",
        )?;
        for (child_value, child_path) in child_entries.into_iter().rev() {
            self.push(RedactionTraversalFrame::Enter {
                value: child_value,
                path: child_path,
            })?;
        }
        Ok(())
    }
}

struct RedactionOutputStack {
    values: Vec<preserves::IOValue>,
}

impl RedactionOutputStack {
    fn new() -> Self {
        Self {
            values: Vec::with_capacity(1),
        }
    }

    fn push(&mut self, value: preserves::IOValue) -> crate::failures::Result<()> {
        ensure_redaction_bound(
            self.values.len().saturating_add(1),
            BoundCap(MAX_REDACTION_TRANSFORM_NODES),
            "redaction traversal outputs",
        )?;
        self.values.push(value);
        Ok(())
    }

    fn take(&mut self, count: usize) -> crate::failures::Result<Vec<preserves::IOValue>> {
        if self.values.len() < count {
            return Err(crate::failures::Failure::invalid_harness("redaction traversal stack underflow"));
        }
        Ok(self.values.split_off(self.values.len().saturating_sub(count)))
    }

    fn finish(mut self) -> crate::failures::Result<preserves::IOValue> {
        if self.values.len() != 1 {
            return Err(crate::failures::Failure::invalid_harness("redaction traversal produced invalid output"));
        }
        self.values
            .pop()
            .ok_or_else(|| crate::failures::Failure::invalid_harness("redaction traversal produced no output"))
    }
}

fn bounded_redaction_child_count(value: &preserves::IOValue, context: &str) -> crate::failures::Result<usize> {
    let count = value.iter().count();
    ensure_redaction_bound(count, BoundCap(MAX_REDACTION_CONTAINER_ITEMS), context)?;
    Ok(count)
}

fn redaction_child_entries(
    value: &preserves::IOValue,
    path: &str,
    context: crate::codec::FieldLabel<'_>,
) -> crate::failures::Result<Vec<(preserves::IOValue, String)>> {
    let child_count = bounded_redaction_child_count(value, context.0)?;
    let mut entries = Vec::with_capacity(child_count);
    for (index, child) in value.iter().enumerate() {
        entries.push((crate::codec::value_to_iovalue(&child), format!("{path}/{index}")));
    }
    Ok(entries)
}

pub(in super::super) struct RedactionTraversal<'a> {
    stack: RedactionFrameStack,
    outputs: RedactionOutputStack,
    state: &'a mut super::super::filters::masking::RedactionTransformState,
}

impl<'a> RedactionTraversal<'a> {
    pub(in super::super) fn new(state: &'a mut super::super::filters::masking::RedactionTransformState) -> Self {
        Self {
            stack: RedactionFrameStack::new(),
            outputs: RedactionOutputStack::new(),
            state,
        }
    }

    pub(in super::super) fn run(
        mut self,
        value: &preserves::IOValue,
        path: &str,
    ) -> crate::failures::Result<preserves::IOValue> {
        self.stack.push(RedactionTraversalFrame::Enter {
            value: value.clone(),
            path: path.to_string(),
        })?;
        let mut visited_nodes = 0usize;
        while let Some(frame) = self.stack.pop() {
            visited_nodes = visited_nodes.saturating_add(1);
            ensure_redaction_bound(
                visited_nodes,
                BoundCap(MAX_REDACTION_TRANSFORM_NODES),
                "redaction traversal visited nodes",
            )?;
            self.handle(frame)?;
        }
        self.outputs.finish()
    }

    fn handle(&mut self, frame: RedactionTraversalFrame) -> crate::failures::Result<()> {
        match frame {
            RedactionTraversalFrame::Enter { value, path } => self.enter(value, path),
            RedactionTraversalFrame::ExitRecord {
                original,
                label,
                field_count,
            } => self.exit_record(original, label, field_count),
            RedactionTraversalFrame::ExitSequence { original, item_count } => self.exit_sequence(original, item_count),
        }
    }

    fn enter(&mut self, value: preserves::IOValue, path: String) -> crate::failures::Result<()> {
        if let Some(label) = super::super::filters::masking::record_label_string(&value)
            && super::super::filters::disclosure::is_sensitive_record_label(&label)
        {
            let redacted = super::super::filters::masking::transform_sensitive_record(
                &value,
                super::super::filters::masking::SensitiveLocation {
                    label: &label,
                    path: &path,
                },
                self.state,
            )?;
            return self.outputs.push(redacted);
        }
        debug_assert!(!path.is_empty());
        debug_assert!(self.stack.frames.len() <= MAX_REDACTION_TRANSFORM_NODES);
        match value.value_class() {
            preserves::ValueClass::Atomic(_) | preserves::ValueClass::Embedded => self.outputs.push(value),
            preserves::ValueClass::Compound(preserves::CompoundClass::Record) => self.enter_record(value, path),
            preserves::ValueClass::Compound(preserves::CompoundClass::Sequence) => self.enter_sequence(value, path),
            preserves::ValueClass::Compound(preserves::CompoundClass::Set)
            | preserves::ValueClass::Compound(preserves::CompoundClass::Dictionary) => self.outputs.push(value),
        }
    }

    fn enter_record(&mut self, value: preserves::IOValue, path: String) -> crate::failures::Result<()> {
        let label = crate::codec::value_to_iovalue(&value.label());
        let child_entries =
            redaction_child_entries(&value, &path, crate::codec::FieldLabel("redaction record fields"))?;
        self.stack.push(RedactionTraversalFrame::ExitRecord {
            original: value,
            label,
            field_count: child_entries.len(),
        })?;
        self.stack.push_children(child_entries)
    }

    fn enter_sequence(&mut self, value: preserves::IOValue, path: String) -> crate::failures::Result<()> {
        let child_entries =
            redaction_child_entries(&value, &path, crate::codec::FieldLabel("redaction sequence items"))?;
        self.stack.push(RedactionTraversalFrame::ExitSequence {
            original: value,
            item_count: child_entries.len(),
        })?;
        self.stack.push_children(child_entries)
    }

    fn exit_record(
        &mut self,
        original: preserves::IOValue,
        label: preserves::IOValue,
        field_count: usize,
    ) -> crate::failures::Result<()> {
        let fields = self.outputs.take(field_count)?;
        self.push_rebuilt(original, preserves::IOValue::record(label, fields))
    }

    fn exit_sequence(&mut self, original: preserves::IOValue, item_count: usize) -> crate::failures::Result<()> {
        let values = self.outputs.take(item_count)?;
        self.push_rebuilt(original, crate::codec::sequence(values))
    }

    fn push_rebuilt(
        &mut self,
        original: preserves::IOValue,
        rebuilt: preserves::IOValue,
    ) -> crate::failures::Result<()> {
        if rebuilt == original {
            self.outputs.push(original)
        } else {
            self.outputs.push(rebuilt)
        }
    }
}
