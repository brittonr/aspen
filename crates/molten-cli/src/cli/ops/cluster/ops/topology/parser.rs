//! Bounded Nickel record parser enforcing strict size, line, depth, and field ceilings.
// r[impl molten.operator_workflow.dev_cluster_and_embedded_nickel]

pub(crate) const MAX_CLUSTER_TOPOLOGY_BYTES: u64 = 64 * 1024;
const MAX_TOPOLOGY_LINES: usize = 512;
const MAX_TOPOLOGY_DEPTH: usize = 16;
const MAX_TOPOLOGY_FIELDS: usize = 256;

const FORBIDDEN_UNBOUNDED_CONSTRUCTS: &[&str] = &[
    "import ",
    "import\"",
    "let rec ",
    "std.array.generate",
    "std.contract.from_predicate",
];

#[derive(Debug, Clone)]
#[octet::sealed_enum]
pub(super) enum NclValue {
    String(String),
    Int(u64),
    Bool,
    List(Vec<NclValue>),
    Record(std::collections::BTreeMap<String, NclValue>),
}

pub(super) fn parse_bounded_record(
    raw: &str,
) -> molten::failures::Result<std::collections::BTreeMap<String, NclValue>> {
    if raw.trim().is_empty() {
        return Err(molten::failures::Failure::invalid_harness("cluster topology manifest is empty"));
    }
    if raw.len() as u64 > MAX_CLUSTER_TOPOLOGY_BYTES {
        return Err(molten::failures::Failure::invalid_harness(format!(
            "cluster topology exceeds {MAX_CLUSTER_TOPOLOGY_BYTES}-byte ceiling"
        )));
    }
    if raw.lines().count() > MAX_TOPOLOGY_LINES {
        return Err(molten::failures::Failure::invalid_harness(format!(
            "cluster topology exceeds {MAX_TOPOLOGY_LINES}-line evaluation ceiling"
        )));
    }
    let stripped = strip_line_comments(raw);
    for forbidden in FORBIDDEN_UNBOUNDED_CONSTRUCTS {
        if stripped.contains(forbidden) {
            return Err(molten::failures::Failure::invalid_harness(format!(
                "cluster topology contains forbidden unbounded Nickel construct `{}`",
                forbidden.trim()
            )));
        }
    }

    let mut parser = BoundedNclParser::new(&stripped);
    let root_value = parser.parse_value(0)?;
    parser.skip_ws();
    if !parser.is_eof() {
        return Err(molten::failures::Failure::invalid_harness("cluster topology contains trailing unparsed tokens"));
    }
    let NclValue::Record(root) = root_value else {
        return Err(molten::failures::Failure::invalid_harness("cluster topology root must be a Nickel record"));
    };
    debug_assert!(parser.is_eof());
    debug_assert!(parser.field_budget <= MAX_TOPOLOGY_FIELDS);
    Ok(root)
}

fn strip_line_comments(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    for line in raw.lines() {
        let mut is_in_string = false;
        let mut is_escaped = false;
        for ch in line.chars() {
            if is_in_string {
                out.push(ch);
                match (is_escaped, ch) {
                    (true, _) => is_escaped = false,
                    (false, '\\') => is_escaped = true,
                    (false, '"') => is_in_string = false,
                    (false, _) => {}
                }
                continue;
            }
            if ch == '"' {
                is_in_string = true;
                out.push(ch);
                continue;
            }
            if ch == '#' {
                break;
            }
            out.push(ch);
        }
        out.push('\n');
    }
    debug_assert_eq!(out.lines().count(), raw.lines().count());
    debug_assert!(out.len() <= raw.len().saturating_add(1));
    out
}

struct BoundedNclParser<'a> {
    bytes: &'a [u8],
    pos: usize,
    field_budget: usize,
}

impl<'a> BoundedNclParser<'a> {
    const fn new(source: &'a str) -> Self {
        Self {
            bytes: source.as_bytes(),
            pos: 0,
            field_budget: 0,
        }
    }

    const fn is_eof(&self) -> bool {
        self.pos >= self.bytes.len()
    }

    fn peek(&self) -> Option<u8> {
        self.bytes.get(self.pos).copied()
    }

    fn skip_ws(&mut self) {
        while let Some(b) = self.peek() {
            if b.is_ascii_whitespace() {
                self.pos = self.pos.saturating_add(1);
            } else {
                break;
            }
        }
    }

    fn parse_value(&mut self, depth: usize) -> molten::failures::Result<NclValue> {
        if depth > MAX_TOPOLOGY_DEPTH {
            return Err(molten::failures::Failure::invalid_harness(format!(
                "cluster topology exceeds maximum nesting depth {MAX_TOPOLOGY_DEPTH}"
            )));
        }
        self.skip_ws();
        match self.peek() {
            Some(b'{') => self.parse_record(depth.saturating_add(1)),
            Some(b'[') => self.parse_list(depth.saturating_add(1)),
            Some(b'"') => self.parse_string().map(NclValue::String),
            Some(b) if b.is_ascii_digit() => self.parse_int().map(NclValue::Int),
            Some(_) => self.parse_bool(),
            None => Err(molten::failures::Failure::invalid_harness("unexpected end of Nickel topology")),
        }
    }

    fn parse_record(&mut self, depth: usize) -> molten::failures::Result<NclValue> {
        debug_assert_eq!(self.peek(), Some(b'{'));
        self.pos = self.pos.saturating_add(1);
        let mut map = std::collections::BTreeMap::new();
        loop {
            self.skip_ws();
            if self.peek() == Some(b'}') {
                self.pos = self.pos.saturating_add(1);
                debug_assert!(self.field_budget <= MAX_TOPOLOGY_FIELDS);
                return Ok(NclValue::Record(map));
            }
            self.field_budget = self.field_budget.saturating_add(1);
            if self.field_budget > MAX_TOPOLOGY_FIELDS {
                return Err(molten::failures::Failure::invalid_harness(format!(
                    "cluster topology exceeds maximum {MAX_TOPOLOGY_FIELDS} fields"
                )));
            }
            let key = if self.peek() == Some(b'"') {
                self.parse_string()?
            } else {
                self.parse_ident()?
            };
            self.skip_ws();
            if self.peek() != Some(b'=') {
                return Err(molten::failures::Failure::invalid_harness(format!(
                    "expected `=` after Nickel record field `{key}`"
                )));
            }
            self.pos = self.pos.saturating_add(1);
            let val = self.parse_value(depth)?;
            if map.insert(key.clone(), val).is_some() {
                return Err(molten::failures::Failure::invalid_harness(format!("duplicate Nickel record key `{key}`")));
            }
            self.skip_ws();
            match self.peek() {
                Some(b',') => self.pos = self.pos.saturating_add(1),
                Some(b'}') => {}
                Some(_) | None => {
                    return Err(molten::failures::Failure::invalid_harness("expected `,` or `}` in Nickel record"));
                }
            }
        }
    }

    fn parse_list(&mut self, depth: usize) -> molten::failures::Result<NclValue> {
        debug_assert_eq!(self.peek(), Some(b'['));
        self.pos = self.pos.saturating_add(1);
        let mut items = Vec::new();
        loop {
            self.skip_ws();
            if self.peek() == Some(b']') {
                self.pos = self.pos.saturating_add(1);
                debug_assert!(items.len() <= MAX_TOPOLOGY_FIELDS);
                return Ok(NclValue::List(items));
            }
            if items.len() >= MAX_TOPOLOGY_FIELDS {
                return Err(molten::failures::Failure::invalid_harness("Nickel topology list exceeds item bound"));
            }
            items.push(self.parse_value(depth)?);
            self.skip_ws();
            match self.peek() {
                Some(b',') => self.pos = self.pos.saturating_add(1),
                Some(b']') => {}
                Some(_) | None => {
                    return Err(molten::failures::Failure::invalid_harness("expected `,` or `]` in Nickel list"));
                }
            }
        }
    }

    fn parse_string(&mut self) -> molten::failures::Result<String> {
        debug_assert_eq!(self.peek(), Some(b'"'));
        self.pos = self.pos.saturating_add(1);
        let mut out = String::new();
        while let Some(b) = self.peek() {
            self.pos = self.pos.saturating_add(1);
            if b == b'"' {
                debug_assert!(self.pos <= self.bytes.len());
                return Ok(out);
            }
            if b == b'\\' {
                let esc = self
                    .peek()
                    .ok_or_else(|| molten::failures::Failure::invalid_harness("unterminated string escape"))?;
                self.pos = self.pos.saturating_add(1);
                match esc {
                    b'"' => out.push('"'),
                    b'\\' => out.push('\\'),
                    b'n' => out.push('\n'),
                    b't' => out.push('\t'),
                    _ => {
                        return Err(molten::failures::Failure::invalid_harness(
                            "unsupported string escape in topology",
                        ));
                    }
                }
            } else {
                out.push(char::from(b));
            }
        }
        Err(molten::failures::Failure::invalid_harness("unterminated Nickel string literal"))
    }

    fn parse_ident(&mut self) -> molten::failures::Result<String> {
        let start = self.pos;
        while let Some(b) = self.peek() {
            if b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-') {
                self.pos = self.pos.saturating_add(1);
            } else {
                break;
            }
        }
        if self.pos == start {
            return Err(molten::failures::Failure::invalid_harness("expected Nickel field identifier"));
        }
        String::from_utf8(self.bytes[start..self.pos].to_vec())
            .map_err(|err| molten::failures::Failure::invalid_harness(err.to_string()))
    }

    fn parse_int(&mut self) -> molten::failures::Result<u64> {
        let start = self.pos;
        while let Some(b) = self.peek() {
            if b.is_ascii_digit() {
                self.pos = self.pos.saturating_add(1);
            } else {
                break;
            }
        }
        let text = std::str::from_utf8(&self.bytes[start..self.pos])
            .map_err(|err| molten::failures::Failure::invalid_harness(err.to_string()))?;
        text.parse::<u64>()
            .map_err(|err| molten::failures::Failure::invalid_harness(format!("invalid integer in topology: {err}")))
    }

    fn parse_bool(&mut self) -> molten::failures::Result<NclValue> {
        let ident = self.parse_ident()?;
        match ident.as_str() {
            "true" | "false" => Ok(NclValue::Bool),
            _ => Err(molten::failures::Failure::invalid_harness(format!(
                "unsupported Nickel value expression `{ident}` in bounded topology"
            ))),
        }
    }
}
