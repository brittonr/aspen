use super::codec::*;
use super::*;

pub(super) struct RewriteStringValuesInput<'a> {
    pub(super) value: &'a IoValue,
    pub(super) from: &'a str,
    pub(super) to: &'a str,
    pub(super) path: &'a str,
    pub(super) changed_paths: &'a mut Vec<String>,
}

pub(super) fn rewrite_string_values(input: RewriteStringValuesInput<'_>) -> Result<IoValue> {
    let mut traversal = TextTraversal::new(TextTraversalInput {
        value: input.value,
        from: input.from,
        to: input.to,
        path: input.path,
        changed_paths: input.changed_paths,
    })?;
    traversal.run()?;
    traversal.output()
}

#[octet::sealed_enum]
enum TextFrame {
    Visit {
        value: IoValue,
        path: String,
    },
    FinishRecord {
        original: IoValue,
        label: IoValue,
        child_count: usize,
        changed_count_before: usize,
    },
    FinishSequence {
        original: IoValue,
        child_count: usize,
        changed_count_before: usize,
    },
}

struct FinishScope {
    child_count: usize,
    changed_count_before: usize,
}

struct TextTraversalInput<'a> {
    value: &'a IoValue,
    from: &'a str,
    to: &'a str,
    path: &'a str,
    changed_paths: &'a mut Vec<String>,
}

struct TextTraversal<'a> {
    from: &'a str,
    to: &'a str,
    changed_paths: &'a mut Vec<String>,
    frames: Vec<TextFrame>,
    outputs: Vec<IoValue>,
}

impl<'a> TextTraversal<'a> {
    fn new(input: TextTraversalInput<'a>) -> Result<Self> {
        let mut traversal = Self {
            from: input.from,
            to: input.to,
            changed_paths: input.changed_paths,
            frames: Vec::with_capacity(1),
            outputs: Vec::with_capacity(1),
        };
        traversal.push_frame(TextFrame::Visit {
            value: input.value.clone(),
            path: input.path.to_string(),
        })?;
        Ok(traversal)
    }

    fn run(&mut self) -> Result<()> {
        while let Some(frame) = self.frames.pop() {
            match frame {
                TextFrame::Visit { value, path } => self.visit(value, path)?,
                TextFrame::FinishRecord {
                    original,
                    label,
                    child_count,
                    changed_count_before,
                } => self.finish_record(original, label, FinishScope {
                    child_count,
                    changed_count_before,
                })?,
                TextFrame::FinishSequence {
                    original,
                    child_count,
                    changed_count_before,
                } => self.finish_sequence(original, FinishScope {
                    child_count,
                    changed_count_before,
                })?,
            }
        }
        debug_assert!(self.frames.is_empty());
        debug_assert_eq!(self.outputs.len(), 1);
        Ok(())
    }

    fn output(mut self) -> Result<IoValue> {
        let output_count = self.outputs.len();
        if output_count != 1 {
            return Err(Failure::invalid_harness(format!("rewrite traversal produced {output_count} outputs")));
        }
        self.outputs.pop().ok_or_else(|| Failure::invalid_harness("rewrite traversal produced no output"))
    }

    fn visit(&mut self, current: IoValue, current_path: String) -> Result<()> {
        if current.as_string().is_some_and(|text| text.as_ref() == self.from) {
            push_bounded(&mut *self.changed_paths, current_path, MAX_REWRITE_ITEMS, "rewrite changed paths")?;
            self.push_output(string(self.to))?;
            return Ok(());
        }
        match current.value_class() {
            ValueClass::Atomic(_) | ValueClass::Embedded => self.push_output(current),
            ValueClass::Compound(CompoundClass::Record) => self.visit_record(current, current_path),
            ValueClass::Compound(CompoundClass::Sequence) => self.visit_sequence(current, current_path),
            ValueClass::Compound(CompoundClass::Set) | ValueClass::Compound(CompoundClass::Dictionary) => {
                self.push_output(current)
            }
        }
    }

    fn visit_record(&mut self, current: IoValue, current_path: String) -> Result<()> {
        debug_assert!(current.is_record());
        let label = value_to_iovalue(&current.label());
        let label_name = record_label_name(&current);
        let changed_count_before = self.changed_paths.len();
        let mut children = Vec::new();
        for (index, child) in current.iter().enumerate() {
            push_bounded(
                &mut children,
                TextFrame::Visit {
                    value: value_to_iovalue(&child),
                    path: format!("{current_path}/{label_name}/{index}"),
                },
                MAX_REWRITE_ITEMS,
                "rewrite traversal child frames",
            )?;
        }
        debug_assert!(children.len() <= MAX_REWRITE_ITEMS);
        self.push_frame(TextFrame::FinishRecord {
            original: current,
            label,
            child_count: children.len(),
            changed_count_before,
        })?;
        self.push_children(children)
    }

    fn visit_sequence(&mut self, current: IoValue, current_path: String) -> Result<()> {
        debug_assert!(matches!(current.value_class(), ValueClass::Compound(CompoundClass::Sequence)));
        let changed_count_before = self.changed_paths.len();
        let mut children = Vec::new();
        for (index, child) in current.iter().enumerate() {
            push_bounded(
                &mut children,
                TextFrame::Visit {
                    value: value_to_iovalue(&child),
                    path: format!("{current_path}/{index}"),
                },
                MAX_REWRITE_ITEMS,
                "rewrite traversal child frames",
            )?;
        }
        debug_assert!(children.len() <= MAX_REWRITE_ITEMS);
        self.push_frame(TextFrame::FinishSequence {
            original: current,
            child_count: children.len(),
            changed_count_before,
        })?;
        self.push_children(children)
    }

    fn finish_record(&mut self, original: IoValue, label: IoValue, scope: FinishScope) -> Result<()> {
        let fields = self.take_child_outputs(scope.child_count, "rewrite record output count underflow")?;
        let rewritten = if self.changed_paths.len() == scope.changed_count_before {
            original
        } else {
            IoValue::record(label, fields)
        };
        self.push_output(rewritten)
    }

    fn finish_sequence(&mut self, original: IoValue, scope: FinishScope) -> Result<()> {
        let items = self.take_child_outputs(scope.child_count, "rewrite sequence output count underflow")?;
        let rewritten = if self.changed_paths.len() == scope.changed_count_before {
            original
        } else {
            sequence(items)
        };
        self.push_output(rewritten)
    }

    fn take_child_outputs(&mut self, child_count: usize, label: &str) -> Result<Vec<IoValue>> {
        let start = self.outputs.len().checked_sub(child_count).ok_or_else(|| Failure::invalid_harness(label))?;
        Ok(self.outputs.split_off(start))
    }

    fn push_children(&mut self, children: Vec<TextFrame>) -> Result<()> {
        for child in children.into_iter().rev() {
            self.push_frame(child)?;
        }
        Ok(())
    }

    fn push_frame(&mut self, frame: TextFrame) -> Result<()> {
        push_bounded(&mut self.frames, frame, MAX_REWRITE_ITEMS, "rewrite traversal frames")
    }

    fn push_output(&mut self, output: IoValue) -> Result<()> {
        push_bounded(&mut self.outputs, output, MAX_REWRITE_ITEMS, "rewrite traversal outputs")
    }
}
