use crate::support::*;

pub(super) fn operation(name: &str, fields: Vec<preserves::IOValue>) -> preserves::IOValue {
    preserves::IOValue::record(preserves::IOValue::symbol(format!("node-service-host-{name}-v1")), fields)
}

pub(super) fn work(value: &molten::system_extension::WorkPresentation) -> preserves::IOValue {
    molten::codec::record("node-service-host-work-v1", vec![
        molten::codec::string(&value.work_ref),
        molten::codec::string(value.class.as_str()),
        molten::codec::u64_value(value.generation.get()),
        molten::codec::u64_value(value.incarnation.get()),
    ])
}

pub(super) fn payload(value: &molten::system_extension::GuestCallbackValue) -> preserves::IOValue {
    molten::codec::record("node-service-host-value-v1", vec![
        molten::codec::string(&value.value_ref),
        molten::codec::sequence(value.bytes.iter().map(|byte| molten::codec::u64_value(u64::from(*byte))).collect()),
    ])
}

pub(super) fn outcome(value: &preserves::IOValue) -> TestResult<preserves::IOValue> {
    let fields = molten::codec::simple_record_fields(value, "node-service-host-receipt-v1", 5)?;
    Ok(molten::codec::value_to_iovalue(&fields[4]))
}

pub(super) fn text(value: &preserves::Value<preserves::IOValue>) -> TestResult<String> {
    Ok(molten::codec::required_string_field(value, "actual node observation")?)
}

pub(super) fn number(value: &preserves::Value<preserves::IOValue>) -> TestResult<u64> {
    value.as_u64().or_fail("actual unsigned observation")?.or_fail("bounded unsigned observation")
}

pub(super) fn optional(value: &preserves::Value<preserves::IOValue>) -> TestResult<Option<String>> {
    let values = molten::codec::required_sequence_field(value, "optional actual reference")?;
    if values.len() > 1 {
        return Err("malformed optional observation".into());
    }
    values.first().map(text).transpose()
}

#[derive(Debug, Clone)]
pub(super) struct Member {
    pub generation: u64,
    pub incarnation: u64,
    pub phase: String,
    pub accepting: bool,
    pub state_ref: Option<String>,
    pub checkpoint_ref: Option<String>,
    pub sequence: u64,
    pub manifest_ref: String,
}

#[derive(Debug, Clone)]
pub(super) struct LogicalWork {
    pub member: String,
    pub disposition: String,
    pub claim_ref: Option<String>,
    pub receipt_ref: Option<String>,
    pub generation: u64,
    pub incarnation: u64,
    pub payload_ref: String,
    pub lineage: Vec<String>,
}

pub(super) struct Group {
    pub terminal: bool,
    pub pending: u64,
    pub history: Vec<(String, u64)>,
}

pub(super) struct Snapshot {
    pub members: std::collections::BTreeMap<String, Member>,
    pub work: std::collections::BTreeMap<String, LogicalWork>,
    pub groups: std::collections::BTreeMap<String, Group>,
}

impl Snapshot {
    pub(super) fn parse(value: &preserves::IOValue) -> TestResult<Self> {
        let fields = molten::codec::simple_record_fields(value, "node-service-host-status-v1", 4)?;
        Ok(Self {
            members: parse_members(&fields[2])?,
            work: parse_work(&fields[3])?,
            groups: parse_groups(&fields[1])?,
        })
    }
}

fn parse_members(
    field: &preserves::Value<preserves::IOValue>,
) -> TestResult<std::collections::BTreeMap<String, Member>> {
    let mut members = std::collections::BTreeMap::new();
    for value in molten::codec::required_sequence_field(field, "members")?.iter() {
        let value = molten::codec::value_to_iovalue(value);
        let fields = value.collect_simple_record("host-member-status-v1", None).or_fail("member observation record")?;
        if fields.fields_iter().count() < 9 {
            return Err("incomplete member observation".into());
        }
        let member = Member {
            generation: number(&fields[1])?,
            incarnation: number(&fields[2])?,
            phase: text(&fields[3])?,
            accepting: fields[4].as_boolean().or_fail("actual ingress fence")?,
            state_ref: optional(&fields[5])?,
            checkpoint_ref: optional(&fields[6])?,
            sequence: number(&fields[7])?,
            manifest_ref: text(&fields[8])?,
        };
        if members.insert(text(&fields[0])?, member).is_some() {
            return Err("duplicate member observation".into());
        }
    }
    debug_assert!(members.values().all(|member| !member.manifest_ref.is_empty()));
    debug_assert!(members.values().all(|member| !member.phase.is_empty()));
    Ok(members)
}

fn parse_work(
    field: &preserves::Value<preserves::IOValue>,
) -> TestResult<std::collections::BTreeMap<String, LogicalWork>> {
    let mut work = std::collections::BTreeMap::new();
    for value in molten::codec::required_sequence_field(field, "work")?.iter() {
        let value = molten::codec::value_to_iovalue(value);
        let fields = molten::codec::simple_record_fields(&value, "host-work-status-v1", 10)?;
        let lineage = molten::codec::required_sequence_field(&fields[9], "migration lineage")?
            .iter()
            .map(|value| {
                let value = molten::codec::value_to_iovalue(value);
                let fields = molten::codec::simple_record_fields(&value, "host-work-lineage-v1", 5)?;
                text(&fields[3])
            })
            .collect::<TestResult<Vec<_>>>()?;
        let item = LogicalWork {
            member: text(&fields[0])?,
            disposition: text(&fields[2])?,
            claim_ref: optional(&fields[3])?,
            receipt_ref: optional(&fields[4])?,
            generation: number(&fields[6])?,
            incarnation: number(&fields[7])?,
            payload_ref: text(&fields[8])?,
            lineage,
        };
        if work.insert(text(&fields[1])?, item).is_some() {
            return Err("duplicate work observation".into());
        }
    }
    debug_assert!(work.values().all(|item| !item.member.is_empty()));
    debug_assert!(work.values().all(|item| !item.payload_ref.is_empty()));
    Ok(work)
}

fn parse_groups(field: &preserves::Value<preserves::IOValue>) -> TestResult<std::collections::BTreeMap<String, Group>> {
    let mut groups = std::collections::BTreeMap::new();
    for value in molten::codec::required_sequence_field(field, "groups")?.iter() {
        let value = molten::codec::value_to_iovalue(value);
        let fields = molten::codec::simple_record_fields(&value, "host-group-status-v1", 8)?;
        let history = molten::codec::required_sequence_field(&fields[7], "restart history")?
            .iter()
            .map(|value| {
                let value = molten::codec::value_to_iovalue(value);
                let fields = molten::codec::simple_record_fields(&value, "host-attempt-v1", 2)?;
                Ok((text(&fields[0])?, number(&fields[1])?))
            })
            .collect::<TestResult<Vec<_>>>()?;
        let group = Group {
            terminal: fields[4].as_boolean().or_fail("terminal group observation")?,
            pending: number(&fields[3])?,
            history,
        };
        if groups.insert(text(&fields[0])?, group).is_some() {
            return Err("duplicate group observation".into());
        }
    }
    debug_assert!(groups.keys().all(|group_id| !group_id.is_empty()));
    debug_assert!(groups.values().all(|group| group.history.iter().all(|(member, _)| !member.is_empty())));
    Ok(groups)
}
