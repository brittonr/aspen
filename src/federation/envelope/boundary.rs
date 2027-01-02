//! Canonical, closed-class observations from actual rejection sites; never raw errors or payloads.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum FailureClass {
    RecordRejected,
    SignatureRejected,
    CorrelationRejected,
    ContentIdentityRejected,
}
impl FailureClass {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::RecordRejected => "record-rejected",
            Self::SignatureRejected => "signature-rejected",
            Self::CorrelationRejected => "correlation-rejected",
            Self::ContentIdentityRejected => "content-identity-rejected",
        }
    }
}
pub struct Observation {
    pub class: FailureClass,
    pub session_ref: String,
    pub generation: u64,
    pub wire_ref: String,
    pub process_id: u64,
}
impl Observation {
    pub fn value(&self) -> preserves::IOValue {
        crate::codec::record("federation-boundary-failure-v1", vec![
            crate::codec::string(self.class.as_str()),
            crate::codec::string(&self.session_ref),
            crate::codec::u64_value(self.generation),
            crate::codec::string(&self.wire_ref),
            crate::codec::u64_value(self.process_id),
        ])
    }
}

#[derive(Debug, Clone, Copy)]
pub struct ObserveInput<'a> {
    pub class: FailureClass,
    pub session_ref: &'a str,
    pub generation: u64,
    pub wire_ref: &'a str,
}

// r[impl molten.federated_pull_runtime.status_evidence]
pub fn observe(scope: &crate::node_state::Scope, input: ObserveInput<'_>) -> crate::failures::Result<Observation> {
    crate::codec::validate_content_ref(input.session_ref)?;
    crate::codec::validate_content_ref(input.wire_ref)?;
    if input.generation == 0 {
        return Err(invalid());
    }
    let observation = Observation {
        class: input.class,
        session_ref: input.session_ref.to_string(),
        generation: input.generation,
        wire_ref: input.wire_ref.to_string(),
        process_id: u64::from(std::process::id()),
    };
    scope.write(&path()?, &crate::codec::canonical_bytes(&observation.value())?)?;
    Ok(observation)
}

pub fn read(scope: &crate::node_state::Scope) -> crate::failures::Result<Observation> {
    let value = crate::codec::parse_canonical_bytes(&scope.read(&path()?, 1024)?)?;
    let fields = value.collect_simple_record("federation-boundary-failure-v1", Some(5)).ok_or_else(invalid)?;
    let class_name = fields[0].as_string().ok_or_else(invalid)?;
    let class = match class_name.as_ref() {
        "record-rejected" => FailureClass::RecordRejected,
        "signature-rejected" => FailureClass::SignatureRejected,
        "correlation-rejected" => FailureClass::CorrelationRejected,
        "content-identity-rejected" => FailureClass::ContentIdentityRejected,
        _ => return Err(invalid()),
    };
    let session_ref = fields[1].as_string().ok_or_else(invalid)?.into_owned();
    let wire_ref = fields[3].as_string().ok_or_else(invalid)?.into_owned();
    crate::codec::validate_content_ref(&session_ref)?;
    crate::codec::validate_content_ref(&wire_ref)?;
    let generation = number(&fields[2])?;
    let process_id = number(&fields[4])?;
    if generation == 0 || process_id == 0 {
        return Err(invalid());
    }
    debug_assert!(generation > 0);
    debug_assert!(process_id > 0);
    Ok(Observation {
        class,
        session_ref,
        generation,
        wire_ref,
        process_id,
    })
}
fn number(value: &preserves::Value<preserves::IOValue>) -> crate::failures::Result<u64> {
    value.as_u64().ok_or_else(invalid)?.map_err(|_| invalid())
}
fn path() -> crate::failures::Result<crate::node_state::RelativePath> {
    crate::node_state::RelativePath::parse("federation-boundary-failure.preserves")
}
fn invalid() -> crate::failures::Failure {
    crate::failures::Failure::invalid_harness("invalid federation boundary observation")
}
