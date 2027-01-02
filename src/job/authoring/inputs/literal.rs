use super::*;

#[octet::sealed_enum]
enum LiteralFrame<'a> {
    Value(&'a serde_json::Value, usize),
    Array(std::slice::Iter<'a, serde_json::Value>, usize, bool),
    Record(serde_json::map::Iter<'a>, usize, bool),
}

struct Buffer {
    text: String,
}

impl Buffer {
    fn append(&mut self, text: &str) -> Result<()> {
        checked_count_sum(
            CountAddends {
                left: self.text.len(),
                right: text.len(),
            },
            CountLimit(MAX_JOB_AUTHORING_BYTES),
            "captured parameter bytes",
        )?;
        self.text.push_str(text);
        Ok(())
    }

    fn append_u64(&mut self, value: u64) -> Result<()> {
        let text = value.to_string();
        self.append(&text)
    }
}

fn nickel_quoted(value: &str) -> Result<String> {
    if value.contains("%{") {
        return Err(Failure::invalid_harness("captured parameter interpolation is unsupported"));
    }
    serde_json::to_string(value).map_err(|error| Failure::invalid_harness(error.to_string()))
}

pub(in super::super) fn job_nickel_literal(value: &serde_json::Value, depth: usize) -> Result<String> {
    let mut budget = 0;
    super::super::authoring_inputs::args::bound_job_parameters(value, depth, &mut budget)?;
    let mut output = Buffer {
        text: String::with_capacity(budget),
    };
    // Admission bounds depth, so a current value plus its ancestor iterators
    // requires at most 34 slots, independent of array/record width.
    let mut pending = Vec::with_capacity(34);
    pending.push(LiteralFrame::Value(value, depth));
    // Each admitted value and each container edge consumes at most three frames.
    for _ in 0..(3 * MAX_JOB_AUTHORING_BYTES) {
        let Some(frame) = pending.pop() else {
            debug_assert!(output.text.len() <= MAX_JOB_AUTHORING_BYTES);
            debug_assert!(pending.is_empty());
            return Ok(output.text);
        };
        match frame {
            LiteralFrame::Value(value, depth) => emit_literal_value(value, depth, &mut output, &mut pending)?,
            LiteralFrame::Array(mut values, depth, is_first) => {
                if let Some(value) = values.next() {
                    if !is_first {
                        output.append(",")?;
                    }
                    pending.push(LiteralFrame::Array(values, depth, false));
                    pending.push(LiteralFrame::Value(value, depth));
                } else {
                    output.append("]")?;
                }
            }
            LiteralFrame::Record(mut values, depth, is_first) => {
                if let Some((key, value)) = values.next() {
                    ensure_count_at_most(depth, CountLimit(32), "captured parameter depth")?;
                    if !is_first {
                        output.append(",")?;
                    }
                    output.append(&nickel_quoted(key)?)?;
                    output.append(" = ")?;
                    pending.push(LiteralFrame::Record(values, depth, false));
                    pending.push(LiteralFrame::Value(value, depth));
                } else {
                    output.append("}")?;
                }
            }
        }
    }
    Err(Failure::invalid_harness("captured literal traversal exceeded its admitted work bound"))
}

fn emit_literal_value<'a>(
    value: &'a serde_json::Value,
    depth: usize,
    output: &mut Buffer,
    pending: &mut Vec<LiteralFrame<'a>>,
) -> Result<()> {
    ensure_count_at_most(depth, CountLimit(32), "captured parameter depth")?;
    debug_assert!(depth <= 32);
    debug_assert!(output.text.len() <= MAX_JOB_AUTHORING_BYTES);
    match value {
        serde_json::Value::Null => output.append("null"),
        serde_json::Value::Bool(value) => output.append(if *value { "true" } else { "false" }),
        serde_json::Value::Number(value) => {
            let value =
                value.as_u64().ok_or_else(|| Failure::invalid_harness("captured numbers must be lossless u64"))?;
            output.append_u64(value)
        }
        serde_json::Value::String(value) => output.append(&nickel_quoted(value)?),
        serde_json::Value::Array(values) => {
            ensure_count_at_most(values.len(), CountLimit(MAX_JOB_STAGE_VALUES), "captured parameter array")?;
            output.append("[")?;
            pending.push(LiteralFrame::Array(values.iter(), depth.saturating_add(1), true));
            Ok(())
        }
        serde_json::Value::Object(values) => {
            ensure_count_at_most(values.len(), CountLimit(MAX_JOB_NODES), "captured parameter record")?;
            output.append("{")?;
            pending.push(LiteralFrame::Record(values.iter(), depth.saturating_add(1), true));
            Ok(())
        }
    }
}
