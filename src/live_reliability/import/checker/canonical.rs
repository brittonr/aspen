//! Canonical JSON-to-Preserves projection for bounded live reliability evidence.

#[octet::sealed_enum]
enum ProjectStep<'a> {
    Visit(&'a serde_json::Value, usize),
    Array(usize),
    Entry(&'a str),
    Map(usize),
}

pub(super) fn project(
    root: &serde_json::Value,
    depth: usize,
    remaining: &mut u64,
) -> Result<preserves::IOValue, String> {
    let mut work = Vec::with_capacity(16);
    work.push(ProjectStep::Visit(root, depth));
    let mut out = Vec::with_capacity(16);
    while let Some(step) = work.pop() {
        match step {
            ProjectStep::Visit(value, depth) => project_visit(value, depth, remaining, &mut work, &mut out)?,
            ProjectStep::Array(count) => {
                let items = out.split_off(out.len().saturating_sub(count));
                out.push(crate::codec::sequence(items));
            }
            ProjectStep::Entry(key) => match out.pop() {
                Some(item) => out.push(crate::codec::record("entry", vec![crate::codec::string(key), item])),
                None => break,
            },
            ProjectStep::Map(count) => {
                let fields = out.split_off(out.len().saturating_sub(count));
                out.push(crate::codec::record("map", fields));
            }
        }
    }
    debug_assert!(work.is_empty() || out.is_empty());
    debug_assert!(out.len() <= 1);
    out.pop().ok_or_else(|| "canonical-value-bound".to_owned())
}

fn project_visit<'a>(
    value: &'a serde_json::Value,
    depth: usize,
    remaining: &mut u64,
    work: &mut Vec<ProjectStep<'a>>,
    out: &mut Vec<preserves::IOValue>,
) -> Result<(), String> {
    if depth > 32 || *remaining == 0 {
        return Err("canonical-value-bound".into());
    }
    *remaining = (*remaining).saturating_sub(1);
    match value {
        serde_json::Value::Null => out.push(crate::codec::record("null", vec![])),
        serde_json::Value::Bool(v) => out.push(crate::codec::bool_value(crate::codec::BooleanAtom::from(*v))),
        serde_json::Value::Number(v) => {
            out.push(crate::codec::record("integer", vec![crate::codec::string(v.to_string())]));
        }
        serde_json::Value::String(v) if v.len() <= 1_048_576 => out.push(crate::codec::string(v)),
        serde_json::Value::String(_) => return Err("canonical-string-bound".into()),
        serde_json::Value::Array(values) => {
            work.push(ProjectStep::Array(values.len()));
            work.extend(values.iter().rev().map(|v| ProjectStep::Visit(v, depth.saturating_add(1))));
        }
        serde_json::Value::Object(values) => {
            let ordered: std::collections::BTreeMap<_, _> = values.iter().collect();
            work.push(ProjectStep::Map(ordered.len()));
            for (k, v) in ordered.into_iter().rev() {
                work.push(ProjectStep::Entry(k.as_str()));
                work.push(ProjectStep::Visit(v, depth.saturating_add(1)));
            }
        }
    }
    debug_assert!(depth <= 32);
    debug_assert!(!work.is_empty() || !out.is_empty());
    Ok(())
}
